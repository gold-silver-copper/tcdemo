//! The fixed step: the world steps at a set rate whatever the frame rate,
//! at most `most` steps a frame (time owed past them is dropped, so a stall
//! slows the game rather than leaving it ever further behind), and each frame
//! is drawn `blend` of the way from the last step to the next.
//! One clock for borrego (300 Hz, 30 a frame), gunfight (2 a frame) or any other rate.

use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub struct Clock {
    step: Duration,
    most: u32,
    behind: Duration,
}

impl Clock {
    /// `rate` steps a second, at most `most` of them in one frame.
    pub fn new(rate: u32, most: u32) -> Clock {
        Clock {
            step: Duration::from_secs(1) / rate.max(1),
            most: most.max(1),
            behind: Duration::ZERO,
        }
    }

    pub fn step(&self) -> Duration {
        self.step
    }

    /// Adds `elapsed` real time; returns how many steps are due now.
    pub fn advance(&mut self, elapsed: Duration) -> u32 {
        self.behind = self
            .behind
            .saturating_add(elapsed)
            .min(self.step * self.most);
        let mut due = 0;
        while self.behind >= self.step {
            self.behind -= self.step;
            due += 1;
        }
        due
    }

    /// How far (0..1) the frame lies between the last step and the next.
    pub fn blend(&self) -> f32 {
        self.behind.as_secs_f32() / self.step.as_secs_f32()
    }

    /// Forgets owed time (after a pause or a replay).
    pub fn reset(&mut self) {
        self.behind = Duration::ZERO;
    }
}
