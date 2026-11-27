//! The band's sound: a fixed pool of voices, a reverb and an echo bus, and a
//! master stage. The generic parts come from audio/dsp (the guitar rigs and
//! the master stage among them); [`voice`] is the struck/plucked/blown
//! voice, [`blocks`] the buzzing string dsp lacks. What a conga or a saron
//! sounds like lives in `instruments`.

pub mod blocks;
pub mod voice;

use dsp::{
    Biquad, Line, Master, MasterSettings, PingPong, Reverb, Rig, Voicing, equal_power, soft,
};
pub use voice::{Mode, NoiseLayer, Pass, Patch, StringLayer, Tone, Voice, Wave, m};
pub use wheel::Room;

/// Voices sounding at once; past that the least audible is stolen.
pub const POLY: usize = 128;
/// Frames rendered at a time inside [`Synth::render`].
const BLOCK: usize = 64;

/// A note to sound.
#[derive(Clone, Copy, Debug)]
pub struct Note {
    pub patch: Patch,
    /// Samples from the start of the next render.
    pub wait: u32,
    pub gain: f32,
    /// -1 left .. 1 right.
    pub pan: f32,
    pub reverb: f32,
    pub echo: f32,
    /// A choke group (0 = none): a new note damps the group's ringing ones.
    pub group: u8,
    /// Which guitar bus a guitar note goes through (one per guitar part).
    pub guitar: u8,
}

/// Guitar buses: one per part, so no two parts ever share an amp (an
/// idle bus costs nothing).
pub const GUITARS: usize = wheel::MAX_PARTS;

/// One guitar part: a mono rig (amp and cab), then its pan and sends, so
/// the distortion never sees the reverb and the other side's speaker never
/// hears it.
struct GuitarBus {
    rig: Rig,
    pan: (f32, f32),
    reverb: f32,
    echo: f32,
    /// Samples it keeps running after its last note (the amp's ring-out).
    tail: u32,
}

impl GuitarBus {
    fn new(sr: f32, drive: f32, i: usize) -> GuitarBus {
        GuitarBus {
            rig: Rig::new(sr, GuitarBus::voicing(drive, i)),
            pan: (0.7, 0.7),
            reverb: 0.0,
            echo: 0.0,
            tail: 0,
        }
    }

    /// Part `i`'s amp: every part's a little different (gain, where the
    /// mic sits), as two guitarists' are, so a pair of takes stays two.
    fn voicing(drive: f32, i: usize) -> Voicing {
        let odd = (i % 2) as f32;
        Voicing {
            gain: (drive * (1.0 + 0.06 * odd)).clamp(0.0, 1.0),
            // Bright and loud enough to cut through the kit, and loose
            // enough below to keep a low string's weight.
            tight: 0.5,
            bass: 4.0,
            mic: 0.7 + 0.15 * odd,
            presence: 4.0,
            level: 0.55,
            ..Voicing::RHYTHM
        }
    }
}

pub struct Synth {
    voices: Vec<Voice>,
    echo_sends: Vec<f32>,
    reverb: Reverb,
    echo: PingPong,
    pub room: Room,
    guitars: [GuitarBus; GUITARS],
    strike: u32,
    /// The preset's make-up gain (presets are levelled to each other).
    pub master: f32,
    tape: Tape,
    /// Glue, the presets' loudness ride and the limiter.
    pub out: Master,
    pub volume: f32,
    sr: f32,
}

impl Synth {
    /// `drive` 0..1 sets the guitar amp's gain.
    pub fn new(sr: f32, room: Room, drive: f32) -> Synth {
        let mut reverb = Reverb::sized(sr, room.size);
        reverb.decay(room.decay);
        reverb.damp = (1.0 - room.tone / 12_000.0).clamp(0.05, 0.9);
        Synth {
            voices: (0..POLY).map(|i| Voice::new(sr, i as u32 + 1)).collect(),
            echo_sends: vec![0.0; POLY],
            reverb,
            echo: PingPong::new(sr),
            room,
            guitars: std::array::from_fn(|i| GuitarBus::new(sr, drive, i)),
            strike: 0,
            master: 1.0,
            tape: Tape::new(sr),
            out: Master::new(
                sr,
                // No loudness ride: wheels' quiet breaks are part of the
                // song, and each preset carries its own make-up gain. The
                // low shelf keeps the kick's and bass's sub under the
                // guitars.
                MasterSettings {
                    low_cut: 20.0,
                    shelf_hz: 60.0,
                    shelf_db: 6.0,
                    range: 1.0,
                    ceiling: 0.94,
                    ..MasterSettings::BAND
                },
            ),
            volume: 0.85,
            sr,
        }
    }

    pub fn sr(&self) -> f32 {
        self.sr
    }

    /// The preset's make-up gain and how much tape warmth it has.
    pub fn set_master(&mut self, gain: f32, tape: f32) {
        self.master = gain;
        self.tape.amount = tape.clamp(0.0, 1.0);
    }

    /// Echo time in seconds and how much each repeat keeps.
    pub fn set_echo(&mut self, seconds: f32, feedback: f32) {
        self.echo.time = (seconds * self.sr).clamp(1.0, self.sr * 1.9);
        self.echo.feedback = feedback;
    }

    /// Voices sounding now.
    pub fn sounding(&self) -> usize {
        self.voices.iter().filter(|v| v.live).count()
    }

    /// The notes played from now on belong to a new strike (a chord's
    /// strings don't choke each other, the next chord chokes them all).
    pub fn begin_strike(&mut self) {
        self.strike = self.strike.wrapping_add(1);
    }

    /// Starts `note` in a free voice, or the least audible one's.
    pub fn play(&mut self, note: Note) {
        let strike = self.strike;
        let mut best = 0usize;
        let mut weight = f32::MAX;
        for (i, v) in self.voices.iter().enumerate() {
            let w = v.weight();
            if w < weight {
                weight = w;
                best = i;
            }
            if w < 0.0 {
                break;
            }
        }
        let guitar = usize::from(note.guitar) % GUITARS;
        if note.patch.bus == 1
            && let Some(bus) = self.guitars.get_mut(guitar)
        {
            bus.reverb = note.reverb;
            bus.echo = note.echo;
            // The amp's output is at its ceiling already: pan it with the
            // near side at full level, so a centred guitar isn't 3 dB down.
            let (l, r) = equal_power(note.pan);
            let near = l.max(r).max(1e-3);
            bus.pan = (l / near, r / near);
        }
        if let Some(v) = self.voices.get_mut(best) {
            v.start(
                note.patch,
                note.wait,
                note.gain,
                equal_power(note.pan),
                note.reverb,
                note.group,
            );
            v.strike = strike;
            v.chokes = note.group != 0;
            v.guitar = guitar as u8;
        }
        if let Some(e) = self.echo_sends.get_mut(best) {
            *e = note.echo;
        }
    }

    /// Voices of choke group `group` sounding now.
    pub fn sounding_in(&self, group: u8) -> usize {
        self.voices
            .iter()
            .filter(|v| v.live && v.group == group)
            .count()
    }

    /// Every sounding voice fades out quickly (a new piece starts).
    pub fn release_all(&mut self) {
        for v in &mut self.voices {
            v.choke(0.04);
        }
    }

    /// A new room and amp for the next piece, keeping the reverb's size
    /// (and its tail) and the echo. The amps are set again where they are:
    /// nothing is built, so this allocates nothing (a band takes a song on
    /// the music thread).
    pub fn set_room(&mut self, room: Room, drive: f32) {
        self.room = room;
        self.reverb.decay(room.decay);
        self.reverb.damp = (1.0 - room.tone / 12_000.0).clamp(0.05, 0.9);
        for (i, bus) in self.guitars.iter_mut().enumerate() {
            bus.rig.voice(GuitarBus::voicing(drive, i));
        }
    }

    /// The room heard from now on: how long it rings, how dark its tail and
    /// how much of it is heard. Nothing sounding is let go and nothing is
    /// built; its size and predelay stay as they were.
    pub fn tune_room(&mut self, room: Room) {
        self.room = Room {
            size: self.room.size,
            predelay: self.room.predelay,
            ..room
        };
        self.reverb.decay(room.decay);
        self.reverb.damp = (1.0 - room.tone / 12_000.0).clamp(0.05, 0.9);
    }

    /// Notes starting in the next `frames` choke the older notes of their
    /// group at the sample they start, not when they were scheduled.
    fn chokes(&mut self, frames: u32) {
        let mut starting = [(0u8, 0u32, 0u32); POLY];
        let mut count = 0;
        for v in self
            .voices
            .iter_mut()
            .filter(|v| v.live && v.chokes && v.wait < frames)
        {
            v.chokes = false;
            if let Some(slot) = starting.get_mut(count) {
                *slot = (v.group, v.strike, v.wait);
                count += 1;
            }
        }
        for (group, strike, at) in starting.iter().take(count) {
            for v in self
                .voices
                .iter_mut()
                .filter(|v| v.live && v.group == *group && v.strike != *strike && v.wait <= *at)
            {
                v.choke_at = Some(v.choke_at.map_or(*at, |c| c.min(*at)));
            }
        }
    }

    /// Fills `out` (interleaved stereo) with the next frames.
    pub fn render(&mut self, out: &mut [f32]) {
        for chunk in out.chunks_mut(BLOCK * 2) {
            let n = chunk.len();
            self.chokes(n as u32 / 2);
            let mut dry = [0.0f32; BLOCK * 2];
            let mut wet = [0.0f32; BLOCK * 2];
            let mut echo_in = [0.0f32; BLOCK];
            let mut gtr = [[0.0f32; BLOCK]; GUITARS];
            let (Some(dry), Some(wet)) = (dry.get_mut(..n), wet.get_mut(..n)) else {
                continue;
            };
            let mut playing = [false; GUITARS];
            for (v, e) in self.voices.iter_mut().zip(&self.echo_sends) {
                if !v.live {
                    continue;
                }
                if v.patch.bus == 1 {
                    // Mono into its part's amp; pan and sends come after.
                    let g = usize::from(v.guitar);
                    if let (Some(buf), Some(on)) = (
                        gtr.get_mut(g).and_then(|b| b.get_mut(..n / 2)),
                        playing.get_mut(g),
                    ) {
                        v.render_mono(buf);
                        *on = true;
                    }
                } else if *e > 0.0 {
                    // Echoed voices render apart, so their sound can feed the echo too.
                    let mut d2 = [0.0f32; BLOCK * 2];
                    let mut w2 = [0.0f32; BLOCK * 2];
                    let (Some(d2), Some(w2)) = (d2.get_mut(..n), w2.get_mut(..n)) else {
                        continue;
                    };
                    v.render(d2, w2);
                    for ((d, w), (a, b)) in dry
                        .iter_mut()
                        .zip(wet.iter_mut())
                        .zip(d2.iter().zip(w2.iter()))
                    {
                        *d += a;
                        *w += b;
                    }
                    for (slot, [l, r]) in echo_in.iter_mut().zip(d2.as_chunks::<2>().0) {
                        *slot += (l + r) * 0.5 * e;
                    }
                } else {
                    v.render(dry, wet);
                }
            }
            let sr = self.sr;
            for ((bus, buf), on) in self.guitars.iter_mut().zip(&gtr).zip(playing) {
                bus.tail = if on {
                    sr as u32 / 2
                } else {
                    bus.tail.saturating_sub(n as u32 / 2)
                };
                if bus.tail == 0 {
                    continue;
                }
                // Through its amps, then into the mix and its sends.
                let frames = dry
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .zip(wet.as_chunks_mut::<2>().0.iter_mut());
                for ((([dl, dr], [wl, wr]), g), ei) in
                    frames.zip(buf.iter()).zip(echo_in.iter_mut())
                {
                    let y = bus.rig.run(*g);
                    let (l, r) = (y * bus.pan.0, y * bus.pan.1);
                    *dl += l;
                    *dr += r;
                    *wl += l * bus.reverb;
                    *wr += r * bus.reverb;
                    *ei += (l + r) * 0.5 * bus.echo;
                }
            }
            let wet_level = self.room.wet;
            for (k, (&[dl, dr], &[wl, wr])) in dry
                .as_chunks::<2>()
                .0
                .iter()
                .zip(wet.as_chunks::<2>().0)
                .enumerate()
            {
                let (rl, rr) = self.reverb.run((wl + wr) * 0.5);
                let (el, er) = self.echo.run(echo_in.get(k).copied().unwrap_or(0.0));
                let l = dl + rl * wet_level + el * 0.5;
                let r = dr + rr * wet_level + er * 0.5;
                let g = self.master;
                let (l, r) = self.tape.run(l * g, r * g);
                let (l, r) = self.out.run(l, r);
                let (l, r) = (l * self.volume, r * self.volume);
                if let Some(o) = chunk.get_mut(k * 2) {
                    *o = l;
                }
                if let Some(o) = chunk.get_mut(k * 2 + 1) {
                    *o = r;
                }
            }
        }
    }
}

/// Tape: a little wow and flutter, the top rolled off, a soft saturation.
/// The lo-fi warmth of a dungeon synth cassette; off (amount 0) elsewhere.
struct Tape {
    lines: [Line; 2],
    tone: [Biquad; 2],
    phase: [f32; 2],
    pub amount: f32,
    sr: f32,
}

impl Tape {
    fn new(sr: f32) -> Tape {
        let n = (sr * 0.02) as usize;
        Tape {
            lines: [Line::new(n), Line::new(n)],
            tone: [
                Biquad::lowpass(sr, 6200.0, 0.6),
                Biquad::lowpass(sr, 6200.0, 0.6),
            ],
            phase: [0.0; 2],
            amount: 0.0,
            sr,
        }
    }

    fn run(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.amount <= 0.0 {
            return (l, r);
        }
        let [w, f] = &mut self.phase;
        *w = (*w + 0.55 / self.sr).fract();
        *f = (*f + 6.3 / self.sr).fract();
        let ms = 6.0 + 0.35 * dsp::osc::sin_turns(*w) + 0.06 * dsp::osc::sin_turns(*f);
        let ago = ms * 0.001 * self.sr;
        let a = self.amount;
        let mut out = [l, r];
        for ((x, line), tone) in out.iter_mut().zip(&mut self.lines).zip(&mut self.tone) {
            line.push(*x);
            let worn = soft(tone.run(line.tap(ago)) * 1.4) / 1.4;
            *x = *x * (1.0 - a) + worn * a;
        }
        let [l, r] = out;
        (l, r)
    }
}
