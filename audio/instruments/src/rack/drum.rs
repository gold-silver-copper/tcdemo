//! Drums from a pitched body (a sine with a pitch sweep and its own FM
//! modulator, for membranes and metal) and a filtered noise burst.

use super::{Noise, SR, Svf, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The body's pitch in Hz, or with `tuned` a multiple of the tonic's.
    pub hz: f32,
    pub tuned: bool,
    /// The body starts this many times higher and falls in `sweep_t` seconds.
    pub sweep: f32,
    pub sweep_t: f32,
    /// Semitones the body bends up over its decay (the bayan's press).
    pub bend: f32,
    pub decay: f32,
    pub body: f32,
    /// The body's modulator: ratio and index (harmonic ring, metal).
    pub fm_ratio: f32,
    pub fm_index: f32,
    pub noise: f32,
    pub noise_hz: f32,
    pub noise_q: f32,
    pub noise_decay: f32,
}

pub const fn hit(hz: f32, decay: f32, body: f32) -> Hit {
    Hit {
        hz,
        tuned: false,
        sweep: 1.0,
        sweep_t: 0.02,
        bend: 0.0,
        decay,
        body,
        fm_ratio: 1.0,
        fm_index: 0.0,
        noise: 0.0,
        noise_hz: 3000.0,
        noise_q: 1.0,
        noise_decay: 0.05,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DrumVoice {
    hit: Hit,
    hz: f32,
    t: f32,
    phase: f32,
    mphase: f32,
    noise: Noise,
    filter: Svf,
    gain: f32,
}

impl DrumVoice {
    /// `ratio` pitches the whole hit (a chopped break played faster).
    pub fn new(mut hit: Hit, tonic_hz: f32, vel: f32, seed: u32, ratio: f32) -> DrumVoice {
        hit.noise_hz *= ratio;
        hit.decay /= ratio.sqrt();
        hit.noise_decay /= ratio.sqrt();
        DrumVoice {
            hit,
            hz: if hit.tuned { hit.hz * tonic_hz } else { hit.hz } * ratio,
            t: 0.0,
            phase: 0.0,
            mphase: 0.0,
            noise: Noise(seed | 1),
            filter: Svf::default(),
            gain: vel,
        }
    }

    pub fn done(&self) -> bool {
        self.t > (self.hit.decay * 7.0).max(self.hit.noise_decay * 7.0) + 0.01
    }

    pub fn tick(&mut self) -> f32 {
        let h = &self.hit;
        let t = self.t;
        self.t += 1.0 / SR;
        let sweep = 1.0 + (h.sweep - 1.0) * (-t / h.sweep_t.max(1e-3)).exp();
        let bend = 2f32.powf(h.bend * (1.0 - (-t / (h.decay * 0.8).max(1e-3)).exp()) / 12.0);
        let hz = self.hz * sweep * bend;
        self.mphase = (self.mphase + hz * h.fm_ratio / SR).fract();
        let m = (TAU * self.mphase).sin() * h.fm_index * (-t / (h.decay * 0.5).max(1e-3)).exp();
        self.phase = (self.phase + hz / SR).fract();
        let attack = (t / 0.0015).min(1.0);
        let body = (TAU * self.phase + m).sin() * (-t / h.decay.max(1e-3)).exp() * h.body;
        let n = if h.noise > 0.0 {
            let (_, band, _) = self.filter.run(self.noise.tick(), h.noise_hz, h.noise_q);
            band * h.noise * (-t / h.noise_decay.max(1e-3)).exp()
        } else {
            0.0
        };
        (body + n) * attack * self.gain
    }
}
