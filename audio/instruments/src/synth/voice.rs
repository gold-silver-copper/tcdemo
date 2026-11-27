//! One sounding note, from a [`Patch`]: a plain description of a struck,
//! plucked or blown sound. A patch can layer three bodies:
//! - modes: up to [`MODES`] resonators struck by a mallet pulse and a noise
//!   burst, with a pitch glide (a tabla's bayan, a kick, a cuica) and a
//!   rattle (a balafon's gourd buzzers);
//! - a noise layer: filtered noise in bursts and grains (claps, shakers,
//!   guiro scrapes, snare wires);
//! - a string or a tone: a plucked waveguide, or oscillators through an
//!   enveloped filter (acid bass, stabs, a reed drone).

use super::blocks::Pluck;
use dsp::{Formant, Modal, OnePole, Svf, White};
use std::f32::consts::TAU;

/// Which output of a state-variable filter a layer takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pass {
    #[default]
    Low,
    Band,
    High,
}

fn tap(f: &mut Svf, x: f32, pass: Pass) -> f32 {
    let o = f.run(x);
    match pass {
        Pass::Low => o.low,
        Pass::Band => o.band,
        Pass::High => o.high,
    }
}

pub const MODES: usize = 10;

/// One mode of a struck body: frequency ratio to the fundamental, level,
/// and decay in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mode {
    pub ratio: f32,
    pub amp: f32,
    pub t60: f32,
}

pub const fn m(ratio: f32, amp: f32, t60: f32) -> Mode {
    Mode { ratio, amp, t60 }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseLayer {
    pub amp: f32,
    pub attack: f32,
    pub decay: f32,
    pub pass: Pass,
    pub cut: f32,
    pub q: f32,
    /// Repeated attacks (a clap's several hands), `gap` seconds apart.
    pub bursts: u8,
    pub gap: f32,
    /// Amplitude grains a second (a guiro's ridges); 0 for none.
    pub grain: f32,
}

impl NoiseLayer {
    pub const NONE: NoiseLayer = NoiseLayer {
        amp: 0.0,
        attack: 0.0,
        decay: 0.0,
        pass: Pass::Low,
        cut: 1000.0,
        q: 0.7,
        bursts: 1,
        gap: 0.0,
        grain: 0.0,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wave {
    #[default]
    Saw,
    Square,
    Sine,
    /// Drawbars: sines at 1, 2, 3, 4, 6 and 8 times the pitch.
    Organ,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub amp: f32,
    pub wave: Wave,
    /// Second oscillator detune in cents (0 for one oscillator).
    pub detune: f32,
    pub cut: f32,
    pub q: f32,
    /// Filter envelope: cutoff multiplier at the attack, falling over `fdecay`.
    pub fenv: f32,
    pub fdecay: f32,
    pub attack: f32,
    /// Held this long, then released over `release`.
    pub hold: f32,
    pub release: f32,
    /// Vibrato depth in cents and rate in Hz.
    pub vib: f32,
    pub vib_rate: f32,
    /// A vowel through dsp's formant filter (0 a .. 3 o .. 4 u): a choir.
    pub vowel: Option<f32>,
}

impl Tone {
    pub const NONE: Tone = Tone {
        amp: 0.0,
        wave: Wave::Saw,
        detune: 0.0,
        cut: 2000.0,
        q: 0.7,
        fenv: 1.0,
        fdecay: 0.2,
        attack: 0.005,
        hold: 0.1,
        release: 0.1,
        vib: 0.0,
        vib_rate: 5.0,
        vowel: None,
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StringLayer {
    pub amp: f32,
    pub t60: f32,
    pub bright: f32,
    pub buzz: f32,
    /// Where the pick hits, 0..0.5 of the length (sets which harmonics sound).
    pub pos: f32,
}

impl StringLayer {
    pub const NONE: StringLayer = StringLayer {
        amp: 0.0,
        t60: 1.0,
        bright: 0.5,
        buzz: 0.0,
        pos: 0.2,
    };
}

/// A sound, described.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub freq: f32,
    pub modes: [Mode; MODES],
    /// Mallet contact time in seconds: short is hard and bright.
    pub mallet: f32,
    /// Noise mixed into the strike (a slap's crack).
    pub strike_noise: f32,
    /// The pitch starts at `glide` x and falls (or rises) to 1 over `glide_time`.
    pub glide: f32,
    pub glide_time: f32,
    pub rattle: f32,
    pub noise: NoiseLayer,
    pub string: StringLayer,
    pub tone: Tone,
    pub gain: f32,
    /// 0 straight to the mix, 1 through the guitar amp.
    pub bus: u8,
}

impl Patch {
    pub const SILENT: Patch = Patch {
        freq: 220.0,
        modes: [Mode {
            ratio: 0.0,
            amp: 0.0,
            t60: 0.0,
        }; MODES],
        mallet: 0.002,
        strike_noise: 0.0,
        glide: 1.0,
        glide_time: 0.05,
        rattle: 0.0,
        noise: NoiseLayer::NONE,
        string: StringLayer::NONE,
        tone: Tone::NONE,
        gain: 1.0,
        bus: 0,
    };

    /// With these modes (extra ones dropped).
    pub fn with_modes(mut self, modes: &[Mode]) -> Patch {
        for (slot, mode) in self.modes.iter_mut().zip(modes) {
            *slot = *mode;
        }
        self
    }

    /// Scales every mode's decay (a hand muting the head).
    pub fn damped(mut self, by: f32) -> Patch {
        for mode in &mut self.modes {
            mode.t60 *= by;
        }
        self
    }

    /// The longest it can ring, in seconds.
    fn life(&self) -> f32 {
        let modes = self
            .modes
            .iter()
            .filter(|m| m.amp > 0.0)
            .fold(0.0f32, |a, m| a.max(m.t60));
        let noise = if self.noise.amp > 0.0 {
            self.noise.attack
                + self.noise.decay * 1.5
                + self.noise.gap * f32::from(self.noise.bursts)
        } else {
            0.0
        };
        let string = if self.string.amp > 0.0 {
            self.string.t60
        } else {
            0.0
        };
        let tone = if self.tone.amp > 0.0 {
            self.tone.attack + self.tone.hold + self.tone.release * 2.0
        } else {
            0.0
        };
        modes.max(noise).max(string).max(tone) + 0.05
    }
}

/// A sounding patch.
#[derive(Clone, Debug)]
pub struct Voice {
    pub patch: Patch,
    pub live: bool,
    /// Samples to wait before it starts (microtiming, strums).
    pub wait: u32,
    pub gain: f32,
    pub pan: (f32, f32),
    pub send: f32,
    /// A group (a wheel): a new note in a choking group damps the old ones.
    pub group: u8,
    /// Which strike started it: a choke spares the notes of its own strike.
    pub strike: u32,
    /// A new note of its choke group starts this many samples into the
    /// block being rendered: fade out from there.
    pub choke_at: Option<u32>,
    /// It chokes its group when it starts (the synth applies it per block).
    pub chokes: bool,
    /// The guitar bus it plays through (guitar patches).
    pub guitar: u8,
    /// The output level while fading out, and how much it falls a sample (0 = not fading).
    fade: f32,
    fade_step: f32,
    t: u32,
    end: u32,
    modes: Modal<MODES>,
    sounding: bool,
    noise: White,
    nf: Svf,
    rattle_f: Svf,
    string: Pluck,
    phase: [f32; 2],
    tf: Svf,
    formant: Formant,
    lp: OnePole,
    sr: f32,
    choked: bool,
}

impl Voice {
    pub fn new(sr: f32, seed: u32) -> Voice {
        Voice {
            patch: Patch::SILENT,
            live: false,
            wait: 0,
            gain: 0.0,
            pan: (0.7, 0.7),
            send: 0.0,
            group: 0,
            strike: 0,
            choke_at: None,
            chokes: false,
            guitar: 0,
            fade: 1.0,
            fade_step: 0.0,
            t: 0,
            end: 0,
            modes: Modal::new(sr, [(0.0, 0.1, 0.0); MODES]),
            sounding: false,
            noise: White::new(seed.wrapping_mul(2_654_435_761).wrapping_add(7)),
            nf: Svf::new(sr, 1000.0, 0.7),
            rattle_f: Svf::new(sr, 1000.0, 2.0),
            string: Pluck::new(sr),
            phase: [0.0; 2],
            tf: Svf::new(sr, 1000.0, 0.7),
            formant: Formant::new(sr, 0.0),
            lp: OnePole::new(sr, sr * 0.4),
            sr,
            choked: false,
        }
    }

    /// How loud it may still be: for stealing the least audible voice.
    pub fn weight(&self) -> f32 {
        if !self.live {
            return -1.0;
        }
        let left = self.end.saturating_sub(self.t) as f32 / self.end.max(1) as f32;
        // A voice already fading out is the cheapest to take.
        let fading = if self.fade_step > 0.0 {
            0.05 * self.fade
        } else {
            1.0
        };
        self.gain * left * fading
    }

    pub fn start(
        &mut self,
        patch: Patch,
        wait: u32,
        gain: f32,
        pan: (f32, f32),
        send: f32,
        group: u8,
    ) {
        let sr = self.sr;
        self.patch = patch;
        self.live = true;
        self.wait = wait;
        self.gain = gain * patch.gain;
        self.pan = pan;
        self.send = send;
        self.group = group;
        self.t = 0;
        self.choked = false;
        self.choke_at = None;
        self.fade = 1.0;
        self.fade_step = 0.0;
        self.end = (patch.life() * sr) as u32;
        let f0 = patch.freq * patch.glide;
        self.modes = Modal::new(sr, patch.modes.map(|m| (f0 * m.ratio, m.t60, m.amp)));
        self.sounding = patch.modes.iter().any(|m| m.amp > 0.0 && m.ratio > 0.0);
        self.nf = Svf::new(sr, patch.noise.cut, patch.noise.q);
        self.rattle_f = Svf::new(sr, (patch.freq * 6.0).min(sr * 0.4), 2.0);
        self.tf = Svf::new(sr, patch.tone.cut, patch.tone.q);
        self.formant = Formant::new(sr, patch.tone.vowel.unwrap_or(0.0));
        self.phase = [0.0; 2];
        self.lp = OnePole::new(sr, sr * 0.4);
        if patch.string.amp > 0.0 {
            let s = patch.string;
            let mut n = self.noise;
            self.string
                .pluck(patch.freq, s.t60, s.bright, s.buzz, |i, len| {
                    // A pick's triangle shaped by where it plucks, plus a little noise.
                    let x = i as f32 / len as f32;
                    let p = s.pos.clamp(0.05, 0.5);
                    let tri = if x < p { x / p } else { (1.0 - x) / (1.0 - p) };
                    tri * 0.8 + n.sample() * 0.25 * s.bright
                });
            self.noise = n;
        }
    }

    /// Damps it quickly (a new stroke on the same drum).
    /// Fades it out over `seconds` (a new stroke on the same drum, a new
    /// piece). One that hasn't started yet never will.
    pub fn choke(&mut self, seconds: f32) {
        if !self.live || self.choked {
            return;
        }
        if self.wait > 0 {
            self.live = false;
            return;
        }
        self.choked = true;
        let f = self.patch.freq;
        for (i, m) in self.patch.modes.iter().enumerate() {
            self.modes.set(i, f * m.ratio, seconds, m.amp);
        }
        self.fade_step = 1.0 / (seconds.max(0.002) * self.sr);
    }

    /// Adds `n` frames into the dry stereo buffer and the reverb send.
    pub fn render(&mut self, dry: &mut [f32], wet: &mut [f32]) {
        let (pan, send) = (self.pan, self.send);
        let (dry, wet) = (dry.as_chunks_mut::<2>().0, wet.as_chunks_mut::<2>().0);
        let frames = dry.len().min(wet.len());
        self.run(frames, |k, s| {
            if let Some([l, r]) = dry.get_mut(k) {
                *l += s * pan.0;
                *r += s * pan.1;
            }
            if let Some([l, r]) = wet.get_mut(k) {
                *l += s * send * pan.0;
                *r += s * send * pan.1;
            }
        });
    }

    /// Adds its sound unpanned into `out`, one sample a frame (a guitar
    /// into its amp: pan and sends come after the amp).
    pub fn render_mono(&mut self, out: &mut [f32]) {
        let frames = out.len();
        self.run(frames, |k, s| {
            if let Some(o) = out.get_mut(k) {
                *o += s;
            }
        });
    }

    /// Runs `frames` samples, handing each one to `emit` with its frame.
    fn run(&mut self, frames: usize, mut emit: impl FnMut(usize, f32)) {
        let sr = self.sr;
        let p = self.patch;
        for k in 0..frames {
            if self.choke_at.is_some_and(|c| k as u32 >= c) {
                self.choke_at = None;
                self.choke(0.03);
                if !self.live {
                    return;
                }
            }
            if self.wait > 0 {
                self.wait -= 1;
                continue;
            }
            if self.t >= self.end || self.fade <= 0.0 {
                self.live = false;
                return;
            }
            let t = self.t as f32 / sr;
            let mut s = 0.0;

            // The struck body.
            if self.sounding {
                let pulse = if t < p.mallet {
                    let x = t / p.mallet;
                    (1.0 - (TAU * x).cos()) / p.mallet * (1.0 / sr)
                } else {
                    0.0
                };
                let crack = if t < 0.012 && p.strike_noise > 0.0 {
                    self.noise.sample() * p.strike_noise * (1.0 - t / 0.012) * 0.25
                } else {
                    0.0
                };
                let exc = pulse + crack;
                if p.glide != 1.0 && self.t.is_multiple_of(16) && t < p.glide_time * 4.0 {
                    let g = 1.0 + (p.glide - 1.0) * (-t / p.glide_time.max(1e-4)).exp();
                    for (i, mode) in p.modes.iter().enumerate() {
                        self.modes
                            .set(i, p.freq * g * mode.ratio, mode.t60, mode.amp);
                    }
                }
                let mut body = self.modes.run(exc);
                if p.rattle > 0.0 {
                    let buzz = tap(&mut self.rattle_f, self.noise.sample(), Pass::Band);
                    body += buzz * body.abs() * p.rattle * 3.0;
                }
                s += body;
            }

            // Noise in bursts and grains.
            let nl = p.noise;
            if nl.amp > 0.0 {
                let mut env = 0.0f32;
                for b in 0..nl.bursts {
                    let tb = t - f32::from(b) * nl.gap;
                    if tb >= 0.0 {
                        let last = b + 1 == nl.bursts;
                        let decay = if last {
                            nl.decay
                        } else {
                            nl.decay.min(nl.gap * 0.6)
                        };
                        let e = if tb < nl.attack {
                            tb / nl.attack.max(1e-5)
                        } else {
                            (-(tb - nl.attack) / decay.max(1e-4) * 3.0).exp()
                        };
                        env = env.max(e);
                    }
                }
                if nl.grain > 0.0 {
                    let g = (t * nl.grain).fract();
                    env *= (1.0 - g).powi(3);
                }
                s += tap(&mut self.nf, self.noise.sample(), nl.pass) * env * nl.amp;
            }

            // A plucked string.
            if p.string.amp > 0.0 {
                s += self.string.run() * p.string.amp;
            }

            // Oscillators through an enveloped filter.
            let tn = p.tone;
            if tn.amp > 0.0 {
                let vib = if tn.vib > 0.0 {
                    (tn.vib / 1200.0 * (TAU * tn.vib_rate * t).sin()).exp2()
                } else {
                    1.0
                };
                let mut osc = 0.0;
                let n = if tn.detune != 0.0 { 2 } else { 1 };
                for (k, ph) in self.phase.iter_mut().enumerate().take(n) {
                    let det = if k == 1 {
                        (tn.detune / 1200.0).exp2()
                    } else {
                        1.0
                    };
                    let inc = p.freq * vib * det / sr;
                    *ph = (*ph + inc).fract();
                    osc += match tn.wave {
                        Wave::Saw => dsp::osc::saw(*ph, inc),
                        Wave::Square => dsp::osc::square(*ph, inc),
                        Wave::Sine => dsp::osc::sin_turns(*ph),
                        Wave::Organ => {
                            let mut o = 0.0;
                            for (h, a) in [
                                (1.0, 1.0),
                                (2.0, 0.7),
                                (3.0, 0.45),
                                (4.0, 0.35),
                                (6.0, 0.2),
                                (8.0, 0.15),
                            ] {
                                if p.freq * h < sr * 0.45 {
                                    o += a * dsp::osc::sin_turns((*ph * h).fract());
                                }
                            }
                            o * 0.35
                        }
                    };
                }
                osc /= n as f32;
                let fe = 1.0 + (tn.fenv - 1.0) * (-t / tn.fdecay.max(1e-4)).exp();
                if self.t.is_multiple_of(8) {
                    self.tf.set(sr, (tn.cut * fe).min(sr * 0.45), tn.q);
                }
                let mut f = self.tf.run(osc).low;
                if tn.vowel.is_some() {
                    // dsp's formant bands peak at unity: lift the voice back up.
                    f = self.formant.run(f) * 10.0;
                }
                let amp = if t < tn.attack {
                    t / tn.attack.max(1e-5)
                } else if t < tn.attack + tn.hold {
                    1.0
                } else {
                    (-(t - tn.attack - tn.hold) / tn.release.max(1e-4) * 4.0).exp()
                };
                s += f * amp * tn.amp;
            }

            let s = self.lp.lp(s) * self.gain * self.fade;
            self.fade = (self.fade - self.fade_step).max(0.0);
            emit(k, s);
            self.t += 1;
        }
    }
}
