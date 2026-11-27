//! Ready voices built from the blocks: harpsichord, organ, choir and a
//! dark pad. Each plays one note at a time (pair it with
//! [`crate::Voices`] for chords) and says when it is done.

use crate::env::Adsr;
use crate::filter::Svf;
use crate::formant::Formant;
use crate::hz;
use crate::modal::Modal;
use crate::noise::{Pink, White};
use crate::osc::{Osc, Wave, sin_turns};
use crate::string::KsString;

/// A harpsichord voice: two strings per key (an 8' and a 4' an octave up,
/// slightly apart in tune) plucked hard near the end by a quill, into a
/// soundboard; the damper stops the note quickly on release.
#[derive(Clone)]
pub struct Harpsichord {
    rate: f32,
    strings: [KsString; 2],
    board: Modal<4>,
    note: f32,
    level: f32,
    held: bool,
    /// The 4' (octave) string's level, 0..1.
    pub octave: f32,
}

impl Harpsichord {
    pub fn new(rate: f32, seed: u32) -> Harpsichord {
        Harpsichord {
            rate,
            strings: [
                KsString::new(rate, 30.0, 220.0, 4.0, 0.92, seed),
                KsString::new(rate, 60.0, 440.0, 3.0, 0.95, seed.wrapping_add(7)),
            ],
            board: Modal::new(
                rate,
                [
                    (190.0, 0.06, 0.4),
                    (420.0, 0.05, 0.3),
                    (1150.0, 0.03, 0.25),
                    (2700.0, 0.02, 0.15),
                ],
            ),
            note: 0.0,
            level: 0.0,
            held: false,
            octave: 0.5,
        }
    }

    /// Plucks MIDI `note` at `vel` 0..1 (a harpsichord barely changes with
    /// touch: velocity mostly sets the level).
    pub fn note_on(&mut self, note: f32, vel: f32) {
        self.note = note;
        self.held = true;
        self.level = 0.3 + 0.7 * vel.clamp(0.0, 1.0);
        // Low notes ring longer than high ones, like real strings.
        let ring = (8.0 - 0.06 * note).clamp(1.0, 6.0);
        let [eight, four] = &mut self.strings;
        eight.tune(hz(note), ring);
        eight.pick(1.0, 0.12, 0.95);
        four.tune(hz(note + 12.0) * 1.0015, ring * 0.7);
        four.pick(1.0, 0.09, 1.0);
    }

    /// The damper falls on the strings.
    pub fn note_off(&mut self) {
        self.held = false;
        let f = hz(self.note);
        for (s, k) in self.strings.iter_mut().zip([1.0, 2.0]) {
            s.tune(f * k, 0.12);
        }
    }

    pub fn done(&self) -> bool {
        !self.held && self.level < 1e-4
    }

    pub fn run(&mut self) -> f32 {
        let [eight, four] = &mut self.strings;
        let s = eight.run(0.0) + self.octave * four.run(0.0);
        if !self.held {
            // Count down to "done" once the damper has had its time.
            self.level *= (-1.0 / (0.15 * self.rate)).exp();
        }
        (s + 0.3 * self.board.run(s)) * self.level * 0.4
    }
}

/// A drawbar organ: nine sine drawbars (16', 5⅓', 8', 4', 2⅔', 2', 1⅗',
/// 1⅓', 1'), a key click at each press and release, and optional
/// percussion (a decaying 2nd or 3rd harmonic on the attack). Run it into
/// [`crate::modulate::Rotary`] for the spinning-speaker sound.
#[derive(Clone)]
pub struct Organ {
    rate: f32,
    phases: [f32; 9],
    freq: f32,
    env: Adsr,
    click: f32,
    click_tone: Svf,
    perc: f32,
    noise: White,
    /// Drawbar levels 0..8, as on the instrument.
    pub drawbars: [f32; 9],
    /// Percussion on the 3rd harmonic (`true`) or the 2nd; `None` is off.
    pub percussion: Option<bool>,
}

const FEET: [f32; 9] = [0.5, 1.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0];

impl Organ {
    /// Starts with the full, dark registration of dungeon synth: 88 8000 000.
    pub fn new(rate: f32, seed: u32) -> Organ {
        Organ {
            rate,
            phases: [0.0; 9],
            freq: 0.0,
            env: Adsr::new(rate, 0.004, 0.0, 1.0, 0.012),
            click: 0.0,
            click_tone: Svf::new(rate, 2500.0, 0.8),
            perc: 0.0,
            noise: White::new(seed),
            drawbars: [8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            percussion: None,
        }
    }

    pub fn note_on(&mut self, note: f32) {
        self.freq = hz(note);
        self.env.gate(true);
        self.click = 1.0;
        self.perc = 1.0;
    }

    pub fn note_off(&mut self) {
        self.env.gate(false);
        self.click = 0.5;
    }

    pub fn done(&self) -> bool {
        self.env.done() && self.click < 1e-4
    }

    pub fn run(&mut self) -> f32 {
        let mut tone = 0.0;
        for ((p, ratio), bar) in self.phases.iter_mut().zip(FEET).zip(self.drawbars) {
            let f = self.freq * ratio;
            // Tone wheels above the top of the band are left out, as on a
            // real organ's foldback.
            if f < self.rate * 0.45 {
                tone += sin_turns(*p) * bar.clamp(0.0, 8.0) / 8.0;
            }
            *p = (*p + f / self.rate).fract();
        }
        if let Some(third) = self.percussion {
            let k = if third { 4 } else { 3 };
            tone += 0.8 * self.perc * self.phases.get(k).map_or(0.0, |p| sin_turns(*p));
            self.perc *= (-1.0 / (0.2 * self.rate)).exp();
        }
        let click = self.click_tone.run(self.noise.sample()).band * self.click;
        self.click *= (-1.0 / (0.002 * self.rate)).exp();
        (tone * self.env.sample() * 0.25) + click * 0.1
    }
}

/// A choir voice: `SINGERS` voices on one note, each a saw with its own
/// small detune and vibrato, plus breath, through a vowel filter that
/// drifts slowly; slow attack and release. A dark "aah" at `vowel` 0, an
/// "ooh" at 4.
#[derive(Clone)]
pub struct Choir<const SINGERS: usize> {
    rate: f32,
    singers: [(Osc, f32, f32, f32); SINGERS],
    formant: Formant,
    breath: Pink,
    env: Adsr,
    freq: f32,
    drift: f32,
    /// 0 (a) .. 4 (u).
    pub vowel: f32,
    /// Vibrato depth in semitones.
    pub vibrato: f32,
}

impl<const SINGERS: usize> Choir<SINGERS> {
    pub fn new(rate: f32, seed: u32) -> Choir<SINGERS> {
        let mut rng = White::new(seed);
        Choir {
            rate,
            singers: std::array::from_fn(|_| {
                let detune = 1.0 + 0.006 * rng.sample();
                let vib_rate = 5.0 + 0.8 * rng.sample();
                let phase = 0.5 + 0.5 * rng.sample();
                (
                    Osc::new(rate, Wave::Saw).at(phase),
                    detune,
                    vib_rate / rate,
                    phase,
                )
            }),
            formant: Formant::new(rate, 0.0),
            breath: Pink::new(seed.wrapping_add(3)),
            env: Adsr::new(rate, 0.5, 0.3, 0.85, 1.2),
            freq: 220.0,
            drift: 0.0,
            vowel: 0.0,
            vibrato: 0.15,
        }
    }

    pub fn note_on(&mut self, note: f32) {
        self.freq = hz(note);
        self.env.gate(true);
    }

    pub fn note_off(&mut self) {
        self.env.gate(false);
    }

    pub fn done(&self) -> bool {
        self.env.done()
    }

    pub fn run(&mut self) -> f32 {
        let mut sum = 0.0;
        for (osc, detune, step, vib) in &mut self.singers {
            *vib = (*vib + *step).fract();
            let bend = 1.0 + 0.0578 * self.vibrato * sin_turns(*vib);
            sum += osc.next(self.freq * *detune * bend);
        }
        sum /= SINGERS.max(1) as f32;
        self.drift = (self.drift + 0.07 / self.rate).fract();
        // A smaller vocal tract for high notes keeps the vowel singable.
        let shift = (self.freq / 220.0).powf(0.15);
        self.formant.set(
            (self.vowel + 0.3 * sin_turns(self.drift)).clamp(0.0, 4.0),
            shift,
        );
        let voice = sum + 0.15 * self.breath.sample();
        self.formant.run(voice) * self.env.sample() * 1.5
    }
}

/// A dark pad: seven detuned saws (a supersaw) through a resonant
/// low-pass that breathes slowly, with a slow swell. `bright` 0..1 opens
/// the filter; `spread` is the detune in cents.
#[derive(Clone)]
pub struct Pad {
    rate: f32,
    saws: [Osc; 7],
    filter: Svf,
    env: Adsr,
    freq: f32,
    lfo: f32,
    pub bright: f32,
    pub spread: f32,
}

const SPREAD: [f32; 7] = [-1.0, -0.62, -0.3, 0.0, 0.3, 0.62, 1.0];

impl Pad {
    pub fn new(rate: f32) -> Pad {
        Pad {
            rate,
            saws: std::array::from_fn(|i| Osc::new(rate, Wave::Saw).at(i as f32 * 0.137)),
            filter: Svf::new(rate, 800.0, 1.2),
            env: Adsr::new(rate, 1.2, 0.5, 0.8, 2.0),
            freq: 110.0,
            lfo: 0.0,
            bright: 0.3,
            spread: 18.0,
        }
    }

    pub fn note_on(&mut self, note: f32) {
        self.freq = hz(note);
        self.env.gate(true);
    }

    pub fn note_off(&mut self) {
        self.env.gate(false);
    }

    pub fn done(&self) -> bool {
        self.env.done()
    }

    pub fn run(&mut self) -> f32 {
        let mut sum = 0.0;
        for (saw, s) in self.saws.iter_mut().zip(SPREAD) {
            let cents = s * self.spread;
            sum += saw.next(self.freq * 2f32.powf(cents / 1200.0));
        }
        self.lfo = (self.lfo + 0.11 / self.rate).fract();
        let cutoff = self.freq
            * (1.5 + 10.0 * self.bright.clamp(0.0, 1.0))
            * (1.0 + 0.3 * sin_turns(self.lfo));
        self.filter.set(self.rate, cutoff, 1.2);
        self.filter.run(sum / 7.0).low * self.env.sample()
    }
}
