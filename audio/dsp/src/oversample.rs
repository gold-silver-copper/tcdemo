//! Oversampling: run a nonlinearity at four times the sample rate.

use std::f32::consts::TAU;

/// Runs a nonlinearity at four times the sample rate, so distortion's new
/// harmonics above the audible band are filtered out instead of folding back
/// down as inharmonic fizz. Windowed-sinc filters on the way up and down.
#[derive(Clone)]
pub struct Oversampler {
    taps: Vec<f32>,
    input: Vec<f32>,
    input_at: usize,
    output: Vec<f32>,
    output_at: usize,
}

pub const OVERSAMPLE: usize = 4;
const TAPS: usize = 64;

impl Default for Oversampler {
    fn default() -> Oversampler {
        // Cut off at 0.09 of the high rate (15.9 kHz at 44.1 kHz).
        let cutoff = 0.09f32;
        let mid = (TAPS - 1) as f32 / 2.0;
        let mut taps: Vec<f32> = (0..TAPS)
            .map(|i| {
                let x = i as f32 - mid;
                let sinc = if x == 0.0 {
                    2.0 * cutoff
                } else {
                    (TAU * cutoff * x).sin() / (std::f32::consts::PI * x)
                };
                let w = i as f32 / (TAPS - 1) as f32;
                let blackman = 0.42 - 0.5 * (TAU * w).cos() + 0.08 * (2.0 * TAU * w).cos();
                sinc * blackman
            })
            .collect();
        let sum: f32 = taps.iter().sum();
        for t in &mut taps {
            *t /= sum;
        }
        Oversampler {
            taps,
            input: vec![0.0; TAPS / OVERSAMPLE],
            input_at: 0,
            output: vec![0.0; TAPS],
            output_at: 0,
        }
    }
}

impl Oversampler {
    /// Feeds one sample through `f` at four times the rate and returns one sample.
    pub fn run(&mut self, x: f32, mut f: impl FnMut(f32) -> f32) -> f32 {
        let n = self.input.len();
        if let Some(slot) = self.input.get_mut(self.input_at) {
            *slot = x;
        }
        for phase in 0..OVERSAMPLE {
            // Zero-stuffed interpolation, one polyphase branch per sub-sample.
            let mut up = 0.0;
            for m in 0..n {
                let tap = self
                    .taps
                    .get(phase + m * OVERSAMPLE)
                    .copied()
                    .unwrap_or(0.0);
                let sample = self
                    .input
                    .get((self.input_at + n - m) % n)
                    .copied()
                    .unwrap_or(0.0);
                up += tap * sample;
            }
            let y = f(up * OVERSAMPLE as f32);
            if let Some(slot) = self.output.get_mut(self.output_at) {
                *slot = y;
            }
            self.output_at = (self.output_at + 1) % TAPS;
        }
        self.input_at = (self.input_at + 1) % n;
        // Low-pass at the high rate, keeping only every fourth sample.
        let mut down = 0.0;
        for (j, tap) in self.taps.iter().enumerate() {
            down += tap
                * self
                    .output
                    .get((self.output_at + TAPS - 1 - j) % TAPS)
                    .copied()
                    .unwrap_or(0.0);
        }
        down
    }
}
