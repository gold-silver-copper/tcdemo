//! FM synthesis: a modulator operator driving a carrier.

use crate::osc::sin_turns;

/// Two sine operators: a modulator at `ratio` times the carrier's frequency
/// bends the carrier's phase by `index` (radians of deviation / 2π, in
/// turns). `feedback` feeds the modulator into itself, from sine toward saw.
#[derive(Clone, Copy, Debug)]
pub struct FmPair {
    rate: f32,
    carrier: f32,
    modulator: f32,
    last: f32,
    pub ratio: f32,
    pub feedback: f32,
}

impl FmPair {
    pub fn new(rate: f32, ratio: f32) -> FmPair {
        FmPair {
            rate,
            carrier: 0.0,
            modulator: 0.0,
            last: 0.0,
            ratio,
            feedback: 0.0,
        }
    }

    /// The next sample at carrier `freq` Hz with modulation `index` (turns).
    pub fn next(&mut self, freq: f32, index: f32) -> f32 {
        let m = sin_turns(self.modulator + self.feedback * self.last);
        // Averaging the last two samples keeps feedback from squealing.
        self.last = 0.5 * (self.last + m);
        let y = sin_turns(self.carrier + index * m);
        let dt = freq / self.rate;
        let dt = if dt.is_finite() { dt } else { 0.0 };
        let wrap = |p: f32| {
            if p.is_finite() {
                p.rem_euclid(1.0)
            } else {
                0.0
            }
        };
        self.carrier = wrap(self.carrier + dt);
        self.modulator = wrap(self.modulator + dt * self.ratio);
        if !self.last.is_finite() {
            self.last = 0.0;
        }
        y
    }
}
