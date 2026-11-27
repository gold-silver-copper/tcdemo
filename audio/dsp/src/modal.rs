//! A modal resonator bank: bells, bars, plates, bodies.

use std::f64::consts::TAU;

/// One mode: a decaying sine, kept as a phasor that turns and shrinks a
/// little every sample. In double precision, so a low mode is in tune
/// (a single-precision two-pole filter detunes modes far below the rate).
#[derive(Clone, Copy, Debug, Default)]
struct Mode {
    freq: f32,
    t60: f32,
    amp: f64,
    /// The per-sample turn and shrink: r·cos w and r·sin w.
    c: f64,
    s: f64,
    re: f64,
    im: f64,
}

/// `N` resonant modes rung by an input: an impulse strikes them, noise
/// bows or scrapes them, any sound is coloured by them. Strike it, damp
/// it, bend its pitch while it rings, and read how loud it still is (to
/// retire or steal a voice).
#[derive(Clone, Copy, Debug)]
pub struct Modal<const N: usize> {
    rate: f32,
    modes: [Mode; N],
    bend: f32,
}

impl<const N: usize> Modal<N> {
    /// Each mode is `(freq Hz, t60 seconds, amp)`: an impulse of 1 rings it
    /// at about `amp` peak, falling 60 dB in `t60`. Modes at or above
    /// Nyquist are silent.
    pub fn new(rate: f32, modes: [(f32, f32, f32); N]) -> Modal<N> {
        let mut bank = Modal {
            rate,
            modes: [Mode::default(); N],
            bend: 1.0,
        };
        for (i, (f, t60, amp)) in modes.into_iter().enumerate() {
            bank.set(i, f, t60, amp);
        }
        bank
    }

    /// Modes from a partial table (see [`crate::partials`]): each
    /// `(ratio, amp, t60)` is a mode at `freq × ratio`; modes past the
    /// table's end or `N` are silent or ignored.
    pub fn tuned(rate: f32, freq: f32, table: &[(f32, f32, f32)]) -> Modal<N> {
        let mut bank = Modal::new(rate, [(0.0, 1.0, 0.0); N]);
        for (i, (ratio, amp, t60)) in table.iter().enumerate().take(N) {
            bank.set(i, freq * ratio, *t60, *amp);
        }
        bank
    }

    fn coefs(&self, m: &mut Mode, t60: f32) {
        let rate = f64::from(self.rate);
        let w = TAU * f64::from(m.freq * self.bend) / rate;
        if !(w > 0.0 && w < std::f64::consts::PI * 0.98) {
            (m.c, m.s) = (0.0, 0.0);
            return;
        }
        let r = 0.001f64.powf(1.0 / (f64::from(t60.max(1e-4)) * rate));
        (m.c, m.s) = (r * w.cos(), r * w.sin());
    }

    /// Changes mode `i`, keeping what it rings with.
    pub fn set(&mut self, i: usize, freq: f32, t60: f32, amp: f32) {
        let mut m = self.modes.get(i).copied().unwrap_or_default();
        (m.freq, m.t60, m.amp) = (freq, t60, f64::from(amp));
        self.coefs(&mut m, t60);
        if let Some(slot) = self.modes.get_mut(i) {
            *slot = m;
        }
    }

    /// Bends every mode's pitch by `ratio` while it rings (a struck drum's
    /// pitch falling, a slide), keeping the ring times.
    pub fn bend(&mut self, ratio: f32) {
        self.bend = ratio;
        for i in 0..N {
            if let Some(mut m) = self.modes.get(i).copied() {
                let t60 = m.t60;
                self.coefs(&mut m, t60);
                if let Some(slot) = self.modes.get_mut(i) {
                    *slot = m;
                }
            }
        }
    }

    /// Shortens every mode's ring to at most `t60` from now (a damper, a
    /// hand on the bar), keeping its pitch. [`Modal::set`] or a new strike
    /// with fresh modes undoes it.
    pub fn damp(&mut self, t60: f32) {
        for i in 0..N {
            if let Some(mut m) = self.modes.get(i).copied() {
                let t = m.t60.min(t60);
                self.coefs(&mut m, t);
                if let Some(slot) = self.modes.get_mut(i) {
                    *slot = m;
                }
            }
        }
    }

    /// Strikes every mode at once with an impulse of `force`.
    pub fn strike(&mut self, force: f32) {
        for m in &mut self.modes {
            m.re += m.amp * f64::from(force);
        }
    }

    /// Stops everything at once.
    pub fn silence(&mut self) {
        for m in &mut self.modes {
            (m.re, m.im) = (0.0, 0.0);
        }
    }

    /// How loud it still rings: the sum of every mode's amplitude.
    pub fn level(&self) -> f32 {
        self.modes
            .iter()
            .map(|m| (m.re * m.re + m.im * m.im).sqrt())
            .sum::<f64>() as f32
    }

    pub fn run(&mut self, x: f32) -> f32 {
        let x = f64::from(x);
        let mut out = 0.0;
        for m in &mut self.modes {
            let re = m.c * m.re - m.s * m.im + m.amp * x;
            let im = m.s * m.re + m.c * m.im;
            (m.re, m.im) = (re, im);
            out += im;
        }
        out as f32
    }
}
