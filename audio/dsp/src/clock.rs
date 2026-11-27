//! A tempo clock for scheduling by beats at sample accuracy.

/// Counts beats as samples pass. Each [`Clock::tick`] is one sample; it
/// says when a new step (one of `steps` per beat) starts on that sample.
/// It counts samples since the last tempo change, so it never drifts,
/// and the tempo can change at any sample.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    rate: f32,
    bpm: f32,
    steps: u32,
    /// Beats at the last tempo change, and samples since.
    origin: f64,
    since: u64,
    /// The next step to announce.
    next: u64,
}

impl Clock {
    /// `steps` per beat: 1 for beats, 4 for sixteenths in 4/4.
    pub fn new(rate: f32, bpm: f32, steps: u32) -> Clock {
        Clock {
            rate,
            bpm,
            steps: steps.max(1),
            origin: 0.0,
            since: 0,
            next: 0,
        }
    }

    pub fn set_bpm(&mut self, bpm: f32) {
        self.origin = self.beat();
        self.since = 0;
        self.bpm = bpm;
    }

    pub fn bpm(&self) -> f32 {
        self.bpm
    }

    /// Where the clock is, in beats.
    pub fn beat(&self) -> f64 {
        self.origin + self.since as f64 / self.samples_per_beat()
    }

    /// Samples in one beat at the current tempo.
    pub fn samples_per_beat(&self) -> f64 {
        f64::from(self.rate) * 60.0 / f64::from(self.bpm.max(1e-3))
    }

    /// Advances one sample. Returns the step number when a step starts on
    /// this sample (step 0 on the very first).
    pub fn tick(&mut self) -> Option<u64> {
        // A hair of slack, so a step due on a sample isn't lost to rounding.
        let step = (self.beat() * f64::from(self.steps) + 1e-9).floor() as u64;
        self.since += 1;
        if step >= self.next {
            // (Saturating: a rate of nothing puts the first step at the end
            // of time, and there is no step after it.)
            self.next = step.saturating_add(1);
            Some(step)
        } else {
            None
        }
    }
}
