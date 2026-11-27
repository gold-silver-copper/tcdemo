//! Band-limited wavetables: a set holds frames (spectra to morph between)
//! at one mip level per octave, each with only the harmonics that stay
//! under Nyquist there. Built by additive synthesis once, at startup.

use super::SR;

pub const LEN: usize = 2048;
const LEVELS: usize = 11;
const LOWEST: f32 = 27.5;
/// Where the master's low cut is: a wavetable voice's home note (its
/// tonic) stays at or above it (see `Composer::lift`).
pub const AUDIBLE: f32 = 28.0;

pub struct WaveSet {
    pub frames: usize,
    /// `levels[l]` holds every frame, `LEN` samples each.
    levels: Vec<Vec<f32>>,
}

impl WaveSet {
    /// Builds `frames` spectra: `spectrum(frame_t, harmonic)` gives a
    /// harmonic's amplitude and phase (in turns) for `frame_t` in 0..=1.
    pub fn build(
        frames: usize,
        max_harmonic: usize,
        spectrum: impl Fn(f32, usize) -> (f32, f32),
    ) -> WaveSet {
        let frames = frames.max(1);
        let sine: Vec<f32> = (0..LEN)
            .map(|i| (super::TAU * i as f32 / LEN as f32).sin())
            .collect();
        let mut levels = vec![vec![0.0f32; frames * LEN]; LEVELS];
        for f in 0..frames {
            let ft = if frames == 1 {
                0.0
            } else {
                f as f32 / (frames - 1) as f32
            };
            let spec: Vec<(f32, usize)> = (1..=max_harmonic)
                .map(|h| {
                    let (a, ph) = spectrum(ft, h);
                    (a, (ph.rem_euclid(1.0) * LEN as f32) as usize)
                })
                .collect();
            let mut peak: Option<f32> = None;
            for (l, level) in levels.iter_mut().enumerate() {
                let top = LOWEST * 2f32.powi(l as i32);
                let hmax = ((SR * 0.45) / top).floor().max(1.0) as usize;
                let frame = level.get_mut(f * LEN..(f + 1) * LEN).unwrap_or_default();
                for (h, (a, ph)) in spec.iter().enumerate().take(hmax) {
                    if a.abs() < 1e-5 {
                        continue;
                    }
                    let h1 = h + 1;
                    for (i, s) in frame.iter_mut().enumerate() {
                        *s += a * sine.get((h1 * i + ph) % LEN).copied().unwrap_or(0.0);
                    }
                }
                // Every level shares the loudness of the fullest one.
                let p = *peak.get_or_insert_with(|| {
                    frame.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6)
                });
                for s in frame.iter_mut() {
                    *s /= p;
                }
            }
        }
        WaveSet { frames, levels }
    }

    /// The sample at `phase` (turns) and `morph` (0..=1 across frames) for
    /// a tone of `hz`.
    pub fn sample(&self, phase: f32, morph: f32, hz: f32) -> f32 {
        let l = ((hz.max(1.0) / LOWEST).log2().ceil().max(0.0) as usize).min(LEVELS - 1);
        let Some(level) = self.levels.get(l) else {
            return 0.0;
        };
        let fpos = morph.clamp(0.0, 1.0) * (self.frames - 1) as f32;
        let f0 = fpos.floor() as usize;
        let f1 = (f0 + 1).min(self.frames - 1);
        let ft = fpos - f0 as f32;
        let x = phase.rem_euclid(1.0) * LEN as f32;
        let i0 = x as usize % LEN;
        let i1 = (i0 + 1) % LEN;
        let xt = x - x.floor();
        let at = |f: usize, i: usize| level.get(f * LEN + i).copied().unwrap_or(0.0);
        let a = at(f0, i0) + (at(f0, i1) - at(f0, i0)) * xt;
        let b = at(f1, i0) + (at(f1, i1) - at(f1, i0)) * xt;
        a + (b - a) * ft
    }
}

fn gauss(x: f32, c: f32, w: f32) -> f32 {
    (-((x - c) / w).powi(2)).exp()
}

/// Formant amplitude of harmonic `h` of a 220 Hz voice singing a vowel
/// blended from `v` (0 = a, .25 = o, .5 = u, .75 = e, 1 = i).
fn vowel(v: f32, h: usize) -> f32 {
    const V: [[f32; 3]; 5] = [
        [800.0, 1150.0, 2900.0],
        [450.0, 800.0, 2830.0],
        [325.0, 700.0, 2530.0],
        [400.0, 1700.0, 2600.0],
        [290.0, 1870.0, 2800.0],
    ];
    let p = v.clamp(0.0, 1.0) * 4.0;
    let i = (p.floor() as usize).min(3);
    let t = p - i as f32;
    let (a, b) = (
        V.get(i).copied().unwrap_or(V[0]),
        V.get(i + 1).copied().unwrap_or(V[0]),
    );
    let f = 220.0 * h as f32;
    let mut amp = 0.0;
    for k in 0..3 {
        let c = a.get(k).copied().unwrap_or(0.0) * (1.0 - t) + b.get(k).copied().unwrap_or(0.0) * t;
        amp += gauss(f, c, 90.0 + 40.0 * k as f32) / (1.0 + k as f32);
    }
    amp * (1.0 / (h as f32).sqrt()) + 0.02 / h as f32
}

/// The sets every patch draws from, by index ([`super::patch::Set`]).
pub fn library() -> Vec<WaveSet> {
    let seeded = |h: usize, s: u32| {
        ((h as u32).wrapping_mul(2_654_435_761).wrapping_add(s) % 1000) as f32 / 1000.0
    };
    vec![
        // 0 organ: flute stop, to principal, to full plenum.
        WaveSet::build(6, 64, |t, h| {
            let flute = match h {
                1 => 1.0,
                2 => 0.3,
                3 => 0.08,
                4 => 0.12,
                _ => 0.0,
            };
            let principal = 1.0 / (h as f32).powf(1.3) * if h % 2 == 0 { 0.8 } else { 1.0 };
            let plenum = if [1, 2, 3, 4, 6, 8, 12, 16].contains(&h) {
                0.9 / (h as f32).powf(0.5)
            } else {
                0.15 / h as f32
            };
            let a = if t < 0.5 {
                flute + (principal - flute) * t * 2.0
            } else {
                principal + (plenum - principal) * (t - 0.5) * 2.0
            };
            (a, 0.0)
        }),
        // 1 choir: vowels a o u e i.
        WaveSet::build(9, 40, |t, h| (vowel(t, h), seeded(h, 1) * 0.0)),
        // 2 reed: harmonium / harmonica, dark to bright.
        WaveSet::build(5, 80, |t, h| {
            let odd = if h % 2 == 1 { 1.0 } else { 0.35 + 0.4 * t };
            let tilt = (h as f32).powf(-(1.4 - 0.6 * t));
            let formant = 1.0 + 1.5 * gauss(h as f32 * 300.0, 1400.0 + 800.0 * t, 500.0);
            (odd * tilt * formant, 0.0)
        }),
        // 3 bowed: a sawtooth through a wooden body, dark to bright.
        WaveSet::build(5, 120, |t, h| {
            let body = 1.0
                + 0.9 * gauss(h as f32 * 260.0, 500.0, 180.0)
                + 0.7 * gauss(h as f32 * 260.0, 2600.0 + 600.0 * t, 700.0);
            (
                (h as f32).powf(-(1.25 - 0.35 * t)) * body,
                seeded(h, 3) * 0.1,
            )
        }),
        // 4 breath: flute, ney, bansuri: nearly a sine, a little richer as it's blown harder.
        WaveSet::build(4, 12, |t, h| {
            let a = match h {
                1 => 1.0,
                2 => 0.08 + 0.2 * t,
                3 => 0.05 + 0.12 * t,
                4 => 0.02 + 0.06 * t,
                _ => 0.01 * t / h as f32,
            };
            (a, 0.0)
        }),
        // 5 glass: a pad of shifting partials, scattered phases.
        WaveSet::build(8, 48, |t, h| {
            let w = (super::TAU * (t * 1.7 + seeded(h, 5))).sin() * 0.5 + 0.5;
            let a = w * (h as f32).powf(-0.9) * if h % 3 == 0 { 0.4 } else { 1.0 };
            (a, seeded(h, 55))
        }),
        // 6 saw to square, for basses and the acid line.
        WaveSet::build(4, 400, |t, h| {
            let saw = 1.0 / h as f32;
            let sq = if h % 2 == 1 { 1.0 / h as f32 } else { 0.0 };
            (saw + (sq - saw) * t, 0.0)
        }),
        // 7 sub bass: the fundamental, with a 2nd and 3rd harmonic that grow
        // with the morph, so a low note is heard (and felt) on speakers that
        // can't play its fundamental.
        WaveSet::build(2, 4, |t, h| {
            let a = match h {
                1 => 1.0,
                2 => 0.3 + 0.5 * t,
                3 => 0.1 + 0.3 * t,
                _ => 0.0,
            };
            (a, 0.0)
        }),
    ]
}

/// A wavetable instrument: which set, how its morph moves, an amp envelope,
/// a low-pass that follows the note, breath noise, vibrato, a detuned twin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub set: u8,
    /// Morph at the start, where it settles, and how fast (seconds).
    pub morph: (f32, f32, f32),
    /// A slow wander of the morph: rate in Hz, depth.
    pub lfo: (f32, f32),
    pub amp: super::Adsr,
    /// Low-pass cutoff as a multiple of the note, the extra it opens to at
    /// the start, and how fast that closes (seconds); resonance damping.
    pub cutoff: (f32, f32, f32),
    pub q: f32,
    /// Breath or bow noise, band-passed around the note.
    pub breath: f32,
    pub vibrato: super::Vibrato,
    /// Cents between the twin oscillators (0: one oscillator).
    pub detune: f32,
    pub glide: f32,
    pub scoop: f32,
    pub gain: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct WaveVoice {
    pub patch: Wave,
    phase: [f32; 2],
    env: super::Env,
    filter: super::Svf,
    breath: super::Svf,
    noise: super::Noise,
    pub hz: f32,
    target: f32,
    vel: f32,
    t: f32,
    vib: f32,
}

impl WaveVoice {
    pub fn new(patch: Wave, hz: f32, vel: f32, seed: u32) -> WaveVoice {
        let mut env = super::Env::default();
        env.start(&patch.amp);
        WaveVoice {
            patch,
            phase: [0.0, 0.37],
            env,
            filter: super::Svf::default(),
            breath: super::Svf::default(),
            noise: super::Noise(seed | 1),
            hz: hz * 2f32.powf(-patch.scoop / 12.0),
            target: hz,
            vel,
            t: 0.0,
            vib: 0.0,
        }
    }

    pub fn slide(&mut self, hz: f32, vel: f32) {
        self.target = hz;
        self.vel = self.vel.max(vel * 0.8);
        if self.patch.glide <= 0.0 {
            self.hz = hz;
        }
    }

    pub fn retrigger(&mut self, hz: f32, vel: f32) {
        self.slide(hz, vel);
        self.env.start(&self.patch.amp);
        self.t = 0.0;
    }

    pub fn release(&mut self) {
        self.env.release();
    }

    pub fn done(&self) -> bool {
        self.env.done()
    }

    pub fn releasing(&self) -> bool {
        self.env.releasing()
    }

    pub fn next(&mut self, sets: &[WaveSet], bright: f32) -> f32 {
        let p = self.patch;
        // A scoop falls into place in its own time, also on a voice that
        // does not glide between notes.
        let scoop = 1.0 - (-1.0 / (0.05 * SR)).exp();
        let k = match (p.glide > 0.0, p.scoop != 0.0) {
            (true, scoops) => {
                let glide = 1.0 - (-1.0 / (p.glide * SR)).exp();
                if scoops { glide.max(scoop) } else { glide }
            }
            (false, true) => scoop,
            (false, false) => 1.0,
        };
        self.hz += (self.target - self.hz) * k;
        self.t += 1.0 / SR;
        self.vib = (self.vib + p.vibrato.rate / SR).fract();
        let hz = self.hz * p.vibrato.ratio(self.t, self.vib);
        let env = self.env.tick();
        let settle = 1.0 - (-self.t / p.morph.2.max(0.01)).exp();
        let lfo = (super::TAU * self.t * p.lfo.0).sin() * p.lfo.1;
        let morph = (p.morph.0 + (p.morph.1 - p.morph.0) * settle + lfo + 0.15 * (self.vel - 0.7))
            .clamp(0.0, 1.0);
        let Some(set) = sets.get(usize::from(p.set)) else {
            return 0.0;
        };
        let mut s = set.sample(self.phase[0], morph, hz);
        self.phase[0] = (self.phase[0] + hz / SR).fract();
        if p.detune != 0.0 {
            let hz2 = hz * 2f32.powf(p.detune / 1200.0);
            s = 0.6 * (s + set.sample(self.phase[1], morph, hz2));
            self.phase[1] = (self.phase[1] + hz2 / SR).fract();
        }
        if p.breath > 0.0 {
            let (_, band, _) = self.breath.run(self.noise.tick(), hz * 2.0, 0.7);
            s += band * p.breath * (0.4 + env);
        }
        let open = p.cutoff.0 + p.cutoff.1 * (-self.t / p.cutoff.2.max(0.01)).exp();
        let cutoff = hz * open * (0.5 + bright) * (0.6 + 0.6 * self.vel);
        let (low, _, _) = self.filter.run(s, cutoff, p.q);
        low * env * p.gain * (0.35 + 0.65 * self.vel)
    }
}
