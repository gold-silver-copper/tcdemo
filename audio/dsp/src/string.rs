//! A plucked or driven string (Karplus-Strong waveguide).

use crate::noise::White;

/// A string: a delay loop one period long with a loss and a low-pass in it.
/// Pluck it (a seeded noise burst fills the loop) or drive it with a signal
/// (bowing, feedback, a resonator for any input). Tuned to a fraction of a
/// sample with an allpass, so high notes are in tune.
#[derive(Clone, Debug)]
pub struct KsString {
    rate: f32,
    buf: Vec<f32>,
    at: usize,
    /// Whole samples of loop delay, and the allpass that adds the fraction.
    whole: usize,
    ap: f32,
    ap_x: f32,
    ap_y: f32,
    /// The loop's two-tap low-pass weight on the previous sample (0..0.5):
    /// as asked by the brightness, and as used at this note.
    dark: f32,
    damp: f32,
    prev: f32,
    /// Gain per pass through the loop.
    loss: f32,
    follow: f32,
    follow_fall: f32,
    /// The note and ring time asked for.
    freq: f32,
    t60: f32,
    noise: White,
}

impl KsString {
    /// A string that can sound down to `lowest` Hz, set to `freq`, ringing
    /// for `t60` seconds (to -60 dB), `bright` 0 (dull) .. 1 (bright).
    pub fn new(rate: f32, lowest: f32, freq: f32, t60: f32, bright: f32, seed: u32) -> KsString {
        let len = ((rate / lowest.max(1.0)) as usize + 4).max(8);
        let mut s = KsString {
            rate,
            buf: vec![0.0; len],
            at: 0,
            whole: 2,
            ap: 0.0,
            ap_x: 0.0,
            ap_y: 0.0,
            dark: 0.0,
            damp: 0.0,
            prev: 0.0,
            loss: 1.0,
            follow: 0.0,
            follow_fall: (-1.0 / (0.05 * rate.max(1.0))).exp(),
            freq,
            t60,
            noise: White::new(seed),
        };
        s.set_bright(bright);
        s
    }

    /// Retunes (a slide or a new note) keeping what rings. The note rings
    /// for `t60` seconds at any pitch and brightness (a high, dark note is
    /// brightened as much as that needs).
    pub fn tune(&mut self, freq: f32, t60: f32) {
        self.freq = freq;
        self.t60 = t60;
        let freq = if freq.is_finite() { freq.max(1.0) } else { 1.0 };
        let period = self.rate / freq;
        // The loss per pass the ring time asks for. The loop's low-pass may
        // take no more than that at the note (the loss can't be above 1,
        // or the lows would grow without end), so on high notes a dark
        // string is made only as dark as its ring time allows.
        let want = 0.001f32.powf(1.0 / (t60.max(0.001) * freq));
        let w = std::f32::consts::TAU * freq / self.rate;
        let c = (1.0 - want * want) / (2.0 * (1.0 - w.cos())).max(1e-9);
        let most = if c >= 0.25 {
            0.5
        } else {
            0.5 * (1.0 - (1.0 - 4.0 * c).sqrt())
        };
        self.damp = self.dark.min(most);
        // The low-pass delays the loop by `damp` samples; the allpass makes
        // up 0.5..1.5 samples, where its delay is flattest.
        let max = self.buf.len().saturating_sub(2) as f32;
        let rest = (period - self.damp).min(max).max(2.5);
        let rest = if rest.is_finite() { rest } else { 2.5 };
        let whole = (rest - 0.5).floor();
        let frac = rest - whole;
        self.whole = whole as usize;
        self.ap = (1.0 - frac) / (1.0 + frac);
        self.loss = self.loss_for(want, w);
    }

    /// The loss per pass that, with the loop's low-pass, gives `want` at
    /// `w` rad/sample.
    fn loss_for(&self, want: f32, w: f32) -> f32 {
        let d = self.damp;
        let filter = ((1.0 - d) * (1.0 - d) + d * d + 2.0 * d * (1.0 - d) * w.cos()).sqrt();
        (want / filter.max(1e-3)).min(1.0)
    }

    /// A finger (or palm) on the string: it now rings for `t60` from where
    /// it is, with no retuning, so it can be called every sample. Lift the
    /// finger with [`KsString::tune`] or a new pluck's `tune`.
    pub fn damp(&mut self, t60: f32) {
        let freq = if self.freq.is_finite() {
            self.freq.max(1.0)
        } else {
            1.0
        };
        let want = 0.001f32.powf(1.0 / (t60.max(0.001) * freq));
        self.loss = self.loss_for(want, std::f32::consts::TAU * freq / self.rate);
    }

    /// How loud it rings now (a peak follower with a 50 ms fall), to know
    /// when a voice is free.
    pub fn level(&self) -> f32 {
        self.follow
    }

    /// Brightness 0 (dull, a palm mute or felt) .. 1 (bright, a pick or a
    /// quill); retunes so the pitch and ring time hold.
    pub fn set_bright(&mut self, bright: f32) {
        self.dark = 0.5 * (1.0 - bright.clamp(0.0, 1.0));
        self.tune(self.freq, self.t60);
    }

    /// Fills the loop with a noise burst of peak about `amp`, smoothed by
    /// the brightness: the pluck.
    pub fn pluck(&mut self, amp: f32) {
        self.pick(amp, 0.0, 1.0 - self.damp);
    }

    /// A pick or quill at `position` (0..0.5 of the string from the bridge;
    /// 0 for none) with `hardness` 0 (soft, round) .. 1 (hard, sharp). The
    /// position cuts the harmonics that have a node there, which is what
    /// makes a pick near the bridge twang and one at the middle hollow.
    /// The burst has no DC, so nothing after it is pushed off centre.
    pub fn pick(&mut self, amp: f32, position: f32, hardness: f32) {
        let n = self.buf.len();
        let len = self.whole;
        let at = |i: usize| (self.at + n - len + i) % n;
        let soft = 0.05 + 0.95 * hardness.clamp(0.0, 1.0);
        let mut lp = 0.0;
        for i in 0..len {
            lp += soft * (self.noise.sample() - lp);
            if let Some(slot) = self.buf.get_mut(at(i)) {
                *slot = lp;
            }
        }
        // The comb from the pick's place: subtract the burst `gap` later.
        let gap = (position.clamp(0.0, 0.5) * len as f32) as usize;
        if gap > 0 {
            for i in (gap..len).rev() {
                let earlier = self.buf.get(at(i - gap)).copied().unwrap_or(0.0);
                if let Some(slot) = self.buf.get_mut(at(i)) {
                    *slot -= earlier;
                }
            }
        }
        let mean = (0..len)
            .map(|i| self.buf.get(at(i)).copied().unwrap_or(0.0))
            .sum::<f32>()
            / len.max(1) as f32;
        let peak = (0..len)
            .map(|i| (self.buf.get(at(i)).copied().unwrap_or(0.0) - mean).abs())
            .fold(0.0f32, f32::max);
        let scale = if peak > 0.0 { amp / peak } else { 0.0 };
        for i in 0..len {
            if let Some(slot) = self.buf.get_mut(at(i)) {
                *slot = (*slot - mean) * scale;
            }
        }
        // Picked, it rings: its level reads the pick at once, not after
        // the burst comes round the loop.
        self.follow = self.follow.max(if peak > 0.0 { amp.abs() } else { 0.0 });
    }
    /// One sample: `input` is added into the loop.
    pub fn run(&mut self, input: f32) -> f32 {
        let n = self.buf.len();
        let out = self
            .buf
            .get((self.at + n - self.whole) % n)
            .copied()
            .unwrap_or(0.0);
        let lp = (1.0 - self.damp) * out + self.damp * self.prev;
        self.prev = out;
        let y = self.ap * lp + self.ap_x - self.ap * self.ap_y;
        self.ap_x = lp;
        self.ap_y = y;
        if let Some(slot) = self.buf.get_mut(self.at) {
            *slot = self.loss * y + input;
        }
        self.at = (self.at + 1) % n;
        self.follow = out.abs().max(self.follow * self.follow_fall);
        out
    }
}
