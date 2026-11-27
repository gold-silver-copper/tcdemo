//! The voice pool and the mix: channels (one per part) start notes on
//! pooled voices, each when its sample comes; everything is summed with
//! pan, sent to the reverb and echo, and limited. No allocation after
//! [`Synth::new`].

use super::SR;
use super::drum::DrumVoice;
use super::fm::FmVoice;
use super::patch::{self, Patch};
use super::wavetable::{WaveSet, WaveVoice};
use dsp::pan::equal_power as pan;
use dsp::{Cassette, Guitar, GuitarPatch, Master, MasterSettings, PingPong, Reverb};
use std::sync::Arc;

pub const POOL: usize = 72;
pub const CHANNELS: usize = wheel::MAX_PARTS;
/// Notes waiting for their sample within a render.
const WAITING: usize = 512;

#[derive(Clone, Copy, Debug)]
pub struct Channel {
    pub patch: Patch,
    pub gain: f32,
    pub pan: f32,
    pub verb: f32,
    /// The share of its reverb send that also goes to the echo.
    pub echo: f32,
    pub mono: bool,
    pub mute: bool,
    /// The loudest it has been lately (decays), for meters.
    pub level: f32,
}

impl Default for Channel {
    fn default() -> Channel {
        Channel {
            patch: Patch::Kit,
            gain: 0.0,
            pan: 0.0,
            verb: 0.0,
            echo: 0.0,
            mono: false,
            mute: true,
            level: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Gen {
    Off,
    Fm(FmVoice),
    Wave(WaveVoice),
    Drum(DrumVoice, Option<DrumVoice>),
}

#[derive(Clone, Copy, Debug)]
struct Voice {
    source: Gen,
    ch: usize,
    gain: f32,
    /// Samples until the note lets go.
    hold: u64,
    age: u64,
}

const OFF: Voice = Voice {
    source: Gen::Off,
    ch: 0,
    gain: 0.0,
    hold: 0,
    age: 0,
};

/// What a note asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Play {
    Hz(f32),
    /// A drum word, pitched by semitones.
    Word(u8, f32),
}

/// A note waiting for its sample.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    wait: u32,
    ch: usize,
    what: Play,
    vel: f32,
    hold: u64,
}

/// The output's volume as written: a song's make-up gain scales it.
pub const VOLUME: f32 = 0.8;

/// A string rig of `patch` for channel `ch` (allocates: never on the audio path).
pub fn rig(patch: GuitarPatch, ch: usize) -> Guitar {
    Guitar::new(SR, patch, 28.0, 0x5EED + ch as u32)
}

pub struct Synth {
    voices: Vec<Voice>,
    pub channels: [Channel; CHANNELS],
    /// Each channel's fader, on its sound as it plays (1 as written): a
    /// mixer's level, mute and solo for the part, heard at once.
    pub faders: [f32; CHANNELS],
    /// String channels' guitars, built when the channel is set.
    banks: Vec<Option<Guitar>>,
    sets: Arc<Vec<WaveSet>>,
    reverb: Reverb,
    echo: PingPong,
    /// Glue, a ride to one loudness for every tradition, the limiter.
    pub master: Master,
    /// Lo-fi tape colour: a darker top and soft saturation.
    tape: Cassette,
    /// Modulator depth / filter opening, 0..1.
    pub bright: f32,
    /// Reverb send scale and echo send, 0..1.
    pub space: f32,
    /// How much the echo repeats, 0..1.
    pub repeats: f32,
    pub tonic_hz: f32,
    pub volume: f32,
    /// Guitar amp drive as a multiple of each patch's.
    heavy: f32,
    clock: u64,
    seed: u32,
    /// Output peak lately, for a meter.
    pub peak: f32,
    waiting: Vec<Waiting>,
}

impl Synth {
    pub fn new(sets: Arc<Vec<WaveSet>>) -> Synth {
        Synth {
            voices: vec![OFF; POOL],
            channels: [Channel::default(); CHANNELS],
            faders: [1.0; CHANNELS],
            banks: (0..CHANNELS).map(|_| None).collect(),
            sets,
            reverb: Reverb::new(SR),
            echo: PingPong::new(SR),
            master: Master::new(
                SR,
                MasterSettings {
                    glue: 0.25,
                    range: 2.8,
                    ..MasterSettings::BAND
                },
            ),
            tape: Cassette::default(),
            bright: 0.5,
            space: 0.4,
            repeats: 0.0,
            tonic_hz: 261.6,
            volume: VOLUME,
            heavy: 1.0,
            clock: 0,
            seed: 0x1234_5678,
            peak: 0.0,
            waiting: Vec::with_capacity(WAITING),
        }
    }

    /// Sets channel `ch`. A string voice plays on the rig put there
    /// ([`Synth::put_rig`]); nothing here allocates.
    pub fn set_channel(&mut self, ch: usize, c: Channel) {
        if let Some(x) = self.channels.get_mut(ch) {
            *x = c;
        }
    }

    /// Channel `ch` has a string rig of `patch`.
    pub fn has_rig(&self, ch: usize, patch: &GuitarPatch) -> bool {
        self.banks
            .get(ch)
            .and_then(Option::as_ref)
            .is_some_and(|b| b.patch() == patch)
    }

    /// Channel `ch` has no string rig now; the one it had, to be dropped off
    /// the audio path.
    pub fn take_rig(&mut self, ch: usize) -> Option<Guitar> {
        self.banks.get_mut(ch).and_then(Option::take)
    }

    /// Channel `ch`'s string rig becomes `rig`; the one it replaces, to be
    /// dropped off the audio path.
    pub fn put_rig(&mut self, ch: usize, mut rig: Guitar) -> Option<Guitar> {
        rig.set_heavy(self.heavy);
        self.banks.get_mut(ch).and_then(|slot| slot.replace(rig))
    }

    pub fn set_heavy(&mut self, heavy: f32) {
        if heavy == self.heavy {
            return;
        }
        self.heavy = heavy;
        for b in self.banks.iter_mut().flatten() {
            b.set_heavy(heavy);
        }
    }

    /// The room `space` 0..1, as grammar's `space` setting.
    pub fn set_room(&mut self, space: f32) {
        self.space = space;
        self.reverb.decay(1.2 + space * 5.0);
        self.reverb.damp = 0.25 + 0.3 * (1.0 - space);
    }

    /// The room a song names: grammar wrote its space as a room's decay.
    pub fn set_space(&mut self, room: wheel::Room) {
        self.set_room(((room.decay - 1.2) / 5.0).clamp(0.0, 1.0));
    }

    /// Lo-fi colour 0 (clean) .. 1 (an old cassette's top and warmth).
    pub fn set_lofi(&mut self, lofi: f32) {
        self.tape.set(SR, lofi);
    }

    /// The echo's time, in seconds.
    pub fn echo_seconds(&self) -> f32 {
        self.echo.time / SR
    }

    /// The echo: how much it repeats, and its time.
    pub fn set_echo(&mut self, repeats: f32, seconds: f32) {
        self.repeats = repeats;
        self.echo.time = seconds.clamp(0.05, 1.9) * SR;
        self.echo.feedback = 0.25 + 0.3 * repeats;
    }

    /// Starts a note on channel `ch` lasting `hold` samples, `wait`
    /// samples into the next render (at once if the queue is full).
    pub fn note_at(&mut self, wait: u32, ch: usize, what: Play, vel: f32, hold: u64) {
        if wait == 0 || self.waiting.len() >= WAITING {
            self.note(ch, what, vel, hold);
            return;
        }
        self.waiting.push(Waiting {
            wait,
            ch,
            what,
            vel,
            hold,
        });
    }

    /// Starts a note on channel `ch` lasting `hold` samples.
    pub fn note(&mut self, ch: usize, what: Play, vel: f32, hold: u64) {
        let Some(c) = self.channels.get(ch).copied() else {
            return;
        };
        if c.mute {
            return;
        }
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let gain = c.gain * vel.powf(1.4);
        if c.mono
            && let Play::Hz(hz) = what
            && let Some(v) = self
                .voices
                .iter_mut()
                .find(|v| v.ch == ch && !matches!(v.source, Gen::Off))
        {
            // A mono voice slides when the last note is still held, else starts again.
            let legato = v.hold > 0;
            match &mut v.source {
                Gen::Fm(f) if legato => f.slide(hz, vel),
                Gen::Fm(f) => f.retrigger(hz, vel),
                Gen::Wave(w) if legato => w.slide(hz, vel),
                Gen::Wave(w) => w.retrigger(hz, vel),
                _ => {}
            }
            v.hold = hold;
            v.gain = gain;
            return;
        }
        if let (Patch::Str(_), Play::Hz(hz)) = (c.patch, what) {
            if let Some(Some(b)) = self.banks.get_mut(ch) {
                b.note(hz, vel.powf(1.2) * c.gain, hold, c.mono);
            }
            return;
        }
        let source = match (c.patch, what) {
            (Patch::Fm(p), Play::Hz(hz)) => Gen::Fm(FmVoice::new(p, hz, vel)),
            (Patch::Wave(p), Play::Hz(hz)) => Gen::Wave(WaveVoice::new(p, hz, vel, self.seed)),
            (_, Play::Word(w, semis)) => {
                let [a, b] = patch::word(w);
                let ratio = 2f32.powf(semis / 12.0);
                let second = (b.body > 0.0 || b.noise > 0.0)
                    .then(|| DrumVoice::new(b, self.tonic_hz, vel, self.seed ^ 77, ratio));
                Gen::Drum(
                    DrumVoice::new(a, self.tonic_hz, vel, self.seed, ratio),
                    second,
                )
            }
            (Patch::Kit | Patch::Str(_), Play::Hz(_)) => return,
        };
        let slot = self.free_slot();
        if let Some(v) = self.voices.get_mut(slot) {
            *v = Voice {
                source,
                ch,
                gain,
                hold,
                age: self.clock,
            };
        }
    }

    fn free_slot(&self) -> usize {
        if let Some(i) = self
            .voices
            .iter()
            .position(|v| matches!(v.source, Gen::Off))
        {
            return i;
        }
        // Steal the oldest released voice, else the oldest.
        let released = |v: &Voice| match &v.source {
            Gen::Fm(f) => f.releasing(),
            Gen::Wave(w) => w.releasing(),
            _ => true,
        };
        self.voices
            .iter()
            .enumerate()
            .filter(|(_, v)| released(v))
            .min_by_key(|(_, v)| v.age)
            .or_else(|| self.voices.iter().enumerate().min_by_key(|(_, v)| v.age))
            .map_or(0, |(i, _)| i)
    }

    /// Lets every voice go (stop).
    pub fn release_all(&mut self) {
        self.waiting.clear();
        for v in &mut self.voices {
            v.hold = v.hold.min(1);
        }
        for b in self.banks.iter_mut().flatten() {
            b.choke();
        }
    }

    /// The next frame of every channel before its pan, fader or send: the
    /// voices' mono sound, and a string rig's two sides.
    fn step(&mut self, sets: &[WaveSet]) -> ([f32; CHANNELS], [(f32, f32); CHANNELS]) {
        self.clock += 1;
        if !self.waiting.is_empty() {
            let mut i = 0;
            while let Some(w) = self.waiting.get(i).copied() {
                if w.wait == 0 {
                    self.waiting.swap_remove(i);
                    self.note(w.ch, w.what, w.vel, w.hold);
                } else {
                    if let Some(x) = self.waiting.get_mut(i) {
                        x.wait -= 1;
                    }
                    i += 1;
                }
            }
        }
        let mut bus = [0.0f32; CHANNELS];
        // Strings play in stereo (a doubled take is one per side).
        let mut sides = [(0.0f32, 0.0f32); CHANNELS];
        for (side, slot) in sides.iter_mut().zip(self.banks.iter_mut()) {
            if let Some(guitar) = slot {
                *side = guitar.run();
            }
        }
        for v in self.voices.iter_mut() {
            if v.hold > 0 {
                v.hold -= 1;
                if v.hold == 0 {
                    match &mut v.source {
                        Gen::Fm(f) => f.release(),
                        Gen::Wave(w) => w.release(),
                        _ => {}
                    }
                }
            }
            let (s, done) = match &mut v.source {
                Gen::Off => continue,
                Gen::Fm(f) => (f.next(self.bright * 2.0), f.done()),
                Gen::Wave(w) => (w.next(sets, self.bright), w.done()),
                Gen::Drum(a, b) => {
                    let s = a.tick() + b.as_mut().map_or(0.0, DrumVoice::tick);
                    (s, a.done() && b.as_ref().is_none_or(DrumVoice::done))
                }
            };
            if done {
                v.source = Gen::Off;
                continue;
            }
            if let Some(b) = bus.get_mut(v.ch) {
                *b += s * v.gain;
            }
        }
        (bus, sides)
    }

    /// Writes each channel's own sound for the next `frames` frames, as it
    /// sounds panned to the middle: channel `ch` interleaved stereo at
    /// `stems[ch * frames * 2..]` (`stems` holds [`CHANNELS`] of them).
    /// Nothing after the channel is applied (pan, fader, send, tape,
    /// master): a mixer with strips of its own plays them. Its meters
    /// follow each channel.
    pub fn stems(&mut self, stems: &mut [f32], frames: usize) {
        let sets = Arc::clone(&self.sets);
        let decay = (-1.0 / (0.3 * SR)).exp();
        let middle = std::f32::consts::FRAC_1_SQRT_2;
        for f in 0..frames {
            let (bus, sides) = self.step(&sets);
            for (ch, ((c, s), (sl, sr))) in self.channels.iter_mut().zip(bus).zip(sides).enumerate()
            {
                let at = (ch * frames + f) * 2;
                if let Some([l, r]) = stems.get_mut(at..at + 2) {
                    (*l, *r) = ((s + sl) * middle, (s + sr) * middle);
                }
                c.level = (c.level * decay).max((s + 0.5 * (sl + sr)).abs());
            }
        }
    }

    /// Writes interleaved stereo into `out`: every channel panned, through
    /// its fader and sends, the room, the echo, the tape and the master.
    pub fn render(&mut self, out: &mut [f32]) {
        let sets = Arc::clone(&self.sets);
        let pans: [(f32, f32); CHANNELS] =
            std::array::from_fn(|i| pan(self.channels.get(i).map_or(0.0, |c| c.pan)));
        let decay = (-1.0 / (0.3 * SR)).exp();
        for frame in out.as_chunks_mut::<2>().0 {
            let (bus, sides) = self.step(&sets);
            let (mut l, mut r, mut send, mut echo) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for ((((c, s), (pl, pr)), (sl, sr)), f) in self
                .channels
                .iter_mut()
                .zip(bus)
                .zip(pans)
                .zip(sides)
                .zip(self.faders)
            {
                let (s, sl, sr) = (s * f, sl * f, sr * f);
                // The voices' mono sound and a guitar's two sides, panned.
                l += (s + sl) * pl;
                r += (s + sr) * pr;
                let s = s + 0.5 * (sl + sr);
                send += s * c.verb;
                echo += s * c.verb * c.echo;
                c.level = (c.level * decay).max(s.abs());
            }
            let (rl, rr) = self.reverb.run(send * (0.3 + 1.4 * self.space));
            let (el, er) = if self.repeats > 0.0 {
                self.echo.run(echo)
            } else {
                (0.0, 0.0)
            };
            let (ml, mr) = self.tape.run(l + rl + el, r + rr + er);
            // Every tradition to the same loudness, then the volume.
            let (ol, or) = self.master.run(ml, mr);
            let (ol, or) = (ol * self.volume, or * self.volume);
            self.peak = (self.peak * decay).max(ol.abs().max(or.abs()));
            *frame = [ol, or];
        }
    }
}
