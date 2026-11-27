//! Lo-fi: fewer bits and a lower sample rate.

/// A bitcrusher and sample-rate reducer. `bits` (1..24, fractional is fine)
/// rounds every sample to that many bits' worth of levels; `hold` is the
/// rate (Hz) the signal is resampled at by holding each sample, with no
/// filter, so it aliases the way old samplers and consoles did.
#[derive(Clone, Copy, Debug)]
pub struct Crusher {
    rate: f32,
    phase: f32,
    held: f32,
    pub bits: f32,
    pub hold: f32,
}

impl Crusher {
    pub fn new(rate: f32, bits: f32, hold: f32) -> Crusher {
        Crusher {
            rate,
            phase: 1.0,
            held: 0.0,
            bits,
            hold,
        }
    }

    pub fn run(&mut self, x: f32) -> f32 {
        // max and min turn a NaN into the other side: a bad rate or hold
        // gives a working crusher, never a stuck one.
        let rate = self.rate.max(1.0);
        self.phase += self.hold.max(1.0).min(rate) / rate;
        if !self.phase.is_finite() {
            self.phase = 1.0;
        }
        if self.phase >= 1.0 {
            self.phase -= self.phase.floor();
            let steps = 2f32.powf(self.bits.clamp(1.0, 24.0) - 1.0);
            self.held = (x * steps).round() / steps;
        }
        self.held
    }
}
