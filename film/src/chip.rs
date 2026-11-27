//! TERMINAL COLLECTIVE's score: low, dark dubstep with a chip heart, 140
//! bpm half time, A minor. Under it the film's own wub bass: detuned saws
//! through a resonant low-pass its LFO opens and shuts on the beat's
//! divisions (quarters, eighths, triplets, sixteenths), driven, with a clean
//! sine sub beneath (A1 down to D1). The band is the engine's: its drum kit, an
//! 808, dark and choir pads, a glass bell and a music box, a saw pluck; over
//! them a pulse-wave chip lead (PWM, glide, delayed vibrato) and chip
//! arpeggios, kept low. Everything is written note by note into a
//! song and played by the engine's sequencer (its room, echo, tape and
//! limiter). The machines play along beside it: the Teletype's clatter
//! and bell as it prints, a CRT degaussing as the first tube comes on, the
//! keys' clicks, the last tube switched off.
//!
//! The music follows the film: each shot's name gives the part it plays
//! ([`part`]), each part is written for however many bars its shot lasts,
//! so the sections land on the cuts.

use dsp::{Biquad, Osc, SR, Wave, White};
use crate::voices::{Pulse, Wub};
use instruments::{Instrument, Sound};
use song::{BAR, Note, Section, Song, TICKS, Track};

/// What a stretch of the film plays.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// The Teletype prints: the music box and the bell's hook over a pad,
    /// the machine's clatter for a beat; the kick comes in at the end.
    Intro,
    /// Before the first screen: a sub under the pad, the wub coming in.
    Rise,
    /// The groove, the chip arpeggios.
    Groove,
    /// The PET: the groove with the theme on a crushed pulse.
    Chip,
    /// The second progression: the wubs on it, the saw pluck, a counter-melody.
    Turn,
    /// The theme on the chip lead, the band in full.
    Theme,
    /// The lab, wide: the drums drop away, pads and the bell, a riser.
    Breakdown,
    /// The peak: breakbeats, the theme an octave up in thirds.
    Peak,
    /// Keys in close up: stuttered snares and the keys' clicks.
    Stutter,
    /// Everything, with the choir.
    Finale,
    /// The pad and the hook alone; the tube switched off.
    Outro,
}

/// The part a film's shot plays, by its name.
fn part(shot: &str) -> Part {
    match shot {
        "teletype" => Part::Intro,
        "teletype_wide" => Part::Rise,
        "tek" => Part::Groove,
        "adm3a" => Part::Turn,
        "pet" => Part::Chip,
        "ibm" => Part::Breakdown,
        "vt100" => Part::Peak,
        "vt220" => Part::Theme,
        "keys" => Part::Stutter,
        "wall" => Part::Finale,
        "end" => Part::Outro,
        _ => Part::Groove,
    }
}

/// A chord: its root (MIDI, around A3) and whether its third is major.
#[derive(Clone, Copy)]
struct Chord {
    root: f32,
    major: bool,
}

const fn ch(root: f32, major: bool) -> Chord {
    Chord { root, major }
}

/// i VI iv V: Am F Dm E (the dominant major, harmonic minor's pull).
const PROG_A: [Chord; 4] = [ch(57.0, false), ch(53.0, true), ch(50.0, false), ch(52.0, true)];
/// VI VII v i: F G Em Am.
const PROG_B: [Chord; 4] = [ch(53.0, true), ch(55.0, true), ch(52.0, false), ch(57.0, false)];

impl Chord {
    fn third(self) -> f32 {
        self.root + if self.major { 4.0 } else { 3.0 }
    }
    fn fifth(self) -> f32 {
        self.root + 7.0
    }
}

/// The theme over PROG_A's four bars: (sixteenth, note, sixteenths long).
const THEME: [(u32, f32, u32); 14] = [
    (0, 76.0, 6), (6, 74.0, 2), (8, 72.0, 4), (12, 71.0, 4),
    (16, 72.0, 6), (22, 69.0, 2), (24, 77.0, 8),
    (32, 74.0, 4), (36, 76.0, 4), (40, 77.0, 4), (44, 81.0, 4),
    (48, 80.0, 8), (56, 83.0, 4), (60, 76.0, 4),
];
/// The counter-melody over PROG_B.
const COUNTER: [(u32, f32, u32); 13] = [
    (0, 72.0, 3), (3, 69.0, 3), (6, 65.0, 2), (8, 69.0, 4), (12, 72.0, 4),
    (16, 74.0, 3), (19, 71.0, 3), (22, 67.0, 2), (24, 74.0, 8),
    (32, 76.0, 6), (38, 71.0, 2), (40, 67.0, 8),
    (48, 69.0, 16),
];
/// The bell's hook over PROG_A, on the quarters.
const HOOK: [(u32, f32); 16] = [
    (0, 81.0), (4, 76.0), (8, 84.0), (12, 83.0),
    (16, 81.0), (20, 77.0), (24, 72.0), (28, 76.0),
    (32, 77.0), (36, 74.0), (40, 81.0), (44, 79.0),
    (48, 80.0), (52, 76.0), (56, 83.0), (60, 80.0),
];

/// The note a diatonic third below `n` in A harmonic minor.
fn third_below(n: f32) -> f32 {
    const SCALE: [f32; 7] = [0.0, 2.0, 3.0, 5.0, 7.0, 8.0, 11.0];
    let rel = (n - 69.0).rem_euclid(12.0);
    let deg = SCALE.iter().position(|&s| (s - rel).abs() < 0.5).unwrap_or(0);
    let down = SCALE.get((deg + 5) % 7).copied().unwrap_or(0.0);
    let gap = (rel - down).rem_euclid(12.0);
    n - if gap < 0.5 { 12.0 } else { gap }
}

const S: u32 = TICKS / 4;
const B: u32 = BAR * TICKS;

fn n(at: u32, len: u32, pitch: f32, loud: f32) -> Note {
    Note { at, len, sound: Sound::Pitch(pitch), loud }
}

/// Every part's notes.
#[derive(Default)]
struct Parts {
    kit: Vec<Note>,
    /// The wubs, by their LFO's rate: 1, 2, 3 and 4 a beat.
    wub: [Vec<Note>; 4],
    sub: Vec<Note>,
    pad: Vec<Note>,
    choir: Vec<Note>,
    bell: Vec<Note>,
    music_box: Vec<Note>,
    pluck: Vec<Note>,
    lead: Vec<Note>,
    harm: Vec<Note>,
    arp: Vec<Note>,
    crushed: Vec<Note>,
}

impl Parts {
    fn hit(&mut self, at: u32, word: &str, loud: f32) {
        if let Some(sound) = instruments::drum(word) {
            self.kit.push(Note { at, len: S, sound, loud });
        }
    }

    /// The bar of `tune` that falls on phrase bar `bar % 4`, from `at`.
    fn melody(notes: &mut Vec<Note>, at: u32, bar: u32, tune: &[(u32, f32, u32)], up: f32, loud: f32) {
        let from = (bar % 4) * 16;
        for &(s, p, l) in tune {
            if (from..from + 16).contains(&s) {
                notes.push(n(at + (s - from) * S, l * S - S / 4, p + up, loud));
            }
        }
    }

    /// One bar of `part`, bar `k` of `len`, starting at tick `at`.
    fn bar(&mut self, part: Part, k: u32, len: u32, at: u32, rng: &mut u32) {
        use Part::*;
        let last = k + 1 == len;
        let prog = if part == Turn { PROG_B } else { PROG_A };
        let c = prog.get((k % 4) as usize).copied().unwrap_or(ch(57.0, false));
        let chord = [c.root, c.third(), c.fifth()];
        let mut rand = || {
            *rng ^= *rng << 13;
            *rng ^= *rng >> 17;
            *rng ^= *rng << 5;
            (*rng >> 8) as f32 / 16_777_216.0
        };

        // ---- pads: the chord held all bar
        let pad_loud = match part {
            Intro | Breakdown | Outro => 0.55,
            Peak | Stutter => 0.28,
            _ => 0.38,
        };
        for p in chord {
            self.pad.push(n(at, B, p + 12.0, pad_loud));
        }
        if matches!(part, Finale | Breakdown) || (part == Theme && k >= 4) {
            for p in chord {
                self.choir.push(n(at, B, p + 24.0, 0.45));
            }
        }

        // ---- the hook: the bell, and the music box an octave up
        if matches!(part, Intro | Breakdown | Outro | Finale) {
            let from = (k % 4) * 16;
            for &(s, p) in &HOOK {
                if (from..from + 16).contains(&s) {
                    let t = at + (s - from) * S;
                    if part != Finale {
                        self.bell.push(n(t, TICKS * 2, p - 12.0, 0.55));
                    }
                    if matches!(part, Intro | Outro) && (s / 4).is_multiple_of(2) {
                        self.music_box.push(n(t, TICKS, p, 0.45));
                    }
                }
            }
        }
        if part == Chip {
            Self::melody(&mut self.crushed, at, k, &THEME, -24.0, 0.7);
        }

        // ---- drums
        let groove = matches!(part, Groove | Chip | Turn | Theme | Finale) || (part == Rise && k >= 2);
        if groove {
            // half time: the kick on one and the and of two, the snare on three
            self.hit(at, "k", 1.0);
            self.hit(at + 6 * S, "k", 0.7);
            if k % 2 == 1 {
                self.hit(at + 10 * S, "k", 0.8);
            }
            self.hit(at + 8 * S, "s", 1.0);
            for s in (0..16).step_by(2) {
                self.hit(at + s * S, "h", if s % 4 == 0 { 0.32 } else { 0.22 });
            }
            if matches!(part, Theme | Finale | Turn) {
                for s in (1..16).step_by(2) {
                    let v = 0.08 + 0.08 * rand();
                    self.hit(at + s * S, "h", v);
                }
                self.hit(at + 14 * S, "o", 0.2);
            }
            // ghost snares
            if matches!(part, Theme | Finale | Chip) {
                self.hit(at + 11 * S, "ag", 0.3);
                self.hit(at + 15 * S, "ag", 0.25);
            }
        }
        if (part == Rise && k < 2) || (part == Intro && k + 2 >= len && len >= 4) {
            // the pulse before the beat: a muffled kick on the quarters
            for s in [0, 4, 8, 12] {
                self.hit(at + s * S, "k", 0.4 + 0.1 * k.min(3) as f32 / 3.0);
            }
        }
        if part == Peak {
            // the drop: dubstep half time, the kick pushing ahead of the
            // snare on three, a ghost before it, a stutter every fourth bar
            self.hit(at, "k", 1.0);
            self.hit(at + 8 * S, "s", 1.0);
            self.hit(at + 8 * S, "as", 0.6);
            if k.is_multiple_of(2) {
                self.hit(at + 3 * S, "k", 0.75);
            } else {
                self.hit(at + 10 * S, "k", 0.85);
                self.hit(at + 14 * S, "k", 0.6);
            }
            self.hit(at + 6 * S, "ag", 0.25);
            for s in (0..16).step_by(2) {
                self.hit(at + s * S, "h", if s % 4 == 0 { 0.28 } else { 0.18 });
            }
            if k % 4 == 3 {
                for i in 0..8 {
                    self.hit(at + 12 * S + i * S / 2, "as", 0.35 + 0.07 * i as f32);
                }
            }
        }
        if part == Stutter {
            for s in 0..16 {
                if s % 4 == 0 || rand() < 0.3 {
                    let v = 0.3 + 0.3 * rand();
                    self.hit(at + s * S, "h", v);
                }
            }
            let start = if k.is_multiple_of(2) { 8 } else { 4 };
            for i in 0..(16 - start) * 2 {
                self.hit(at + start * S + i * S / 2, "s", 0.2 + 0.025 * i as f32);
            }
            self.hit(at, "k", 0.9);
        }
        // the last bar of a section rolls into the next
        if last && matches!(part, Rise | Turn | Theme | Breakdown | Chip | Groove | Intro) {
            for i in 0..8 {
                self.hit(at + 8 * S + i * S, "s", 0.3 + 0.08 * i as f32);
            }
        }
        if k == 0 && matches!(part, Groove | Theme | Peak | Finale | Turn) {
            self.hit(at, "cr", 0.8);
        }
        if part == Finale && k.is_multiple_of(4) && k > 0 {
            self.hit(at, "cr", 0.7);
        }

        // ---- bass: the wubs, rhythms of LFO rates a bar, on the chord's
        // root an octave and a half under the staff
        let bass = c.root - 24.0;
        // (sixteenth, sixteenths long, rate 1..4 a beat, octave down?)
        let pattern: &[(u32, u32, usize, bool)] = match part {
            Groove | Chip => &[(0, 8, 1, false), (8, 4, 2, false), (12, 4, 4, false)],
            Turn => &[(0, 4, 2, false), (4, 4, 1, false), (8, 8, 3, false)],
            Theme => &[(0, 8, 1, false), (8, 8, 2, false)],
            Rise if k + 2 >= len => &[(0, 16, 1, false)],
            Stutter => &[(0, 16, 4, false)],
            Peak | Finale => match k % 4 {
                0 => &[(0, 6, 2, false), (6, 2, 4, false), (8, 8, 1, true)],
                1 => &[(0, 4, 3, false), (4, 4, 3, false), (8, 4, 2, true), (12, 4, 4, false)],
                2 => &[(0, 8, 1, true), (8, 8, 4, false)],
                _ => &[(0, 3, 2, false), (4, 3, 2, false), (8, 2, 4, true), (10, 2, 4, true), (12, 4, 3, false)],
            },
            _ => &[],
        };
        for &(s, l, rate, down) in pattern {
            let pitch = if down && bass > 30.0 { bass - 12.0 } else { bass };
            if let Some(lane) = self.wub.get_mut(rate - 1) {
                lane.push(n(at + s * S, l * S - S / 8, pitch, if part == Theme { 0.75 } else { 0.95 }));
            }
        }
        if matches!(part, Intro | Breakdown | Outro) || (part == Rise && k + 2 < len) {
            self.sub.push(n(at, B, bass, 0.55));
        }

        // ---- arpeggios: the chord in thirty-seconds on the chip, or
        // eighths on the saw pluck
        if matches!(part, Groove | Chip | Peak | Finale) || (part == Rise && k >= len / 2) {
            let up = if matches!(part, Peak | Finale) { 0.0 } else { -12.0 };
            let tones = [chord[0], chord[1], chord[2], chord[0] + 12.0];
            for i in 0..32u32 {
                let p = tones.get((i % 4) as usize).copied().unwrap_or(chord[0]);
                self.arp.push(n(at + i * S / 2, S / 2, p + up, if i % 8 == 0 { 0.5 } else { 0.32 }));
            }
        }
        if matches!(part, Turn | Theme | Breakdown) {
            let tones = [chord[0], chord[2], chord[1] + 12.0, chord[2], chord[0] + 12.0, chord[2], chord[1] + 12.0, chord[2] + 12.0];
            for (i, p) in tones.iter().enumerate() {
                self.pluck.push(n(at + i as u32 * 2 * S, 2 * S, p + 12.0, if part == Breakdown { 0.4 } else { 0.5 }));
            }
        }

        // ---- the lead
        match part {
            Turn => Self::melody(&mut self.lead, at, k, &COUNTER, -24.0, 0.75),
            Theme => Self::melody(&mut self.lead, at, k, &THEME, -24.0, 0.8),
            Peak | Finale => {
                Self::melody(&mut self.lead, at, k, &THEME, -12.0, 0.8);
                let from = (k % 4) * 16;
                for &(s, p, l) in &THEME {
                    if (from..from + 16).contains(&s) {
                        self.harm.push(n(at + (s - from) * S, l * S - S / 4, third_below(p) - 12.0, 0.55));
                    }
                }
            }
            _ => {}
        }
    }
}

/// The machines beside the band: the Teletype printing (clatter on the
/// sixteenths, its bell every other bar), the first CRT degaussing, the
/// keys' clicks, the last tube switched off. Times in beats.
struct Machines {
    bpm: f32,
    /// (from, to) beats the Teletype prints, and the keys click.
    printing: Vec<(f32, f32)>,
    clicking: Vec<(f32, f32)>,
    /// The beat the first tube comes on, and the beat the last goes off.
    degauss: Option<f32>,
    off: f32,
    sample: u64,
    last_step: i64,
    noise: White,
    click_f: Biquad,
    thud_f: Biquad,
    click: f32,
    thud: f32,
    bell: Osc,
    bell2: Osc,
    bell_env: f32,
    hum: Osc,
    whine: Osc,
    rng: u32,
}

impl Machines {
    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / 16_777_216.0
    }

    fn next(&mut self) -> f32 {
        let t = self.sample as f32 / SR;
        self.sample += 1;
        let beat = t * self.bpm / 60.0;
        let within = |spans: &[(f32, f32)]| spans.iter().any(|&(a, b)| beat >= a && beat < b);
        let step = (beat * 4.0).floor() as i64;
        if step != self.last_step {
            self.last_step = step;
            if within(&self.printing) {
                // a typebox striking: most sixteenths, the odd one missed
                if self.rand() < 0.8 {
                    self.click = 0.6 + 0.4 * self.rand();
                    self.thud = 0.5;
                }
                if step.rem_euclid(32) == 0 {
                    self.bell_env = 1.0;
                }
            }
            if within(&self.clicking) && self.rand() < 0.55 {
                self.click = 0.5 + 0.3 * self.rand();
            }
        }
        let k = 1.0 / SR;
        self.click *= 1.0 - k * 90.0;
        self.thud *= 1.0 - k * 40.0;
        self.bell_env *= 1.0 - k * 2.0;
        let w = self.noise.sample();
        let mut x = self.click_f.run(w) * self.click * 0.35 + self.thud_f.run(w) * self.thud * 0.5;
        x += (self.bell.next(2349.0) + 0.4 * self.bell2.next(2349.0 * 2.76)) * self.bell_env * 0.05;
        if let Some(d) = self.degauss {
            let s = (beat - d) * 60.0 / self.bpm;
            if (0.0..2.0).contains(&s) {
                let e = (s / 0.04).min(1.0) * (-s * 2.2).exp();
                x += (self.hum.next(60.0 - s * 15.0) + 0.25 * w) * e * 0.3;
                x += self.whine.next(15_734.0) * e * 0.004;
            }
        }
        let since = (beat - self.off) * 60.0 / self.bpm;
        if (0.0..2.0).contains(&since) {
            x += self.hum.next(900.0 * (-since * 5.0).exp() + 30.0) * (-since * 3.0).exp() * 0.12 + w * (-since * 40.0).exp() * 0.2;
        }
        x
    }
}

/// A band track: its name, instrument, notes, pan, room and whether mono.
type Member<'a> = (&'a str, &'a str, Vec<Note>, f32, f32, bool);

/// The score: the band's sequencer and the machines beside it.
pub struct Chip {
    seq: mixer::Seq,
    machines: Machines,
    seconds: f32,
    scratch: Vec<f32>,
    /// Below 28 Hz nothing is heard, only the limiter working: cut.
    floor: [Biquad; 2],
}

impl Chip {
    /// The score for a film's shots: each one's bars and name.
    pub fn new(bpm: f32, shots: &[(u32, String)]) -> Result<Chip, String> {
        let mut parts = Parts::default();
        let mut rng = 0x9e37_79b9u32;
        let mut bar0 = 0u32;
        let mut printing = Vec::new();
        let mut clicking = Vec::new();
        let mut degauss = None;
        for (bars, shot) in shots {
            let p = part(shot);
            for k in 0..*bars {
                parts.bar(p, k, *bars, (bar0 + k) * B, &mut rng);
            }
            let span = (bar0 as f32 * 4.0, (bar0 + bars) as f32 * 4.0);
            match p {
                Part::Intro => printing.push(span),
                Part::Stutter => clicking.push(span),
                // the first tube comes on after the Teletype's shots
                Part::Rise => {}
                _ => {
                    if degauss.is_none() {
                        degauss = Some(span.0);
                    }
                }
            }
            bar0 += bars;
        }
        let bars = bar0.max(1);
        let mut song = Song {
            bpm,
            key: 9,
            root: 45,
            form: vec![Section { name: "terminal".into(), bars, energy: 1.0, parts: 0xff, prog: 0, rests: vec![] }],
            chords: vec![0; bars as usize],
            chord_bars: 1,
            bus: song::Bus { lofi: 0.0, echo: 0.15, level: 0.78 },
            ..Song::default()
        };
        // name, instrument, notes, pan, room, mono
        let band: [Member; 7] = [
            ("kit", "kit", std::mem::take(&mut parts.kit), 0.0, 0.18, false),
            ("sub", "808 bass", std::mem::take(&mut parts.sub), 0.0, 0.0, true),
            ("pad", "dark pads", std::mem::take(&mut parts.pad), 0.0, 0.7, false),
            ("choir", "choir pads", std::mem::take(&mut parts.choir), 0.0, 0.75, false),
            ("bell", "glass", std::mem::take(&mut parts.bell), 0.25, 0.6, false),
            ("box", "music box", std::mem::take(&mut parts.music_box), -0.3, 0.6, false),
            ("pluck", "saw pluck", std::mem::take(&mut parts.pluck), -0.2, 0.45, false),
        ];
        for (id, (name, inst, mut notes, pan, room, mono)) in band.into_iter().enumerate() {
            let instrument = Instrument::named(inst).ok_or_else(|| format!("no instrument {inst}"))?;
            let mut track = Track::new(id as u64 + 1, name, instrument);
            track.pan = pan;
            track.room = room;
            track.mono = mono;
            notes.sort_by_key(|n| n.at);
            track.write(&notes.into(), bars);
            song.tracks.push(track);
        }
        let mut seq = mixer::Seq::of(&song);
        let chips: [(Vec<Note>, Pulse, f32, f32, f32); 4] = [
            (std::mem::take(&mut parts.lead), Pulse::new(0.3, 0.18, false), -0.1, 0.4, 0.42),
            (std::mem::take(&mut parts.harm), Pulse::new(0.18, 0.12, false), 0.2, 0.4, 0.26),
            (std::mem::take(&mut parts.arp), Pulse::new(0.25, 0.0, false), 0.3, 0.25, 0.2),
            (std::mem::take(&mut parts.crushed), Pulse::new(0.12, 0.15, true), -0.2, 0.35, 0.36),
        ];
        for (i, (mut notes, voice, pan, room, level)) in chips.into_iter().enumerate() {
            notes.sort_by_key(|n| n.at);
            let strip = song::Strip { level, ..song::Strip::default() };
            let mut track = mixer::Track::new(100 + i as u64, mixer::Sounding::Own(Box::new(voice)), strip, notes.into());
            track.pan = pan;
            track.room = room;
            seq.add(seq.tracks.len(), track);
        }
        for (i, notes) in parts.wub.iter_mut().enumerate() {
            let mut notes = std::mem::take(notes);
            notes.sort_by_key(|n| n.at);
            let strip = song::Strip { level: 0.95, ..song::Strip::default() };
            let voice = Wub::new((i + 1) as f32, bpm, crate::voices::Timbre::FILM);
            let mut track = mixer::Track::new(200 + i as u64, mixer::Sounding::Own(Box::new(voice)), strip, notes.into());
            track.room = 0.05;
            seq.add(seq.tracks.len(), track);
        }
        seq.warm();
        let seconds = bars as f32 * 240.0 / bpm + 3.0;
        let machines = Machines {
            bpm,
            printing,
            clicking,
            degauss,
            off: bars as f32 * 4.0 - 1.0,
            sample: 0,
            last_step: -1,
            noise: White::new(26),
            click_f: Biquad::bandpass(SR, 3400.0, 1.4),
            thud_f: Biquad::lowpass(SR, 400.0, 0.8),
            click: 0.0,
            thud: 0.0,
            bell: Osc::new(SR, Wave::Sine),
            bell2: Osc::new(SR, Wave::Sine),
            bell_env: 0.0,
            hum: Osc::new(SR, Wave::Sine),
            whine: Osc::new(SR, Wave::Sine),
            rng: 0x1234_5678,
        };
        let floor = [Biquad::highpass(SR, 28.0, 0.707), Biquad::highpass(SR, 28.0, 0.707)];
        Ok(Chip { seq, machines, seconds, scratch: Vec::new(), floor })
    }

    /// The song's length in seconds, with its tail.
    pub fn seconds(&self) -> f32 {
        self.seconds
    }
}

impl play::Render for Chip {
    fn render(&mut self, out: &mut [f32]) {
        self.scratch.resize(out.len(), 0.0);
        self.scratch.fill(0.0);
        play::Render::render(&mut self.seq, &mut self.scratch);
        let end = self.seconds - 3.0;
        for ([l, r], [a, b]) in out.as_chunks_mut::<2>().0.iter_mut().zip(self.scratch.as_chunks::<2>().0) {
            let t = self.machines.sample as f32 / SR;
            let fade = (1.0 - (t - end) / 3.0).clamp(0.0, 1.0);
            let m = self.machines.next();
            let [fl, fr] = &mut self.floor;
            *l = play::soft(fl.run(a + m) * fade);
            *r = play::soft(fr.run(b + m) * fade);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_score_is_loud_finite_and_follows_the_film() {
        let shots: Vec<(u32, String)> = [(2, "teletype"), (2, "vt100"), (2, "vt220"), (1, "end")]
            .iter()
            .map(|(b, s)| (*b, s.to_string()))
            .collect();
        let mut c = Chip::new(140.0, &shots).unwrap_or_else(|e| panic!("{e}"));
        let n = (c.seconds() * SR) as usize;
        let mut buf = vec![0.0f32; n * 2];
        for chunk in buf.chunks_mut(1024) {
            play::Render::render(&mut c, chunk);
        }
        assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        let bar = (240.0 / 140.0 * SR) as usize * 2;
        let rms = |a: usize, b: usize| {
            let s = buf.get(a..b).unwrap_or(&[]);
            (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
        };
        let intro = rms(0, bar);
        let peak = rms(4 * bar, 6 * bar);
        eprintln!("intro {intro:.3} peak {peak:.3}");
        assert!(peak > intro * 1.3 && peak > 0.05);
        assert_eq!(third_below(76.0), 72.0); // E5 to C5
        assert_eq!(third_below(69.0), 65.0);
        assert_eq!(third_below(80.0), 76.0);
    }
}
