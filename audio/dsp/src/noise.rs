//! Noise: white, pink (-3 dB per octave) and brown (-6 dB per octave), each
//! repeating exactly for a seed.

use std::f32::consts::TAU;

/// White noise in -1..1 from a 32-bit xorshift: cheap enough for the audio
/// path, and the same seed gives the same noise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct White {
    state: u32,
}

impl White {
    /// Any seed works. The state is the seed with its lowest bit set, so it
    /// is never zero (xorshift's one stuck state); an even seed therefore
    /// gives the noise of the odd seed after it: 2 and 3 are one noise.
    pub fn new(seed: u32) -> White {
        White { state: seed | 1 }
    }

    pub fn sample(&mut self) -> f32 {
        let s = &mut self.state;
        *s ^= *s << 13;
        *s ^= *s >> 17;
        *s ^= *s << 5;
        *s as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Pink noise: equal energy per octave. Paul Kellet's filter on white
/// noise, within 0.05 dB of -3 dB per octave above 10 Hz at 44.1–48 kHz.
#[derive(Clone, Copy, Debug)]
pub struct Pink {
    white: White,
    b: [f32; 7],
}

impl Pink {
    pub fn new(seed: u32) -> Pink {
        Pink {
            white: White::new(seed),
            b: [0.0; 7],
        }
    }

    /// Roughly -1..1 (it peaks a little past on rare samples).
    pub fn sample(&mut self) -> f32 {
        let w = self.white.sample();
        let [b0, b1, b2, b3, b4, b5, b6] = &mut self.b;
        *b0 = 0.99886 * *b0 + w * 0.055_517_9;
        *b1 = 0.99332 * *b1 + w * 0.075_075_9;
        *b2 = 0.96900 * *b2 + w * 0.153_852;
        *b3 = 0.86650 * *b3 + w * 0.310_485_6;
        *b4 = 0.55000 * *b4 + w * 0.532_952_2;
        *b5 = -0.7616 * *b5 - w * 0.016_898;
        let y = *b0 + *b1 + *b2 + *b3 + *b4 + *b5 + *b6 + w * 0.5362;
        *b6 = w * 0.115_926;
        y * 0.11
    }
}

/// Brown (red) noise: white noise through a leaky integrator whose corner
/// is 10 Hz, scaled to about the loudness of [`White`].
#[derive(Clone, Copy, Debug)]
pub struct Brown {
    white: White,
    leak: f32,
    gain: f32,
    y: f32,
}

impl Brown {
    pub fn new(rate: f32, seed: u32) -> Brown {
        let leak = (-TAU * 10.0 / rate).exp();
        Brown {
            white: White::new(seed),
            leak,
            gain: (1.0 - leak * leak).sqrt(),
            y: 0.0,
        }
    }

    pub fn sample(&mut self) -> f32 {
        self.y = self.leak * self.y + self.gain * self.white.sample();
        self.y
    }
}
