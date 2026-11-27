//! grammar's voices, moved in as they were: four-operator FM and morphing
//! wavetable voices, FM/noise drums, and audio/dsp's guitar chain, mixed
//! into their own reverb, echo and master stage with an optional lo-fi tape
//! colour, as grammar mixed them. A part whose instrument is one of grammar's
//! ([`wheel::Instrument::voice`]) plays here, one channel a part; the band
//! sums this mix with its own. What audio/dsp lacks (a four-operator FM
//! voice with routings, morphing wavetable frames) is logged in the band's
//! NEEDS.jsonl; the instrument library ([`patch`]) is grammar's own.
//!
//! Real-time rule: [`synth::Synth::render`] allocates, locks and frees
//! nothing; every buffer is made in `new`.

pub mod drum;
pub mod fm;
pub mod patch;
pub mod synth;
pub mod wavetable;

use std::sync::{Arc, OnceLock};

/// The wavetables, built once for every player.
pub fn sets() -> Arc<Vec<wavetable::WaveSet>> {
    static SETS: OnceLock<Arc<Vec<wavetable::WaveSet>>> = OnceLock::new();
    Arc::clone(SETS.get_or_init(|| Arc::new(wavetable::library())))
}

use dsp::SR;
pub const TAU: f32 = std::f32::consts::TAU;

/// Attack, decay, sustain level, release; times in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adsr {
    pub a: f32,
    pub d: f32,
    pub s: f32,
    pub r: f32,
}

pub const fn adsr(a: f32, d: f32, s: f32, r: f32) -> Adsr {
    Adsr { a, d, s, r }
}

/// A linear attack, then exponential decay to sustain and exponential release.
#[derive(Clone, Copy, Debug, Default)]
pub struct Env {
    stage: u8,
    pub level: f32,
    inc: f32,
    dk: f32,
    rk: f32,
    s: f32,
}

fn coef(seconds: f32) -> f32 {
    1.0 - (-1.0 / (seconds.max(1e-4) * SR)).exp()
}

impl Env {
    pub fn start(&mut self, p: &Adsr) {
        self.stage = 1;
        self.inc = 1.0 / (p.a.max(1e-4) * SR);
        self.dk = coef(p.d / 4.0);
        self.rk = coef(p.r / 4.0);
        self.s = p.s;
    }

    pub fn release(&mut self) {
        if self.stage != 0 {
            self.stage = 3;
        }
    }

    pub fn done(&self) -> bool {
        self.stage == 0
    }

    pub fn releasing(&self) -> bool {
        self.stage == 3
    }

    pub fn tick(&mut self) -> f32 {
        match self.stage {
            1 => {
                self.level += self.inc;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = 2;
                }
            }
            2 => self.level += (self.s - self.level) * self.dk,
            3 => {
                self.level -= self.level * self.rk;
                if self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = 0;
                }
            }
            _ => self.level = 0.0,
        }
        self.level
    }
}

/// A state-variable filter (Chamberlin, oversampled twice for stability).
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    pub low: f32,
    pub band: f32,
}

impl Svf {
    /// Returns (low, band, high) for input `x` at cutoff `hz` and damping `q` (0.05..2).
    pub fn run(&mut self, x: f32, hz: f32, q: f32) -> (f32, f32, f32) {
        let f = 2.0 * (std::f32::consts::PI * hz.clamp(20.0, SR * 0.2) / (2.0 * SR)).sin();
        let mut high = 0.0;
        for _ in 0..2 {
            high = x - self.low - q * self.band;
            self.band += f * high;
            self.low += f * self.band;
        }
        if !self.low.is_finite() || !self.band.is_finite() {
            *self = Svf::default();
        }
        (self.low, self.band, high)
    }
}

/// White noise from a 32-bit xorshift.
#[derive(Clone, Copy, Debug)]
pub struct Noise(pub u32);

impl Noise {
    pub fn tick(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// A delayed vibrato: depth in semitones reached after `delay` seconds.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Vibrato {
    pub rate: f32,
    pub depth: f32,
    pub delay: f32,
}

impl Vibrato {
    /// The pitch ratio at `t` seconds into the note.
    pub fn ratio(&self, t: f32, phase: f32) -> f32 {
        if self.depth <= 0.0 {
            return 1.0;
        }
        let ramp = (t / self.delay.max(0.01)).min(1.0);
        let semis = self.depth * ramp * (TAU * phase).sin();
        2f32.powf(semis / 12.0)
    }
}
