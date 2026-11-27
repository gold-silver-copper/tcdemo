//! Delay lines and what is built from them: feedback combs, Schroeder
//! allpasses and a ping-pong echo. Lines allocate when built, never after.

use crate::filter::OnePole;

/// A circular delay line read at fractional delays.
#[derive(Clone, Debug)]
pub struct Line {
    buf: Vec<f32>,
    at: usize,
}

impl Line {
    /// Holds `len` samples (at least 6, what the cubic tap needs).
    pub fn new(len: usize) -> Line {
        Line {
            buf: vec![0.0; len.max(6)],
            at: 0,
        }
    }

    pub fn push(&mut self, x: f32) {
        if let Some(slot) = self.buf.get_mut(self.at) {
            *slot = x;
        }
        self.at = (self.at + 1) % self.buf.len();
    }

    fn back(&self, ago: usize) -> f32 {
        let n = self.buf.len();
        self.buf
            .get((self.at + n - ago % n) % n)
            .copied()
            .unwrap_or(0.0)
    }

    /// The sample pushed `ago` pushes back (1 is the latest), linearly
    /// interpolated; clamped to what the line holds.
    pub fn tap(&self, ago: f32) -> f32 {
        let ago = if ago.is_nan() { 1.0 } else { ago };
        let ago = ago.clamp(1.0, (self.buf.len() - 2) as f32);
        let whole = ago as usize;
        let frac = ago - whole as f32;
        let (a, b) = (self.back(whole), self.back(whole + 1));
        a + (b - a) * frac
    }

    /// Like [`Line::tap`] with cubic (Hermite) interpolation: smoother for
    /// a delay that moves (chorus, vibrato, pitch shift).
    pub fn tap_cubic(&self, ago: f32) -> f32 {
        let ago = if ago.is_nan() { 2.0 } else { ago };
        let ago = ago.clamp(2.0, (self.buf.len() - 3) as f32);
        let whole = ago as usize;
        let t = ago - whole as f32;
        let (y0, y1, y2, y3) = (
            self.back(whole - 1),
            self.back(whole),
            self.back(whole + 1),
            self.back(whole + 2),
        );
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        ((c3 * t + c2) * t + c1) * t + y1
    }

    /// Silences the line.
    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}

/// A feedback comb: echoes every `delay` samples, each `feedback` times the
/// last, with a one-pole low-pass in the loop (`damp` 0..1) so highs die
/// first. The building block of Schroeder and Freeverb reverbs, and a
/// pitched resonator at `rate / delay` Hz.
#[derive(Clone, Debug)]
pub struct Comb {
    line: Line,
    store: f32,
    pub delay: f32,
    pub feedback: f32,
    pub damp: f32,
}

impl Comb {
    /// `max` is the longest delay in samples it will be asked for.
    pub fn new(max: usize, delay: f32, feedback: f32, damp: f32) -> Comb {
        Comb {
            line: Line::new(max + 4),
            store: 0.0,
            delay,
            feedback,
            damp,
        }
    }

    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.line.tap(self.delay);
        self.store = y + (self.store - y) * self.damp.clamp(0.0, 0.999);
        self.line.push(x + self.store * self.feedback);
        y
    }
}

/// A Schroeder allpass: smears a click into a burst without colouring its
/// spectrum.
#[derive(Clone, Debug)]
pub struct Allpass {
    line: Line,
    pub delay: f32,
    pub gain: f32,
}

impl Allpass {
    pub fn new(max: usize, delay: f32, gain: f32) -> Allpass {
        Allpass {
            line: Line::new(max + 4),
            delay,
            gain,
        }
    }

    /// What its line held `ago` samples back (for multi-tap outputs).
    pub fn tap(&self, ago: f32) -> f32 {
        self.line.tap(ago)
    }

    pub fn run(&mut self, x: f32) -> f32 {
        let held = self.line.tap(self.delay);
        let w = x + self.gain * held;
        self.line.push(w);
        held - self.gain * w
    }
}

/// A ping-pong echo: the left repeat feeds the right and back. `time` is in
/// samples (up to two seconds), `feedback` how much each repeat keeps.
#[derive(Clone)]
pub struct PingPong {
    l: Line,
    r: Line,
    tone: OnePole,
    pub time: f32,
    pub feedback: f32,
}

impl PingPong {
    /// Repeats darkened above 2.8 kHz, every 227 ms, keeping 38%.
    pub fn new(rate: f32) -> PingPong {
        PingPong {
            l: Line::new(rate as usize * 2),
            r: Line::new(rate as usize * 2),
            tone: OnePole::new(rate, 2800.0),
            time: rate * 0.2268,
            feedback: 0.38,
        }
    }

    pub fn run(&mut self, x: f32) -> (f32, f32) {
        let (dl, dr) = (self.l.tap(self.time), self.r.tap(self.time));
        let fed = self.tone.lp(x + dr * self.feedback);
        self.l.push(fed);
        self.r.push(dl);
        (dl, dr)
    }
}
