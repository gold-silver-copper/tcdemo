//! Dynamics: a compressor's gain computer.

use crate::smooth::coef;

/// A feed-forward compressor on a level you give it (peak, RMS, a sidechain:
/// the caller decides). Returns the gain to apply.
#[derive(Clone, Copy, Debug)]
pub struct Comp {
    env: f32,
    attack: f32,
    release: f32,
    threshold: f32,
    slope: f32,
}

impl Comp {
    /// `threshold` is a linear level, `ratio` n:1, `attack` and `release` in
    /// seconds.
    pub fn new(rate: f32, threshold: f32, ratio: f32, attack: f32, release: f32) -> Comp {
        Comp {
            env: 0.0,
            attack: coef(rate, attack),
            release: coef(rate, release),
            threshold,
            slope: 1.0 / ratio - 1.0,
        }
    }

    /// Takes another compressor's settings but keeps the level this one
    /// follows, so its gain doesn't jump.
    pub fn retune(&mut self, to: Comp) {
        *self = Comp {
            env: self.env,
            ..to
        };
    }

    pub fn gain(&mut self, level: f32) -> f32 {
        let c = if level > self.env {
            self.attack
        } else {
            self.release
        };
        self.env += c * (level - self.env);
        if self.env <= self.threshold {
            1.0
        } else {
            (self.env / self.threshold).powf(self.slope)
        }
    }
}

/// A look-ahead peak limiter for a master bus: no sample leaves louder
/// than `ceiling`, and the gain falls smoothly before a peak arrives (over
/// `lookahead` seconds, which is also the latency it adds) instead of
/// clipping it. The gain recovers over `release` seconds. Stereo: both
/// sides share one gain, so the image doesn't move.
#[derive(Clone, Debug)]
pub struct Limiter {
    /// The signal, delayed by the look-ahead.
    delay: Vec<(f32, f32)>,
    /// The running minimum of the gain recent samples need: a ring of
    /// (sample number, need) whose needs rise from front to back, so the
    /// front is the window's minimum (each sample enters and leaves once:
    /// flat cost whatever the look-ahead).
    queue: Vec<(u64, f32)>,
    front: usize,
    len: usize,
    count: u64,
    /// The running minimum's recent values, for the running average.
    held: Vec<f32>,
    sum: f64,
    /// Where the delay and the window are written next.
    at: usize,
    w: usize,
    gain: f32,
    release: f32,
    pub ceiling: f32,
}

impl Limiter {
    pub fn new(rate: f32, ceiling: f32, lookahead: f32, release: f32) -> Limiter {
        let n = ((lookahead * rate) as usize).max(1);
        Limiter {
            delay: vec![(0.0, 0.0); n],
            // One longer than the delay, so the window around a peak's
            // sample covers it on both sides.
            queue: vec![(0, 1.0); n + 1],
            front: 0,
            len: 0,
            count: 0,
            held: vec![1.0; n + 1],
            sum: (n + 1) as f64,
            at: 0,
            w: 0,
            gain: 1.0,
            release: coef(rate, release),
            ceiling,
        }
    }

    /// The samples of delay it adds.
    pub fn latency(&self) -> usize {
        self.delay.len()
    }

    pub fn run(&mut self, l: f32, r: f32) -> (f32, f32) {
        let n = self.delay.len();
        let m = self.held.len();
        // A negative or NaN ceiling is 0: silence, not a crash.
        let ceiling = self.ceiling.max(0.0);
        let peak = l.abs().max(r.abs());
        let need = if peak > ceiling { ceiling / peak } else { 1.0 };
        let need = if need.is_nan() { 0.0 } else { need };
        // The least gain any sample in the window needs, then averaged over
        // the window: every average that touches a peak's sample is at most
        // that peak's need, so the peak leaves at or under the ceiling.
        let cap = self.queue.len();
        // Drop what has left the window first, so the ring never overflows.
        while self.len > 0
            && self
                .queue
                .get(self.front)
                .is_some_and(|(t, _)| t + (m as u64) <= self.count)
        {
            self.front = (self.front + 1) % cap;
            self.len -= 1;
        }
        while self.len > 0 {
            let back = (self.front + self.len - 1) % cap;
            if self.queue.get(back).is_some_and(|(_, g)| *g >= need) {
                self.len -= 1;
            } else {
                break;
            }
        }
        if let Some(slot) = self.queue.get_mut((self.front + self.len) % cap) {
            *slot = (self.count, need);
            self.len += 1;
        }
        self.count += 1;
        let min = self.queue.get(self.front).map_or(1.0, |(_, g)| *g);
        let old = self.held.get(self.w).copied().unwrap_or(1.0);
        if let Some(slot) = self.held.get_mut(self.w) {
            *slot = min;
        }
        self.sum += f64::from(min) - f64::from(old);
        let smooth = (self.sum / m as f64) as f32;
        // Falls at once (the average already ramps), rises at the release.
        self.gain = if smooth < self.gain {
            smooth
        } else {
            self.gain + self.release * (smooth - self.gain)
        };
        let out = self.delay.get(self.at).copied().unwrap_or((0.0, 0.0));
        if let Some(slot) = self.delay.get_mut(self.at) {
            *slot = (l, r);
        }
        self.at = (self.at + 1) % n;
        self.w = (self.w + 1) % m;
        let g = self.gain;
        // Rounding in the running sum must never let a peak through.
        let c = ceiling;
        let clamp = |x: f32| (x * g).max(-c).min(c);
        (clamp(out.0), clamp(out.1))
    }
}

/// A slow loudness leveller for a master bus: follows the RMS level over
/// `window` seconds and glides the gain toward `target` RMS over as long,
/// never by more than `range` times either way. While the input is below
/// `target / 100` right now (a rest, a pause, a quiet intro: a 50 ms
/// follower decides) it holds both its loudness reading and its gain, so a
/// silence doesn't wind it up for the next loud bar. Put it before a
/// [`Limiter`]. For the first second of sound it reads and rides over
/// 0.3 s instead, so a song starts at its level rather than swelling in.
#[derive(Clone, Copy, Debug)]
pub struct Leveler {
    power: f32,
    /// Samples of sound heard so far, up to `prime`, and the quick
    /// coefficient used until then.
    heard: u32,
    prime: u32,
    quick: f32,
    /// The input's power over the last 50 ms: is anything playing now?
    now: f32,
    now_c: f32,
    gain: f32,
    c: f32,
    pub target: f32,
    pub range: f32,
}

impl Leveler {
    pub fn new(rate: f32, window: f32, target: f32, range: f32) -> Leveler {
        Leveler {
            power: target * target,
            heard: 0,
            prime: rate.max(1.0) as u32,
            quick: coef(rate, 0.3),
            now: 0.0,
            now_c: coef(rate, 0.05),
            gain: 1.0,
            c: coef(rate, window),
            target,
            range,
        }
    }

    /// The gain to apply now for a stereo sample.
    pub fn gain(&mut self, l: f32, r: f32) -> f32 {
        let p = 0.5 * (l * l + r * r);
        if !p.is_finite() {
            return self.gain;
        }
        self.now += self.now_c * (p - self.now);
        let floor = 0.01 * self.target;
        if self.now > floor * floor {
            let c = if self.heard < self.prime {
                self.heard += 1;
                self.quick
            } else {
                self.c
            };
            self.power += c * (p - self.power);
            let rms = self.power.max(0.0).sqrt().max(floor);
            let range = self.range.max(1.0);
            let want = (self.target / rms).max(1.0 / range).min(range);
            self.gain += c * (want - self.gain);
        }
        self.gain
    }
}
