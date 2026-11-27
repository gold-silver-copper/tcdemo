//! Two more rooms, without convolution: Dattorro's plate and a spring tank.

use crate::delay::{Allpass, Line};
use crate::filter::{Biquad, OnePole};
use crate::osc::sin_turns;

/// The rate Dattorro's delay lengths are given at.
const DATTORRO: f32 = 29_761.0;

/// A plate reverb (Dattorro's 1997 figure-of-eight tank): the input is
/// band-limited and smeared by four allpasses, then circulates through two
/// cross-coupled halves, each a modulated allpass, a delay, damping, an
/// allpass and a delay; the outputs are tapped from all over the tank, so
/// the sides are unrelated. Bright, dense and immediate, like a plate.
///
/// `decay` 0..0.99 is the loop gain (0.5 short, 0.85 long); `damp` 0..1
/// how much faster the highs die; `predelay` is in samples.
#[derive(Clone)]
pub struct Plate {
    scale: f32,
    pre: Line,
    band: f32,
    diffusers: [Allpass; 4],
    /// Left then right half: modulated allpass, delay, damping state,
    /// allpass, delay.
    ap1: [Allpass; 2],
    d1: [Line; 2],
    lp: [f32; 2],
    ap2: [Allpass; 2],
    d2: [Line; 2],
    lfo: f32,
    lfo_step: f32,
    pub decay: f32,
    pub damp: f32,
    pub predelay: f32,
}

impl Plate {
    pub fn new(rate: f32) -> Plate {
        let k = rate / DATTORRO;
        let ap = |len: f32, g: f32| {
            Allpass::new((len * k) as usize + (16.0 * k) as usize + 8, len * k, g)
        };
        let line = |len: f32| Line::new((len * k) as usize + 8);
        Plate {
            scale: k,
            pre: Line::new((rate * 0.2) as usize),
            band: 0.0,
            diffusers: [
                ap(142.0, 0.75),
                ap(107.0, 0.75),
                ap(379.0, 0.625),
                ap(277.0, 0.625),
            ],
            ap1: [ap(672.0, -0.7), ap(908.0, -0.7)],
            d1: [line(4453.0), line(4217.0)],
            lp: [0.0; 2],
            ap2: [ap(1800.0, 0.5), ap(2656.0, 0.5)],
            d2: [line(3720.0), line(3163.0)],
            lfo: 0.0,
            lfo_step: 1.0 / rate,
            decay: 0.7,
            damp: 0.3,
            predelay: 0.0,
        }
    }

    pub fn run(&mut self, x: f32) -> (f32, f32) {
        let k = self.scale;
        self.pre.push(x);
        // The sample just pushed is one back: no predelay reads it.
        let x = self.pre.tap(1.0 + self.predelay.max(0.0));
        self.band += 0.9995 * (x - self.band);
        let mut d = self.band * 0.5;
        for ap in &mut self.diffusers {
            d = ap.run(d);
        }
        let decay = self.decay.clamp(0.0, 0.99);
        let damp = self.damp.clamp(0.0, 0.99);
        // Each half is fed by the other's last output.
        let fed = [
            d + decay * self.d2[1].tap(3163.0 * k),
            d + decay * self.d2[0].tap(3720.0 * k),
        ];
        self.lfo = (self.lfo + self.lfo_step).fract();
        let wobble = [sin_turns(self.lfo), sin_turns(self.lfo + 0.25)];
        let base = [672.0 * k, 908.0 * k];
        for side in 0..2 {
            let (Some(ap1), Some(d1), Some(lp), Some(ap2), Some(d2)) = (
                self.ap1.get_mut(side),
                self.d1.get_mut(side),
                self.lp.get_mut(side),
                self.ap2.get_mut(side),
                self.d2.get_mut(side),
            ) else {
                continue;
            };
            ap1.delay = base.get(side).copied().unwrap_or(672.0)
                + 16.0 * k * wobble.get(side).copied().unwrap_or(0.0);
            d1.push(ap1.run(fed.get(side).copied().unwrap_or(0.0)));
            let len = if side == 0 { 4453.0 } else { 4217.0 };
            let held = d1.tap(len * k);
            *lp = held + (*lp - held) * damp;
            d2.push(ap2.run(*lp * decay));
        }
        let [d1l, d1r] = &self.d1;
        let [ap2l, ap2r] = &self.ap2;
        let [d2l, d2r] = &self.d2;
        let t = |line: &Line, n: f32| line.tap(n * k);
        let a = |ap: &Allpass, n: f32| ap.tap(n * k);
        let l = t(d1r, 266.0) + t(d1r, 2974.0) - a(ap2r, 1913.0) + t(d2r, 1996.0)
            - t(d1l, 1990.0)
            - a(ap2l, 187.0)
            - t(d2l, 1066.0);
        let r = t(d1l, 353.0) + t(d1l, 3627.0) - a(ap2l, 1228.0) + t(d2l, 2673.0)
            - t(d1r, 2111.0)
            - a(ap2r, 335.0)
            - t(d2r, 121.0);
        (0.6 * l, 0.6 * r)
    }
}

/// Dispersion: a chain of stretched allpasses `(a + z^-K) / (1 + a z^-K)`
/// (Välimäki, Parker and Abel's spring model). Each delays the top of each
/// 1/K-wide band more than its bottom; forty in a row smear an echo into a
/// chirp tens of milliseconds long. The loop's low-pass keeps only the
/// first band, the one a spring's chirp lives in.
#[derive(Clone)]
struct Disperse {
    a: f32,
    k: usize,
    stages: usize,
    /// Each stage's last K inputs and outputs.
    xs: Vec<f32>,
    ys: Vec<f32>,
    at: usize,
}

impl Disperse {
    fn new(stages: usize, k: usize, a: f32) -> Disperse {
        let k = k.max(1);
        Disperse {
            a,
            k,
            stages,
            xs: vec![0.0; stages * k],
            ys: vec![0.0; stages * k],
            at: 0,
        }
    }

    fn run(&mut self, x: f32) -> f32 {
        let mut v = x;
        for s in 0..self.stages {
            let i = s * self.k + self.at;
            let (Some(xo), Some(yo)) = (self.xs.get_mut(i), self.ys.get_mut(i)) else {
                continue;
            };
            let y = self.a * v + *xo - self.a * *yo;
            *xo = v;
            *yo = y;
            v = y;
        }
        self.at = (self.at + 1) % self.k;
        v
    }
}

/// One spring: a loop of delay (whose length wanders a little, as a real
/// spring's does), dispersion and loss.
#[derive(Clone)]
struct Coil {
    line: Line,
    len: f32,
    wander: f32,
    phase: f32,
    step: f32,
    disperse: Disperse,
    tone: Biquad,
}

impl Coil {
    fn run(&mut self, x: f32, feedback: f32) -> f32 {
        self.phase = (self.phase + self.step).fract();
        let y = self.tone.run(
            self.line
                .tap(self.len + self.wander * sin_turns(self.phase)),
        );
        self.line.push(self.disperse.run(x + feedback * y));
        y
    }
}

/// A spring reverb tank: two springs of different lengths (left and
/// right), each a delay loop with a long chain of dispersive allpasses, so
/// each echo returns as a chirp, the "boing" of a guitar amp's spring.
/// `feedback` 0..0.95 sets how long it rings.
#[derive(Clone)]
pub struct Spring {
    coils: [Coil; 2],
    low_cut: [OnePole; 2],
    pub feedback: f32,
}

impl Spring {
    pub fn new(rate: f32) -> Spring {
        // The stretch puts the first band's top near 4.4 kHz at any rate.
        let k = ((rate / 8820.0).round() as usize).max(1);
        let top = rate / (2.0 * k as f32) * 0.9;
        let coil = |seconds: f32, wobble: f32| Coil {
            line: Line::new((rate * (seconds + 0.001)) as usize + 8),
            len: rate * seconds,
            wander: rate * 0.0004,
            phase: 0.0,
            step: wobble / rate,
            disperse: Disperse::new(40, k, 0.6),
            tone: Biquad::lowpass(rate, top, 0.7),
        };
        Spring {
            coils: [coil(0.033, 0.41), coil(0.041, 0.53)],
            low_cut: [OnePole::new(rate, 120.0); 2],
            feedback: 0.75,
        }
    }

    pub fn run(&mut self, x: f32) -> (f32, f32) {
        let fb = self.feedback.clamp(0.0, 0.95);
        let [a, b] = &mut self.coils;
        let [la, lb] = &mut self.low_cut;
        (la.hp(a.run(x, fb)), lb.hp(b.run(x, fb)))
    }
}
