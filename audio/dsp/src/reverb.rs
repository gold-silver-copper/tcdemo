//! A feedback-delay-network reverb.

use crate::filter::OnePole;

/// The rate the delay lengths below are given at; other rates scale them.
const BASE: f32 = 44_100.0;

/// A power-of-two ring the reverb reads at fractional, moving delays.
#[derive(Clone)]
struct Ring {
    buf: Vec<f32>,
    mask: usize,
    at: usize,
}

impl Ring {
    fn new(len: usize) -> Ring {
        let n = (len + 4).next_power_of_two();
        Ring {
            buf: vec![0.0; n],
            mask: n - 1,
            at: 0,
        }
    }

    fn push(&mut self, x: f32) {
        self.at = (self.at + 1) & self.mask;
        if let Some(slot) = self.buf.get_mut(self.at) {
            *slot = x;
        }
    }

    /// The sample pushed `ago` pushes back (0 is the latest).
    fn back(&self, ago: usize) -> f32 {
        self.buf
            .get(self.at.wrapping_sub(ago) & self.mask)
            .copied()
            .unwrap_or(0.0)
    }

    /// `ago` samples back, linearly interpolated.
    fn tap(&self, ago: f32) -> f32 {
        let whole = ago as usize;
        let frac = ago - whole as f32;
        let (a, b) = (self.back(whole), self.back(whole + 1));
        a + (b - a) * frac
    }
}

/// A Schroeder allpass: smears a click into a burst without colouring it.
#[derive(Clone)]
struct Diffuser {
    ring: Ring,
    len: usize,
}

impl Diffuser {
    const GAIN: f32 = 0.62;

    fn run(&mut self, x: f32) -> f32 {
        let held = self.ring.back(self.len - 1);
        let w = x + Self::GAIN * held;
        self.ring.push(if w.abs() < 1e-18 { 0.0 } else { w });
        held - Self::GAIN * w
    }
}

/// How many delay lines the tail recirculates through.
const LINES: usize = 16;
/// The tail's delay lines in samples at size 1 (23 to 66 ms, primes, so
/// their echoes never line up), and the input diffusers'.
const LENGTHS: [f32; LINES] = [
    1009.0, 1087.0, 1163.0, 1249.0, 1361.0, 1439.0, 1549.0, 1663.0, 1783.0, 1913.0, 2053.0, 2203.0,
    2371.0, 2539.0, 2729.0, 2927.0,
];
const DIFFUSERS: [f32; 4] = [151.0, 211.0, 307.0, 419.0];
/// How far each line's length wanders (samples at size 1) and how fast (Hz):
/// slow enough to stay in tune, enough to smear the modes so nothing rings.
const WANDER: f32 = 12.0;
const RATES: [f32; LINES] = [
    0.37, 0.45, 0.51, 0.59, 0.64, 0.73, 0.79, 0.86, 0.95, 1.01, 1.09, 1.14, 1.23, 1.28, 1.37, 1.43,
];
/// The wander moves every this many samples (by under a twentieth of a
/// sample, so the steps are inaudible).
const STEP: u32 = 16;
/// `feedback` is how much of the tail is left after this long.
const PASS: f32 = 0.044;

/// A feedback delay network: the input is smeared by four allpasses, then
/// recirculates through sixteen slowly wandering delay lines mixed into each
/// other every pass (a Hadamard matrix, which loses nothing), so the echoes
/// multiply into a dense tail with no metallic ring.
///
/// `feedback` is how much of the tail survives every 44 ms (0.86 is about two
/// seconds to fall 60 dB); `damp` 0..1 is how much faster the highs die.
#[derive(Clone)]
pub struct Reverb {
    rate: f32,
    /// The tail hears little below about 200 Hz, so it never muddies the lows.
    floor: OnePole,
    low_cut: f32,
    diffusers: [Diffuser; 4],
    lines: [Line16; LINES],
    wander: f32,
    /// Samples run, to move the wander every `STEP`.
    tick: u32,
    /// Samples the whole network has been silent; past `settle` it is
    /// emptied and stops moving, so a reverb fed nothing is a new one.
    idle: u32,
    settle: u32,
    /// The `feedback` and `damp` the lines' losses were worked out for.
    tuned: (f32, f32),
    pub feedback: f32,
    pub damp: f32,
}

/// One of the tail's lines: its ring, length, wander and loss.
#[derive(Clone)]
struct Line16 {
    ring: Ring,
    len: f32,
    /// Where it is read now: its length plus the wander.
    delay: f32,
    phase: f32,
    rate: f32,
    /// One-pole damping: state and coefficient; then the loop gain.
    store: f32,
    low: f32,
    gain: f32,
}

/// Where line `k`'s wander starts: spread by the golden ratio, so no two
/// lines move together.
fn start(k: usize) -> f32 {
    ((k + 1) as f32 * 0.618_034).fract()
}

impl Reverb {
    /// A room of the default size at `rate` Hz.
    pub fn new(rate: f32) -> Reverb {
        Reverb::sized(rate, 1.0)
    }

    /// A reverb whose delays are `size` (0.1..2) times the default's:
    /// smaller is a smaller room, with denser early echoes.
    pub fn sized(rate: f32, size: f32) -> Reverb {
        // The lengths are samples at 44.1 kHz: the same room at any rate.
        let size = size.clamp(0.1, 2.0) * (rate / BASE);
        let ring =
            |n: f32| Ring::new((n * size) as usize + (WANDER * size.max(1.0)).ceil() as usize + 2);
        let settle = (LENGTHS.iter().chain(&DIFFUSERS).sum::<f32>() * size) as u32 + 64;
        Reverb {
            rate,
            floor: OnePole::new(rate, 200.0),
            low_cut: 200.0,
            diffusers: DIFFUSERS.map(|n| Diffuser {
                ring: ring(n),
                len: ((n * size) as usize).max(2),
            }),
            lines: std::array::from_fn(|k| Line16 {
                ring: ring(LENGTHS.get(k).copied().unwrap_or(1000.0)),
                len: LENGTHS.get(k).copied().unwrap_or(1000.0) * size,
                delay: LENGTHS.get(k).copied().unwrap_or(1000.0) * size,
                phase: start(k),
                rate: RATES.get(k).copied().unwrap_or(0.5) * STEP as f32 / rate,
                store: 0.0,
                low: 0.0,
                gain: 0.0,
            }),
            wander: WANDER * size,
            tick: 0,
            idle: settle,
            settle,
            tuned: (f32::NAN, f32::NAN),
            feedback: 0.8,
            damp: 0.3,
        }
    }

    /// Sets `feedback` for a tail that falls 60 dB in `seconds`.
    pub fn decay(&mut self, seconds: f32) {
        self.feedback = 10f32.powf(-3.0 * PASS / seconds.max(0.01));
    }

    /// Works out each line's loss from `feedback` and `damp`, so every line
    /// loses the same per second whatever its length.
    fn tune(&mut self) {
        let feedback = self.feedback.clamp(0.0, 0.999);
        let damp = self.damp.clamp(0.0, 0.99);
        // The one-pole's loss at the top of the band, per pass.
        let top = (1.0 - damp) / (1.0 + damp);
        for line in &mut self.lines {
            let passes = line.len / (PASS * self.rate);
            line.gain = feedback.powf(passes);
            let q = top.powf(passes);
            line.low = (1.0 - q) / (1.0 + q);
        }
        self.tuned = (self.feedback, self.damp);
    }

    /// Empties every line: what was left was under -140 dB.
    fn rest(&mut self) {
        for line in &mut self.lines {
            line.ring.buf.fill(0.0);
            line.store = 0.0;
        }
        for d in &mut self.diffusers {
            d.ring.buf.fill(0.0);
        }
        self.floor = OnePole::new(self.rate, self.low_cut);
    }

    /// Where the tail starts hearing the input (200 Hz by default, so it
    /// never muddies the lows; lower for a fuller hall).
    pub fn set_low_cut(&mut self, freq: f32) {
        self.low_cut = freq.max(1.0);
        self.floor.retune(self.rate, self.low_cut);
    }

    /// Moves the wander on one sample. It keeps time by the samples asked
    /// for, never by the sound, so two reverbs asked for the same samples
    /// wander alike whatever each was fed: stems add up to the mix.
    fn clock(&mut self) {
        if self.tick.is_multiple_of(STEP) {
            for line in &mut self.lines {
                line.phase += line.rate;
                line.phase -= line.phase.floor();
                // A parabola close to a sine: smooth, and nearly free.
                let t = 2.0 * line.phase - 1.0;
                line.delay = line.len + self.wander * 4.0 * t * (1.0 - t.abs());
            }
        }
        self.tick = self.tick.wrapping_add(1);
    }

    /// A sample with nothing in and nothing out, for a caller that skips the
    /// reverb while it rests: the wander stays in time with one that ran.
    pub fn idle(&mut self) {
        self.clock();
    }

    pub fn run(&mut self, x: f32) -> (f32, f32) {
        self.clock();
        if x == 0.0 && self.idle >= self.settle {
            return (0.0, 0.0);
        }
        if x.abs() >= 1e-7 {
            self.idle = 0;
        }
        if self.tuned != (self.feedback, self.damp) {
            self.tune();
        }
        let mut input = self.floor.hp(x) * 0.09;
        for d in &mut self.diffusers {
            input = d.run(input);
        }
        if self.tick.is_multiple_of(STEP) {
            // Under -140 dB everywhere for longer than a pass through the
            // network: what is left is nothing.
            let silent = x.abs() < 1e-7 && self.lines.iter().all(|l| l.store.abs() < 1e-7);
            let was = self.idle;
            self.idle = if silent { was.saturating_add(STEP) } else { 0 };
            if was < self.settle && self.idle >= self.settle {
                self.rest();
                return (0.0, 0.0);
            }
        }
        let mut y = [0.0f32; LINES];
        for (out, line) in y.iter_mut().zip(&mut self.lines) {
            let tapped = line.ring.tap(line.delay);
            line.store = tapped + (line.store - tapped) * line.low;
            *out = line.store * line.gain;
        }
        // The fast Hadamard transform, scaled below to lose nothing.
        let mut h = 1;
        while h < LINES {
            for pair in y.chunks_exact_mut(2 * h) {
                let (a, b) = pair.split_at_mut(h);
                for (p, q) in a.iter_mut().zip(b) {
                    (*p, *q) = (*p + *q, *p - *q);
                }
            }
            h *= 2;
        }
        // Two other rows of the same transform are the outputs: orthogonal
        // mixes of every line, so the sides are unrelated and each is dense.
        let l = y.get(LINES / 2).copied().unwrap_or(0.0);
        let r = y.get(1).copied().unwrap_or(0.0);
        let scale = (LINES as f32).sqrt().recip();
        for (line, m) in self.lines.iter_mut().zip(y) {
            line.ring.push(m * scale + input);
        }
        (l, r)
    }
}
