//! Envelopes: ADSR and a multi-segment line envelope. Times are in seconds
//! and exact to the sample at the rate they were built for.

/// Where an [`Adsr`] is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// Attack, decay, sustain, release. The attack rises in a straight line
/// from wherever the level is to 1 (taking `attack` for the whole way), so
/// a retrigger never clicks; the decay falls to `sustain` in `decay`, which
/// holds while the gate is on, and the release falls to 0 in `release` from
/// wherever the level was when the gate went off.
///
/// Linear by default; with [`Adsr::exponential`] the decay and release
/// fall like a real sound does, 60 dB in their time. Times can change
/// between notes ([`Adsr::set`]), and [`Adsr::level`] reads where it is.
#[derive(Clone, Copy, Debug)]
pub struct Adsr {
    rate: f32,
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
    stage: Stage,
    level: f32,
    step: f32,
    /// Samples left in this stage.
    left: u32,
    /// Exponential decay and release, and their per-sample multiplier.
    exp: bool,
    mult: f32,
}

impl Adsr {
    pub fn new(rate: f32, attack: f32, decay: f32, sustain: f32, release: f32) -> Adsr {
        Adsr {
            rate,
            attack,
            decay,
            sustain: sustain.clamp(0.0, 1.0),
            release,
            stage: Stage::Idle,
            level: 0.0,
            step: 0.0,
            left: 0,
            exp: false,
            mult: 1.0,
        }
    }

    /// Decay and release fall exponentially (60 dB over their times).
    pub fn exponential(mut self) -> Adsr {
        self.exp = true;
        self
    }

    /// New times and sustain, used from the next stage on.
    pub fn set(&mut self, attack: f32, decay: f32, sustain: f32, release: f32) {
        self.attack = attack;
        self.decay = decay;
        self.sustain = sustain.clamp(0.0, 1.0);
        self.release = release;
    }

    /// Where it is now, 0..1.
    pub fn level(&self) -> f32 {
        self.level
    }

    /// Enters `stage`, heading for `to` over `seconds` (at least a sample).
    fn begin(&mut self, stage: Stage, to: f32, seconds: f32) {
        let n = (seconds * self.rate).round().max(1.0);
        self.stage = stage;
        self.left = n as u32;
        self.step = (to - self.level) / n;
        // 60 dB in `seconds` toward the target.
        self.mult = 0.001f32.powf(1.0 / n);
    }

    /// The gate going on starts the attack (from the current level, so a
    /// retrigger doesn't click); going off starts the release.
    pub fn gate(&mut self, on: bool) {
        if on {
            self.begin(Stage::Attack, 1.0, self.attack * (1.0 - self.level));
        } else if self.stage != Stage::Idle {
            self.begin(Stage::Release, 0.0, self.release);
        }
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// Idle: finished its release (or its decay, with sustain 0), or never
    /// started.
    pub fn done(&self) -> bool {
        self.stage == Stage::Idle
    }

    pub fn sample(&mut self) -> f32 {
        let (to, then) = match self.stage {
            Stage::Idle | Stage::Sustain => return self.level,
            Stage::Attack => (1.0, Stage::Decay),
            Stage::Decay => (self.sustain, Stage::Sustain),
            Stage::Release => (0.0, Stage::Idle),
        };
        let falling = matches!(self.stage, Stage::Decay | Stage::Release);
        if self.exp && falling {
            self.level = to + (self.level - to) * self.mult;
        } else {
            self.level += self.step;
        }
        self.left = self.left.saturating_sub(1);
        if self.left == 0 {
            self.level = to;
            match then {
                Stage::Decay => self.begin(Stage::Decay, self.sustain, self.decay),
                // Nothing left to hold: a percussive envelope is done.
                Stage::Sustain if self.sustain <= 0.0 => self.stage = Stage::Idle,
                other => self.stage = other,
            }
        }
        self.level
    }
}

/// A line envelope through up to `N` points: from `start`, it moves in a
/// straight line to each `(level, seconds)` in turn and then holds the last
/// level. [`Segments::trigger`] starts it again from the current level.
#[derive(Clone, Copy, Debug)]
pub struct Segments<const N: usize> {
    rate: f32,
    points: [(f32, f32); N],
    /// The point being approached; `N` once finished.
    at: usize,
    /// Samples left on this segment.
    left: u32,
    level: f32,
    step: f32,
}

impl<const N: usize> Segments<N> {
    /// Idle at `start` until triggered.
    pub fn new(rate: f32, start: f32, points: [(f32, f32); N]) -> Segments<N> {
        Segments {
            rate,
            points,
            at: N,
            left: 0,
            level: start,
            step: 0.0,
        }
    }

    pub fn trigger(&mut self) {
        self.begin(0);
    }

    fn begin(&mut self, at: usize) {
        self.at = at;
        if let Some(&(to, seconds)) = self.points.get(at) {
            let n = (seconds * self.rate).round().max(1.0);
            self.left = n as u32;
            self.step = (to - self.level) / n;
        }
    }

    /// Past the last point.
    pub fn done(&self) -> bool {
        self.at >= N
    }

    pub fn sample(&mut self) -> f32 {
        if let Some(&(to, _)) = self.points.get(self.at) {
            self.level += self.step;
            self.left = self.left.saturating_sub(1);
            if self.left == 0 {
                self.level = to;
                self.begin(self.at + 1);
            }
        }
        self.level
    }
}

/// A struck sound's envelope: jumps to a level and falls exponentially,
/// 60 dB in `t60` seconds, one multiply per sample. The ring time can be
/// changed while it rings (a damper, a choke).
#[derive(Clone, Copy, Debug)]
pub struct Decay {
    rate: f32,
    level: f32,
    mult: f32,
}

impl Decay {
    pub fn new(rate: f32) -> Decay {
        Decay {
            rate,
            level: 0.0,
            mult: 0.0,
        }
    }

    /// Strikes to `level`, ringing for `t60`.
    pub fn hit(&mut self, level: f32, t60: f32) {
        self.level = level;
        self.retime(t60);
    }

    /// A new ring time from now on, keeping the level.
    pub fn retime(&mut self, t60: f32) {
        self.mult = 0.001f32.powf(1.0 / (t60.max(1e-4) * self.rate).max(1.0));
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    /// Below -100 dB of a unit hit.
    pub fn done(&self) -> bool {
        self.level.abs() < 1e-5
    }

    pub fn sample(&mut self) -> f32 {
        let y = self.level;
        self.level *= self.mult;
        y
    }
}
