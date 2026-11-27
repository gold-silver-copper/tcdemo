//! A formant (vowel) filter: three resonances that turn a buzz into a voice.

use crate::filter::Svf;
use crate::smooth::lerp;

/// Formant centres (Hz), bandwidths (Hz) and gains for a, e, i, o, u
/// (an adult voice, after Peterson & Barney).
const VOWELS: [[(f32, f32, f32); 3]; 5] = [
    [
        (730.0, 90.0, 1.0),
        (1090.0, 110.0, 0.5),
        (2440.0, 160.0, 0.25),
    ],
    [
        (530.0, 60.0, 1.0),
        (1840.0, 100.0, 0.5),
        (2480.0, 120.0, 0.35),
    ],
    [
        (270.0, 60.0, 1.0),
        (2290.0, 100.0, 0.3),
        (3010.0, 120.0, 0.3),
    ],
    [(570.0, 70.0, 1.0), (840.0, 80.0, 0.6), (2410.0, 150.0, 0.2)],
    [
        (300.0, 50.0, 1.0),
        (870.0, 80.0, 0.4),
        (2240.0, 150.0, 0.15),
    ],
];

/// Three band-pass resonances in parallel set to a vowel. `vowel` runs
/// 0 (a) .. 1 (e) .. 2 (i) .. 3 (o) .. 4 (u) and morphs smoothly between
/// neighbours, so it can move every sample (a talking or wah sound). Feed
/// it something rich: a saw, a pulse, noise for a whisper.
#[derive(Clone, Copy, Debug)]
pub struct Formant {
    rate: f32,
    bands: [Svf; 3],
    gains: [f32; 3],
    /// Each band's damping, to bring its peak to unity.
    ks: [f32; 3],
}

impl Formant {
    pub fn new(rate: f32, vowel: f32) -> Formant {
        let mut f = Formant {
            rate,
            bands: [Svf::default(); 3],
            gains: [0.0; 3],
            ks: [1.0; 3],
        };
        f.set(vowel, 1.0);
        f
    }

    /// Moves to `vowel` (0..4), with every formant scaled by `shift`
    /// (1 is an adult voice; above 1 smaller, below 1 larger).
    pub fn set(&mut self, vowel: f32, shift: f32) {
        let v = vowel.clamp(0.0, 4.0);
        let i = (v as usize).min(3);
        let t = v - i as f32;
        let (Some(a), Some(b)) = (VOWELS.get(i), VOWELS.get(i + 1)) else {
            return;
        };
        for (k, ((fa, fb), band)) in a.iter().zip(b).zip(&mut self.bands).enumerate() {
            let freq = lerp(fa.0, fb.0, t) * shift;
            let q = freq / lerp(fa.1, fb.1, t).max(1.0);
            band.set(self.rate, freq, q);
            if let (Some(g), Some(kk)) = (self.gains.get_mut(k), self.ks.get_mut(k)) {
                *g = lerp(fa.2, fb.2, t);
                *kk = 1.0 / q.max(0.05);
            }
        }
    }

    pub fn run(&mut self, x: f32) -> f32 {
        let mut out = 0.0;
        for ((band, g), k) in self.bands.iter_mut().zip(self.gains).zip(self.ks) {
            out += band.run(x).band * k * g;
        }
        out
    }
}
