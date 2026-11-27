//! Oscillators: band-limited classic waves (PolyBLEP), a cheap sine, and
//! mip-mapped wavetables.
//!
//! Phases are in turns (0..1); `dt` is the phase step per sample
//! (frequency / rate).

use std::f32::consts::TAU;

/// The correction that takes the step out of a saw at its wrap (PolyBLEP), so
/// a saw doesn't alias. `t` is the phase in 0..1, `dt` the phase step.
pub fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        2.0 * x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}

/// The integral of [`blep`] (PolyBLAMP): rounds a corner where the slope
/// jumps, for triangles. Scaled for a slope change of 1 per sample.
pub fn blamp(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt - 1.0;
        -x * x * x / 3.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt + 1.0;
        x * x * x / 3.0
    } else {
        0.0
    }
}

/// A band-limited saw from a phase in 0..1 and its per-sample step.
pub fn saw(t: f32, dt: f32) -> f32 {
    2.0 * t - 1.0 - blep(t, dt)
}

/// A band-limited square (50% pulse).
pub fn square(t: f32, dt: f32) -> f32 {
    pulse(t, dt, 0.5)
}

/// A band-limited pulse, high for the first `width` (0..1) of each turn.
pub fn pulse(t: f32, dt: f32, width: f32) -> f32 {
    let dt = if dt.is_finite() {
        dt.abs().min(0.5)
    } else {
        0.0
    };
    let w = width.max(dt).min(1.0 - dt);
    let naive = if t < w { 1.0 } else { -1.0 };
    let fall = (t - w + 1.0).fract();
    naive + blep(t, dt) - blep(fall, dt)
}

/// A band-limited triangle: +1 at the turn's start, -1 halfway.
pub fn triangle(t: f32, dt: f32) -> f32 {
    let naive = 4.0 * (t - 0.5).abs() - 1.0;
    let half = (t + 0.5).fract();
    naive - 8.0 * dt * blamp(t, dt) + 8.0 * dt * blamp(half, dt)
}

/// A sine of `t` turns, cheaper than `f32::sin`: within 4e-6 of it.
pub fn sin_turns(t: f32) -> f32 {
    let mut x = t - t.round();
    // Fold into a quarter turn either side of zero.
    if x > 0.25 {
        x = 0.5 - x;
    } else if x < -0.25 {
        x = -0.5 - x;
    }
    let y = x * TAU;
    let y2 = y * y;
    y * (1.0 - y2 / 6.0 * (1.0 - y2 / 20.0 * (1.0 - y2 / 42.0 * (1.0 - y2 / 72.0))))
}

/// A bare phase that reads as any wave: advance it once per sample, then
/// ask for as many shapes as you like from that one phase (crossfade a saw
/// into a square without two oscillators drifting apart). `Default` is a
/// phase at 0.
#[derive(Clone, Copy, Debug, Default)]
pub struct Phase {
    t: f32,
    dt: f32,
}

impl Phase {
    /// Steps for `freq` Hz at `rate`; negative runs backwards.
    pub fn advance(&mut self, rate: f32, freq: f32) {
        let dt = freq / rate;
        let dt = if dt.is_finite() {
            dt.clamp(-0.5, 0.5)
        } else {
            0.0
        };
        self.dt = dt.abs();
        self.t = if self.t.is_finite() {
            (self.t + dt).rem_euclid(1.0)
        } else {
            0.0
        };
    }

    /// Where it is, in turns.
    pub fn turns(&self) -> f32 {
        self.t
    }

    pub fn sine(&self) -> f32 {
        sin_turns(self.t)
    }

    pub fn saw(&self) -> f32 {
        saw(self.t, self.dt)
    }

    pub fn square(&self) -> f32 {
        square(self.t, self.dt)
    }

    pub fn pulse(&self, width: f32) -> f32 {
        pulse(self.t, self.dt, width)
    }

    /// A pulse with its average taken out, so changing the width doesn't
    /// move it off centre.
    pub fn pulse_centred(&self, width: f32) -> f32 {
        let w = width.max(self.dt).min(1.0 - self.dt);
        pulse(self.t, self.dt, width) - (2.0 * w - 1.0)
    }

    pub fn triangle(&self) -> f32 {
        triangle(self.t, self.dt)
    }
}

/// The classic waves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wave {
    Sine,
    Saw,
    Square,
    /// A pulse of this width (0..1): narrow is nasal.
    Pulse(f32),
    Triangle,
}

/// A running oscillator: a phase and a wave. The frequency is given every
/// sample, so glides, vibrato and FM need nothing extra.
#[derive(Clone, Copy, Debug)]
pub struct Osc {
    rate: f32,
    phase: f32,
    pub wave: Wave,
}

impl Osc {
    pub fn new(rate: f32, wave: Wave) -> Osc {
        Osc {
            rate,
            phase: 0.0,
            wave,
        }
    }

    /// Starts at `phase` turns instead of 0.
    pub fn at(mut self, phase: f32) -> Osc {
        self.phase = phase - phase.floor();
        self
    }

    pub fn phase(&self) -> f32 {
        self.phase
    }

    /// Steps the phase for `freq` Hz and returns the phase before the step
    /// and the step's size, for reading a [`Wavetable`] or a custom shape.
    /// A negative frequency runs the phase backwards (through-zero FM); a
    /// frequency that isn't a number counts as 0.
    pub fn advance(&mut self, freq: f32) -> (f32, f32) {
        let dt = freq / self.rate;
        let dt = if dt.is_finite() {
            dt.clamp(-0.5, 0.5)
        } else {
            0.0
        };
        let t = if self.phase.is_finite() {
            self.phase
        } else {
            0.0
        };
        self.phase = (t + dt).rem_euclid(1.0);
        (t, dt.abs())
    }

    /// The next sample at `freq` Hz, in -1..1.
    pub fn next(&mut self, freq: f32) -> f32 {
        let (t, dt) = self.advance(freq);
        match self.wave {
            Wave::Sine => sin_turns(t),
            Wave::Saw => saw(t, dt),
            Wave::Square => square(t, dt),
            Wave::Pulse(w) => pulse(t, dt, w),
            Wave::Triangle => triangle(t, dt),
        }
    }
}

const TABLE: usize = 2048;
const LEVELS: usize = 11;

/// One cycle of a wave made from harmonics, stored once per octave with the
/// harmonics that would alias at that octave left out (mip levels), so any
/// note reads a table that is band-limited for it.
#[derive(Clone)]
pub struct Wavetable {
    /// `LEVELS` tables of `TABLE` samples each; level `i` keeps at most
    /// `TABLE / 2 >> i` harmonics.
    levels: Vec<f32>,
}

impl Wavetable {
    /// `harmonics[k]` is the amplitude of harmonic `k + 1` (sine phase).
    /// The loudest level is scaled to peak at 1.
    pub fn from_harmonics(harmonics: &[f32]) -> Wavetable {
        let mut levels = vec![0.0f32; TABLE * LEVELS];
        for (i, table) in levels.as_chunks_mut::<TABLE>().0.iter_mut().enumerate() {
            let keep = harmonics.len().min((TABLE / 2) >> i);
            for (k, amp) in harmonics.iter().take(keep).enumerate() {
                if *amp == 0.0 {
                    continue;
                }
                let h = (k + 1) as f32;
                for (j, s) in table.iter_mut().enumerate() {
                    *s += amp * (TAU * h * j as f32 / TABLE as f32).sin();
                }
            }
        }
        let peak = levels.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        if peak > 0.0 {
            for s in &mut levels {
                *s /= peak;
            }
        }
        Wavetable { levels }
    }

    /// The table at phase `t` (turns) for a phase step `dt`, interpolated.
    pub fn at(&self, t: f32, dt: f32) -> f32 {
        // The highest harmonic that fits below Nyquist is 0.5 / dt; pick the
        // first level whose harmonic count is at most that.
        let fits = 0.5 / dt.max(1e-9);
        let mut level = 0;
        while level + 1 < LEVELS && ((TABLE / 2) >> level) as f32 > fits {
            level += 1;
        }
        let pos = (t - t.floor()) * TABLE as f32;
        let i = pos as usize % TABLE;
        let frac = pos - pos.floor();
        let base = level * TABLE;
        let a = self.levels.get(base + i).copied().unwrap_or(0.0);
        let b = self
            .levels
            .get(base + (i + 1) % TABLE)
            .copied()
            .unwrap_or(0.0);
        a + (b - a) * frac
    }
}
