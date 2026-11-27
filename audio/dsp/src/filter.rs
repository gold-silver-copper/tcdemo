//! Filters: the RBJ biquad in every mode, a one-pole and a state-variable
//! filter whose cutoff can move every sample.

use std::f32::consts::{PI, TAU};

/// A second-order filter (RBJ cookbook), transposed direct form II. The
/// default passes sound through unchanged. It computes in double precision:
/// in single precision a cutoff far below the sample rate (a 28 Hz high-pass)
/// rounds into audible noise.
///
/// Every constructor takes the sample rate first; the frequency is clamped
/// to 10 Hz..0.45 × `rate` and `q` to at least 0.05.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Default for Biquad {
    fn default() -> Biquad {
        Biquad::identity()
    }
}

impl Biquad {
    pub fn identity() -> Biquad {
        Biquad {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn new(b: [f32; 3], a: [f32; 3]) -> Biquad {
        let [b0, b1, b2] = b.map(f64::from);
        let [a0, a1, a2] = a.map(f64::from);
        Biquad {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn parts(rate: f32, freq: f32, q: f32) -> (f32, f32) {
        let w = TAU * freq.max(10.0).min(rate * 0.45) / rate;
        (w.cos(), w.sin() / (2.0 * q.max(0.05)))
    }

    pub fn lowpass(rate: f32, freq: f32, q: f32) -> Biquad {
        let (c, a) = Biquad::parts(rate, freq, q);
        Biquad::new(
            [(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0],
            [1.0 + a, -2.0 * c, 1.0 - a],
        )
    }

    pub fn highpass(rate: f32, freq: f32, q: f32) -> Biquad {
        let (c, a) = Biquad::parts(rate, freq, q);
        Biquad::new(
            [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0],
            [1.0 + a, -2.0 * c, 1.0 - a],
        )
    }

    /// Unity gain at the centre.
    pub fn bandpass(rate: f32, freq: f32, q: f32) -> Biquad {
        let (c, a) = Biquad::parts(rate, freq, q);
        Biquad::new([a, 0.0, -a], [1.0 + a, -2.0 * c, 1.0 - a])
    }

    /// Silence at the centre, unity far from it.
    pub fn notch(rate: f32, freq: f32, q: f32) -> Biquad {
        let (c, a) = Biquad::parts(rate, freq, q);
        Biquad::new([1.0, -2.0 * c, 1.0], [1.0 + a, -2.0 * c, 1.0 - a])
    }

    /// Unity gain everywhere; the phase turns through 180° at `freq`.
    pub fn allpass(rate: f32, freq: f32, q: f32) -> Biquad {
        let (c, a) = Biquad::parts(rate, freq, q);
        Biquad::new([1.0 - a, -2.0 * c, 1.0 + a], [1.0 + a, -2.0 * c, 1.0 - a])
    }

    /// A bell: `db` of boost (or cut) around `freq`.
    pub fn peak(rate: f32, freq: f32, q: f32, db: f32) -> Biquad {
        let (c, a) = Biquad::parts(rate, freq, q);
        let g = 10f32.powf(db / 40.0);
        Biquad::new(
            [1.0 + a * g, -2.0 * c, 1.0 - a * g],
            [1.0 + a / g, -2.0 * c, 1.0 - a / g],
        )
    }

    /// `db` of gain below `freq`, unity above.
    pub fn lowshelf(rate: f32, freq: f32, q: f32, db: f32) -> Biquad {
        let (c, a) = Biquad::parts(rate, freq, q);
        let g = 10f32.powf(db / 40.0);
        let s = 2.0 * g.sqrt() * a;
        Biquad::new(
            [
                g * ((g + 1.0) - (g - 1.0) * c + s),
                2.0 * g * ((g - 1.0) - (g + 1.0) * c),
                g * ((g + 1.0) - (g - 1.0) * c - s),
            ],
            [
                (g + 1.0) + (g - 1.0) * c + s,
                -2.0 * ((g - 1.0) + (g + 1.0) * c),
                (g + 1.0) + (g - 1.0) * c - s,
            ],
        )
    }

    /// `db` of gain above `freq`, unity below.
    pub fn highshelf(rate: f32, freq: f32, q: f32, db: f32) -> Biquad {
        let (c, a) = Biquad::parts(rate, freq, q);
        let g = 10f32.powf(db / 40.0);
        let s = 2.0 * g.sqrt() * a;
        Biquad::new(
            [
                g * ((g + 1.0) + (g - 1.0) * c + s),
                -2.0 * g * ((g - 1.0) + (g + 1.0) * c),
                g * ((g + 1.0) + (g - 1.0) * c - s),
            ],
            [
                (g + 1.0) - (g - 1.0) * c + s,
                2.0 * ((g - 1.0) - (g + 1.0) * c),
                (g + 1.0) - (g - 1.0) * c - s,
            ],
        )
    }

    /// Takes another filter's response but keeps this one's state, for sweeps.
    pub fn retune(&mut self, to: Biquad) {
        *self = Biquad {
            z1: self.z1,
            z2: self.z2,
            ..to
        };
    }

    /// The filter's gain at `freq` Hz (its magnitude response), computed,
    /// not measured.
    pub fn gain_at(&self, rate: f32, freq: f32) -> f32 {
        let w = f64::from(TAU * freq / rate);
        let (c1, s1, c2, s2) = (w.cos(), -w.sin(), (2.0 * w).cos(), -(2.0 * w).sin());
        let num = (
            self.b0 + self.b1 * c1 + self.b2 * c2,
            self.b1 * s1 + self.b2 * s2,
        );
        let den = (
            1.0 + self.a1 * c1 + self.a2 * c2,
            self.a1 * s1 + self.a2 * s2,
        );
        ((num.0 * num.0 + num.1 * num.1) / (den.0 * den.0 + den.1 * den.1)).sqrt() as f32
    }

    pub fn run(&mut self, x: f32) -> f32 {
        let x = f64::from(x);
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y as f32
    }
}

/// A one-pole low-pass (6 dB per octave) and the high-pass it leaves.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnePole {
    a: f32,
    y: f32,
}

impl OnePole {
    pub fn new(rate: f32, freq: f32) -> OnePole {
        OnePole {
            a: 1.0 - (-TAU * freq / rate).exp(),
            y: 0.0,
        }
    }

    /// Moves the corner, keeping the state (no click).
    pub fn retune(&mut self, rate: f32, freq: f32) {
        self.a = OnePole::new(rate, freq).a;
    }

    pub fn lp(&mut self, x: f32) -> f32 {
        self.y += self.a * (x - self.y);
        self.y
    }

    pub fn hp(&mut self, x: f32) -> f32 {
        x - self.lp(x)
    }
}

/// Every output of a state-variable filter for one input sample.
#[derive(Clone, Copy, Debug, Default)]
pub struct SvfOut {
    pub low: f32,
    pub band: f32,
    pub high: f32,
    pub notch: f32,
    /// Low minus high: a resonant peak at the cutoff.
    pub peak: f32,
    pub all: f32,
}

/// A state-variable filter (Simper's trapezoidal form): stable and in tune
/// up to near Nyquist, and its cutoff and resonance can change every sample
/// without clicks. One run gives every mode at once.
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    ic1: f32,
    ic2: f32,
}

impl Svf {
    pub fn new(rate: f32, freq: f32, q: f32) -> Svf {
        let mut f = Svf::default();
        f.set(rate, freq, q);
        f
    }

    /// Moves the cutoff and resonance, keeping the state.
    pub fn set(&mut self, rate: f32, freq: f32, q: f32) {
        let g = (PI * freq.max(1.0).min(rate * 0.49) / rate).tan();
        self.k = 1.0 / q.max(0.05);
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    /// Sets the cutoff and resonance and runs one sample: for a cutoff
    /// that moves every sample.
    pub fn tick(&mut self, rate: f32, freq: f32, q: f32, x: f32) -> SvfOut {
        self.set(rate, freq, q);
        self.run(x)
    }

    pub fn run(&mut self, x: f32) -> SvfOut {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        let (low, band) = (v2, v1);
        let high = x - self.k * band - low;
        SvfOut {
            low,
            band,
            high,
            notch: low + high,
            peak: low - high,
            all: low + high - self.k * band,
        }
    }
}
