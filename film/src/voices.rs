//! Voices of the film's own, played by the sequencer beside its
//! instruments: a chip pulse lead and a dubstep wub. Each is an
//! [`instruments::Voice`].

use dsp::{Osc, SR, Svf, Wave};
use instruments::{Sound, Voice};

/// A chip voice: a pulse wave with its width swept, a glide between
/// notes, vibrato that comes in on a held note; crushed to 6 bits at 11
/// kHz when `crush` (the PET's).
pub struct Pulse {
    osc: Osc,
    pitch: f32,
    glide: f32,
    left: u64,
    age: u64,
    env: f32,
    loud: f32,
    width: f32,
    vibrato: f32,
    crush: bool,
    hold: f32,
    held: f32,
}

impl Pulse {
    pub fn new(width: f32, vibrato: f32, crush: bool) -> Pulse {
        Pulse { osc: Osc::new(SR, Wave::Pulse(width)), pitch: 69.0, glide: 69.0, left: 0, age: 0, env: 0.0, loud: 0.0, width, vibrato, crush, hold: 0.0, held: 0.0 }
    }
}

impl Voice for Pulse {
    fn strike(&mut self, sound: Sound, loud: f32, frames: u64) {
        if let Some(p) = sound.pitch() {
            if self.env < 0.01 {
                self.glide = p;
            }
            self.pitch = p;
            self.left = frames;
            self.age = 0;
            self.loud = loud;
        }
    }

    fn render(&mut self, out: &mut [f32]) {
        let attack = 1.0 - (-1.0 / (0.003 * SR)).exp();
        let release = 1.0 - (-1.0 / (0.05 * SR)).exp();
        let slide = 1.0 - (-1.0 / (0.015 * SR)).exp();
        for [l, r] in out.as_chunks_mut::<2>().0 {
            let on = self.left > 0;
            self.left = self.left.saturating_sub(1);
            let target = if on { self.loud } else { 0.0 };
            self.env += (target - self.env) * if on { attack } else { release };
            self.glide += (self.pitch - self.glide) * slide;
            let sec = self.age as f32 / SR;
            self.age += 1;
            let vib = ((sec - 0.18) / 0.3).clamp(0.0, 1.0) * self.vibrato * (sec * 5.5 * std::f32::consts::TAU).sin();
            self.osc.wave = Wave::Pulse(self.width + 0.12 * (sec * 0.8 + self.glide * 0.1).sin());
            let mut x = self.osc.next(dsp::hz(self.glide + vib)) * self.env * 0.22;
            if self.crush {
                self.hold += 11_025.0 / SR;
                if self.hold >= 1.0 {
                    self.hold -= 1.0;
                    self.held = (x * 32.0).round() / 32.0;
                }
                x = self.held;
            }
            *l += x;
            *r += x;
        }
    }

    fn hush(&mut self) {
        self.left = 0;
        self.env = 0.0;
    }

    fn holds(&self) -> bool {
        true
    }
}

/// How a wub sounds: where its filter rests and how far it opens, its
/// resonance and drive, how far apart its saws are, and how many octaves
/// over the note they sit (the sine sub stays on the note).
#[derive(Clone, Copy, Debug)]
pub struct Timbre {
    pub low: f32,
    pub open: f32,
    pub resonance: f32,
    pub drive: f32,
    pub detune: f32,
    pub octave: f32,
    pub sub: f32,
}

impl Timbre {
    /// TERMINAL COLLECTIVE's: deep and round.
    pub const FILM: Timbre = Timbre { low: 90.0, open: 1100.0, resonance: 1.6, drive: 1.6, detune: 0.003, octave: 2.0, sub: 0.5 };
}

/// The wub: two saws a few cents apart, an octave or two over the note,
/// through a low-pass whose cutoff an LFO opens and shuts `rate` times a
/// beat (shut at the note's start, so each one says "wub"), driven; a
/// clean sine on the note itself holds the floor. Mono, centred.
pub struct Wub {
    rate: f32,
    bpm: f32,
    timbre: Timbre,
    saws: [Osc; 2],
    sub: Osc,
    filter: Svf,
    pitch: f32,
    left: u64,
    age: u64,
    env: f32,
    loud: f32,
}

impl Wub {
    pub fn new(rate: f32, bpm: f32, timbre: Timbre) -> Wub {
        Wub {
            rate,
            bpm,
            timbre,
            saws: [Osc::new(SR, Wave::Saw), Osc::new(SR, Wave::Saw).at(0.37)],
            sub: Osc::new(SR, Wave::Sine),
            filter: Svf::new(SR, 100.0, 1.6),
            pitch: 33.0,
            left: 0,
            age: 0,
            env: 0.0,
            loud: 0.0,
        }
    }
}

impl Voice for Wub {
    fn strike(&mut self, sound: Sound, loud: f32, frames: u64) {
        if let Some(p) = sound.pitch() {
            self.pitch = p;
            self.left = frames;
            self.age = 0;
            self.loud = loud;
        }
    }

    fn render(&mut self, out: &mut [f32]) {
        let attack = 1.0 - (-1.0 / (0.004 * SR)).exp();
        let release = 1.0 - (-1.0 / (0.03 * SR)).exp();
        let t = self.timbre;
        for [l, r] in out.as_chunks_mut::<2>().0 {
            let on = self.left > 0;
            self.left = self.left.saturating_sub(1);
            let target = if on { self.loud } else { 0.0 };
            self.env += (target - self.env) * if on { attack } else { release };
            if self.env < 1e-5 && !on {
                continue;
            }
            let beats = self.age as f32 / SR * self.bpm / 60.0;
            self.age += 1;
            let lfo = 0.5 - 0.5 * (beats * self.rate * std::f32::consts::TAU).cos();
            let cutoff = t.low + t.open * lfo * lfo * self.loud;
            let f = dsp::hz(self.pitch);
            let raw = self.saws[0].next(f * t.octave * (1.0 + t.detune)) + self.saws[1].next(f * t.octave * (1.0 - t.detune));
            let low = self.filter.tick(SR, cutoff, t.resonance, raw).low;
            let wub = (low * t.drive).tanh() * 0.42;
            let floor = self.sub.next(f) * t.sub;
            let x = (wub + floor) * self.env;
            *l += x;
            *r += x;
        }
    }

    fn hush(&mut self) {
        self.left = 0;
        self.env = 0.0;
    }

    fn holds(&self) -> bool {
        true
    }
}
