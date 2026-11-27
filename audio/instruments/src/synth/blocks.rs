//! The one building block audio/dsp doesn't have yet: a plucked string
//! with a buzzing bridge (a sitar's or tanpura's jawari) that can glide.

use dsp::OnePole;

/// Seconds of decay to -60 dB as a per-sample pole radius.
pub fn t60_radius(t60: f32, sr: f32) -> f32 {
    if t60 <= 0.0 {
        0.0
    } else {
        (-6.907_755 / (t60 * sr)).exp()
    }
}

/// The longest string: 30 Hz at 48 kHz.
pub const STRING_MAX: usize = 1600;

/// A plucked string (Karplus-Strong waveguide) with a fractional delay so
/// it stays in tune and can glide, a loop lowpass for brightness, and a
/// bridge buzz: the string grazing a curved bridge folds the top of its
/// wave back on itself, adding the bright, buzzing partials of jawari.
#[derive(Clone, Debug)]
pub struct Pluck {
    line: Box<[f32; STRING_MAX]>,
    at: usize,
    delay: f32,
    feedback: f32,
    damp: OnePole,
    buzz: f32,
    sr: f32,
}

impl Pluck {
    pub fn new(sr: f32) -> Pluck {
        Pluck {
            line: Box::new([0.0; STRING_MAX]),
            at: 0,
            delay: 100.0,
            feedback: 0.99,
            damp: OnePole::new(sr, 8000.0),
            buzz: 0.0,
            sr,
        }
    }

    /// Plucks at `freq`: fills one period with `shape(i, len)`. `bright`
    /// 0..1 opens the loop filter; `buzz` 0..1 is the bridge.
    pub fn pluck(
        &mut self,
        freq: f32,
        t60: f32,
        bright: f32,
        buzz: f32,
        mut shape: impl FnMut(usize, usize) -> f32,
    ) {
        self.tune(freq, t60);
        self.damp = OnePole::new(self.sr, self.sr * (0.05 + 0.4 * bright.clamp(0.0, 1.0)));
        self.buzz = buzz.clamp(0.0, 1.0);
        let len = (self.delay as usize).clamp(2, STRING_MAX - 1);
        for (i, s) in self.line.iter_mut().enumerate() {
            *s = if i < len { shape(i, len) } else { 0.0 };
        }
        // Write after the period: the reads, one period behind, take the
        // pluck before the loop writes over it.
        self.at = len;
    }

    /// Changes pitch while ringing (meend).
    pub fn tune(&mut self, freq: f32, t60: f32) {
        let lowest = self.sr / (STRING_MAX as f32 - 2.0);
        self.delay = (self.sr / freq.max(lowest)).clamp(2.0, STRING_MAX as f32 - 2.0);
        self.feedback = t60_radius(t60, self.sr).powf(self.delay).min(0.9995);
    }

    pub fn run(&mut self) -> f32 {
        let n = STRING_MAX;
        let read = self.at as f32 + n as f32 - self.delay;
        let i = read.floor();
        let frac = read - i;
        let i = i as usize;
        let a = self.line.get(i % n).copied().unwrap_or(0.0);
        let b = self.line.get((i + 1) % n).copied().unwrap_or(0.0);
        let mut y = self.damp.lp(a + (b - a) * frac) * self.feedback;
        if self.buzz > 0.0 {
            let th = 0.2;
            let over = y.abs() - th;
            if over > 0.0 {
                // Past the bridge the wave is pushed back: a fold, not a clip,
                // so energy turns into upper partials instead of vanishing.
                y = y.signum() * (th + over * (1.0 - 1.6 * self.buzz)).max(-1.0);
            }
        }
        if let Some(s) = self.line.get_mut(self.at) {
            *s = y;
        }
        self.at = (self.at + 1) % n;
        y
    }
}
