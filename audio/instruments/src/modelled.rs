//! What each instrument sounds like: the sound a stroke makes as a
//! [`Patch`] (modes of a membrane, a bar, a kettle or a bell; a string; a
//! filtered noise; a tone). Percussion first: most instruments are modelled
//! bodies struck by a hand, a stick or a padded beater.

use crate::synth::Pass;
use crate::synth::{Mode, NoiseLayer, Patch, StringLayer, Tone, Wave, m};
use seed::Rng;
use wheel::Instrument as Instr;

/// Ideal circular membrane: the first ten mode ratios.
const MEMB: [f32; 10] = [
    1.0, 1.594, 2.136, 2.296, 2.653, 2.918, 3.156, 3.501, 3.600, 4.060,
];

/// One stroke to sound.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub stroke: u8,
    /// 0..1.2: how hard.
    pub vel: f32,
    /// The pitch for pitched instruments, the head's tuning for drums.
    pub hz: f32,
    /// How long the step lasts in seconds (holds, tremolo, strums).
    pub dur: f32,
}

/// A note an instrument asks for: a patch, a delay in seconds, a gain.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub patch: Patch,
    pub delay: f32,
    pub gain: f32,
}

fn body(freq: f32, mallet: f32, modes: &[Mode]) -> Patch {
    Patch {
        freq,
        mallet,
        ..Patch::SILENT
    }
    .with_modes(modes)
}

fn membrane(freq: f32, t60: f32, tilt: f32, count: usize) -> Patch {
    let mut modes = [Mode::default(); 10];
    for (i, (slot, r)) in modes.iter_mut().zip(MEMB).enumerate().take(count) {
        let k = i as f32;
        *slot = m(
            r,
            (1.0 / (1.0 + k * tilt)) * if i == 0 { 1.0 } else { 0.7 },
            t60 / (1.0 + k * 0.5),
        );
    }
    body(freq, 0.004, &modes)
}

fn noise(amp: f32, pass: Pass, cut: f32, q: f32, attack: f32, decay: f32) -> NoiseLayer {
    NoiseLayer {
        amp,
        attack,
        decay,
        pass,
        cut,
        q,
        bursts: 1,
        gap: 0.0,
        grain: 0.0,
    }
}

fn string(freq: f32, t60: f32, bright: f32, buzz: f32, pos: f32) -> Patch {
    Patch {
        freq,
        string: StringLayer {
            amp: 1.0,
            t60,
            bright,
            buzz,
            pos,
        },
        ..Patch::SILENT
    }
}

fn bell(freq: f32, mallet: f32, t: f32, ratios: &[(f32, f32)]) -> Patch {
    let mut modes = [Mode::default(); 10];
    for (i, (slot, (r, a))) in modes.iter_mut().zip(ratios).enumerate() {
        *slot = m(*r, *a, t / (1.0 + i as f32 * 0.4));
    }
    body(freq, mallet, &modes)
}

/// What each instrument sounds like.
pub trait Strike {
    /// The choke group of a stroke: 1 hi-hats (closed chokes open), 2 one
    /// voice at a time on this part (a string, a mono synth), 0 none.
    fn choke(self, stroke: u8) -> u8;
    /// A drum's natural head pitch (pitched instruments take theirs from the scale).
    fn base_hz(self) -> f32;
    /// The sound of `hit`: one or more parts.
    fn strike(self, hit: Hit, chord: &[f32], rng: &mut Rng, emit: &mut impl FnMut(Part));
}

impl Strike for Instr {
    fn choke(self, stroke: u8) -> u8 {
        use Instr::*;
        match self {
            Hat | OpenHat => 1,
            Kit if matches!(self.stroke_name(stroke), 'h' | 'o') => 1,
            Riff | Bass | Reese | Lead | Flute | Acid | Sub | Sitar => 2,
            _ => 0,
        }
    }

    fn base_hz(self) -> f32 {
        use Instr::*;
        match self {
            Conga => 190.0,
            Bongo => 420.0,
            Cowbell => 560.0,
            Clave => 2300.0,
            Tabla => 300.0,
            Gong => 46.0,
            Kethuk => 260.0,
            Kendang => 140.0,
            Gankogui => 720.0,
            Kagan => 520.0,
            Kidi => 330.0,
            Sogo => 220.0,
            Atsimevu => 160.0,
            Kick => 48.0,
            Tapan => 72.0,
            Darbuka => 120.0,
            Cajon => 88.0,
            Surdo => 56.0,
            Caixa => 210.0,
            Tamborim => 640.0,
            Agogo => 880.0,
            Repinique => 380.0,
            Woodblock => 820.0,
            Mokugyo => 430.0,
            Kit => 1.0,
            _ => 220.0,
        }
    }

    fn strike(self, hit: Hit, chord: &[f32], rng: &mut Rng, emit: &mut impl FnMut(Part)) {
        use Instr::*;
        let f = hit.hz;
        let v = hit.vel;
        let s = hit.stroke;
        let one = |emit: &mut dyn FnMut(Part), patch: Patch, gain: f32| {
            emit(Part {
                patch,
                delay: 0.0,
                gain,
            })
        };
        // Harder strokes are brighter: shorter contact.
        let hard = 1.0 / (0.6 + v);
        match self {
            // grammar's voices play on grammar's own synth (crate::grammar).
            Tremolo | Thall | LeadGuitar | Clean | BassGuitar | CourtHarpsichord | DarkPad
            | Horn | Epiano | Harmonica | RingSitar | DroneTanpura | SoftMarimba | Vibes | Bell
            | BrightSaron | BrightBonang | BigGong | Oud | SynthBass | Upright | Brass | Pluck
            | Kanun | ChurchOrgan | DarkChoir | Chant | Reed | Fiddle | Strings | Bansuri | Ney
            | WarmPad | GlassPad | SineSub | SubBass | AcidLine | Drums => {}
            Conga | Bongo => {
                let short = if self == Bongo { 0.6 } else { 1.0 };
                let open = membrane(f, 0.45 * short, 0.9, 7);
                let p = match s {
                    0 => Patch {
                        mallet: 0.0035 * hard,
                        strike_noise: 0.15,
                        ..open
                    },
                    1 => Patch {
                        freq: f * 1.04,
                        mallet: 0.0012,
                        strike_noise: 1.4,
                        noise: noise(0.35, Pass::Band, 2600.0, 1.2, 0.0005, 0.05),
                        ..membrane(f * 1.04, 0.12 * short, 0.2, 8)
                    },
                    2 => Patch {
                        mallet: 0.003,
                        strike_noise: 0.3,
                        ..open.damped(0.15)
                    },
                    3 => Patch {
                        mallet: 0.009,
                        gain: 0.6,
                        ..membrane(f * 0.92, 0.18, 1.5, 3)
                    },
                    _ => Patch {
                        mallet: 0.004,
                        gain: 0.45,
                        ..open.damped(0.2)
                    },
                };
                one(emit, p, v);
            }
            Cowbell | Agogo | Gankogui => {
                let ratios: &[(f32, f32)] = match self {
                    Cowbell => &[
                        (1.0, 1.0),
                        (1.504, 0.7),
                        (2.03, 0.45),
                        (2.93, 0.25),
                        (3.62, 0.12),
                    ],
                    _ => &[
                        (1.0, 1.0),
                        (2.41, 0.5),
                        (3.94, 0.25),
                        (5.33, 0.12),
                        (6.9, 0.06),
                    ],
                };
                let (hz, t) = match (self, s) {
                    (Cowbell, 0) => (f, 0.35),
                    (Cowbell, _) => (f * 1.18, 0.12),
                    (_, 0) => (f, 0.9),
                    _ => (f * 1.42, 0.7),
                };
                let mut p = bell(hz, 0.0007, t, ratios);
                p.strike_noise = 0.4;
                one(emit, p, v * 0.7);
            }
            Clave => {
                let p = body(
                    f * rng.range(0.995, 1.005),
                    0.0005,
                    &[m(1.0, 1.0, 0.13), m(2.72, 0.18, 0.04)],
                );
                one(emit, p, v * 0.8);
            }
            Woodblock | Mokugyo => {
                let hz = if s == 1 { f * 0.78 } else { f };
                let t = if self == Mokugyo { 0.16 } else { 0.08 };
                let p = body(
                    hz,
                    0.0009,
                    &[m(1.0, 1.0, t), m(2.31, 0.3, t * 0.4), m(3.9, 0.1, t * 0.2)],
                );
                one(emit, p, v * 0.75);
            }
            Guiro => {
                let mut n = noise(
                    0.7,
                    Pass::Band,
                    3200.0,
                    2.5,
                    0.01,
                    if s == 0 { 0.16 } else { 0.035 },
                );
                n.grain = 70.0;
                one(
                    emit,
                    Patch {
                        noise: n,
                        ..Patch::SILENT
                    },
                    v * 0.6,
                );
            }
            Axatse | Chocalho => {
                let (cut, decay) = if s == 0 {
                    (4200.0, 0.08)
                } else {
                    (6500.0, 0.04)
                };
                let mut p = Patch {
                    noise: noise(0.8, Pass::Band, cut, 0.9, 0.006, decay),
                    ..Patch::SILENT
                };
                if self == Chocalho {
                    p = p.with_modes(&[
                        m(4100.0 / 220.0, 0.12, 0.07),
                        m(5300.0 / 220.0, 0.1, 0.06),
                        m(6900.0 / 220.0, 0.08, 0.05),
                    ]);
                    p.mallet = 0.001;
                }
                one(emit, p, v * 0.5);
            }
            Tabla => {
                let dayan = |kind: u8| -> Patch {
                    let harm = [
                        m(1.0, 1.0, 0.9),
                        m(2.0, 0.6, 0.7),
                        m(3.0, 0.45, 0.5),
                        m(4.0, 0.25, 0.4),
                        m(5.0, 0.15, 0.3),
                        m(1.5, 0.08, 0.2),
                    ];
                    match kind {
                        // na / ta: on the rim, bright and ringing
                        0 => Patch {
                            mallet: 0.0011,
                            strike_noise: 0.35,
                            ..body(f, 0.0011, &harm)
                        },
                        // tin: open centre, the fundamental
                        1 => Patch {
                            mallet: 0.0028,
                            ..body(f, 0.0028, &harm[..3])
                        },
                        // te: closed, a click
                        _ => Patch {
                            strike_noise: 0.6,
                            gain: 0.5,
                            ..body(f, 0.0015, &harm).damped(0.08)
                        },
                    }
                };
                let bayan = |open: bool| -> Patch {
                    let b = membrane(f / 3.2, 0.9, 1.4, 4);
                    if open {
                        Patch {
                            glide: 0.86,
                            glide_time: 0.12,
                            mallet: 0.006,
                            gain: 1.2,
                            ..b
                        }
                    } else {
                        Patch {
                            strike_noise: 0.5,
                            mallet: 0.004,
                            gain: 0.6,
                            ..b.damped(0.08)
                        }
                    }
                };
                let parts: [Option<Patch>; 2] = match s {
                    0 => [Some(dayan(0)), Some(bayan(true))],
                    1 => [Some(dayan(1)), Some(bayan(true))],
                    2 | 4 => [Some(dayan(0)), None],
                    3 => [Some(dayan(1)), None],
                    5 => [Some(bayan(true)), None],
                    6 => [Some(bayan(false)), None],
                    _ => [Some(dayan(2)), None],
                };
                for p in parts.into_iter().flatten() {
                    one(emit, p, v * 0.8);
                }
            }
            Tanpura => one(emit, string(f, 7.0, 0.85, 0.55, 0.08), v * 0.35),
            Sitar => {
                let p = string(f, if s == 1 { 0.3 } else { 3.2 }, 0.9, 0.65, 0.11);
                one(emit, p, v * 0.55);
            }
            Tres => {
                let t = if s == 1 { 0.12 } else { 2.2 };
                for (k, det) in [-3.0f32, 3.0].into_iter().enumerate() {
                    let hz = f * (det / 1200.0).exp2() * if k == 1 { 2.0 } else { 1.0 };
                    emit(Part {
                        patch: string(hz, t, 0.75, 0.0, 0.14),
                        delay: k as f32 * 0.004,
                        gain: v * if k == 1 { 0.3 } else { 0.45 },
                    });
                }
            }
            Bass => {
                let t = if s == 1 { 0.18 } else { 1.6 };
                let mut p = string(f, t, 0.28, 0.0, 0.22);
                p.tone = Tone {
                    amp: 0.35,
                    wave: Wave::Sine,
                    hold: (hit.dur * 0.8).min(t),
                    release: 0.08,
                    fenv: 1.0,
                    cut: 400.0,
                    ..Tone::NONE
                };
                one(emit, p, v * 0.8);
            }
            Gong => {
                let p = body(
                    f,
                    0.03,
                    &[
                        m(1.0, 1.0, 11.0),
                        m(1.0065, 0.8, 11.0),
                        m(1.98, 0.35, 7.0),
                        m(2.95, 0.2, 4.5),
                        m(4.1, 0.1, 2.5),
                        m(5.3, 0.05, 1.5),
                    ],
                );
                one(emit, p, v * 1.3);
            }
            Kempul => {
                let p = body(
                    f,
                    0.016,
                    &[
                        m(1.0, 1.0, 4.5),
                        m(1.005, 0.6, 4.5),
                        m(2.0, 0.3, 2.0),
                        m(2.9, 0.12, 1.2),
                    ],
                );
                one(emit, p, v * 0.9);
            }
            Kenong => {
                let p = body(
                    f,
                    0.009,
                    &[
                        m(1.0, 1.0, 2.6),
                        m(1.003, 0.5, 2.6),
                        m(2.75, 0.15, 0.8),
                        m(4.2, 0.05, 0.4),
                    ],
                );
                one(emit, p, v * 0.7);
            }
            Kethuk => {
                let p = body(f, 0.006, &[m(1.0, 1.0, 0.25), m(2.6, 0.2, 0.08)]);
                one(emit, p, v * 0.6);
            }
            Saron | Bonang | Balafon | Marimba | Glass => {
                let (mallet, modes): (f32, &[Mode]) = match self {
                    Saron => (
                        0.0014,
                        &[m(1.0, 1.0, 1.7), m(2.71, 0.28, 0.5), m(5.2, 0.07, 0.2)],
                    ),
                    Bonang => (
                        0.004,
                        &[
                            m(1.0, 1.0, 1.5),
                            m(2.42, 0.22, 0.5),
                            m(3.2, 0.08, 0.25),
                            m(4.6, 0.04, 0.15),
                        ],
                    ),
                    Balafon => (
                        0.0022,
                        &[m(1.0, 1.0, 0.7), m(3.9, 0.3, 0.2), m(9.2, 0.08, 0.06)],
                    ),
                    Marimba => (
                        0.0035,
                        &[m(1.0, 1.0, 1.3), m(3.99, 0.22, 0.35), m(9.9, 0.04, 0.09)],
                    ),
                    _ => (
                        0.0007,
                        &[
                            m(1.0, 1.0, 2.6),
                            m(2.76, 0.32, 1.0),
                            m(5.4, 0.1, 0.4),
                            m(8.93, 0.04, 0.2),
                        ],
                    ),
                };
                let mut p = body(f, mallet * hard, modes);
                if s == 1 {
                    p = p.damped(0.12);
                }
                if self == Balafon {
                    p.rattle = 0.35;
                }
                let ombak = matches!(self, Saron | Bonang);
                one(emit, p, v * if ombak { 0.42 } else { 0.6 });
                if ombak {
                    // The paired instrument tuned a few hertz apart: the beating (ombak).
                    emit(Part {
                        patch: Patch { freq: f + 4.5, ..p },
                        delay: rng.range(0.0, 0.008),
                        gain: v * 0.38,
                    });
                }
            }
            Kendang => {
                let p = match s {
                    0 => Patch {
                        glide: 1.12,
                        glide_time: 0.06,
                        ..membrane(f, 0.4, 1.0, 5)
                    },
                    1 => Patch {
                        strike_noise: 1.0,
                        mallet: 0.0012,
                        ..membrane(f * 2.6, 0.08, 0.3, 6)
                    },
                    2 => Patch {
                        gain: 0.5,
                        mallet: 0.002,
                        ..membrane(f * 2.2, 0.1, 0.5, 5)
                    },
                    _ => Patch {
                        glide: 0.88,
                        glide_time: 0.1,
                        mallet: 0.007,
                        ..membrane(f * 0.6, 0.5, 1.6, 3)
                    },
                };
                one(emit, p, v * 0.8);
            }
            Kagan | Kidi | Sogo | Atsimevu | Repinique | Tamborim => {
                let t = match self {
                    Kagan => 0.18,
                    Kidi => 0.3,
                    Sogo => 0.4,
                    Atsimevu => 0.55,
                    Repinique => 0.3,
                    _ => 0.09,
                };
                let stick = matches!(self, Kagan | Kidi | Sogo | Repinique | Tamborim);
                let mallet = if stick { 0.0009 } else { 0.0035 * hard };
                let base = Patch {
                    mallet,
                    strike_noise: if stick { 0.5 } else { 0.2 },
                    ..membrane(f, t, 0.9, 7)
                };
                let c = self.stroke_name(s);
                let p = match c {
                    'p' | 'm' => Patch {
                        freq: f * 1.07,
                        ..base.damped(0.18)
                    },
                    's' => Patch {
                        strike_noise: 1.3,
                        mallet: 0.001,
                        noise: noise(0.3, Pass::Band, 2400.0, 1.0, 0.0005, 0.05),
                        ..base.damped(0.3)
                    },
                    'b' => Patch {
                        glide: 0.92,
                        glide_time: 0.05,
                        ..base
                    },
                    // The talking drum's squeeze: pitch rising after the stroke.
                    'g' => Patch {
                        glide: 0.75,
                        glide_time: 0.09,
                        ..base
                    },
                    // A stick on the shell.
                    'k' => body(f * 5.2, 0.0006, &[m(1.0, 1.0, 0.05), m(2.4, 0.3, 0.02)]),
                    _ => base,
                };
                one(emit, p, v * 0.75);
            }
            Kick => {
                let p = Patch {
                    glide: 3.4,
                    glide_time: 0.028,
                    mallet: 0.0011,
                    strike_noise: 0.25,
                    ..body(f, 0.0011, &[m(1.0, 1.0, 0.5), m(1.5, 0.08, 0.1)])
                };
                one(emit, p, v * 1.3);
            }
            Clap | Palmas => {
                let (cut, q, decay, bursts) = match (self, s) {
                    (Clap, _) => (1250.0, 1.3, 0.14, 4),
                    (_, 0) => (2100.0, 1.1, 0.05, 1),
                    _ => (850.0, 0.8, 0.045, 1),
                };
                let mut n = noise(
                    1.0,
                    Pass::Band,
                    cut * rng.range(0.94, 1.06),
                    q,
                    0.0008,
                    decay,
                );
                n.bursts = bursts;
                n.gap = 0.0085;
                one(
                    emit,
                    Patch {
                        noise: n,
                        ..Patch::SILENT
                    },
                    v * if self == Clap { 0.8 } else { 0.55 },
                );
            }
            Hat | OpenHat => {
                let open = self == OpenHat || s == 1;
                let decay = if open { 0.32 } else { 0.035 + 0.02 * v };
                let ratios = [1.0, 1.342, 1.6, 1.83, 2.1, 2.48];
                let mut modes = [Mode::default(); 6];
                for (slot, r) in modes.iter_mut().zip(ratios) {
                    *slot = m(r, 0.12, decay * 1.2);
                }
                let p = Patch {
                    noise: noise(0.55, Pass::High, 7600.0, 0.8, 0.0004, decay),
                    ..body(3150.0, 0.0004, &modes)
                };
                one(emit, p, v * 0.45);
            }
            Acid => {
                let accent = s == 1 || v > 0.95;
                let p = Patch {
                    freq: f,
                    tone: Tone {
                        amp: 0.5,
                        wave: Wave::Saw,
                        cut: 260.0,
                        q: 7.0,
                        fenv: if accent { 11.0 } else { 6.0 },
                        fdecay: if accent { 0.18 } else { 0.1 },
                        attack: 0.002,
                        hold: (hit.dur * 0.7).max(0.04),
                        release: 0.04,
                        ..Tone::NONE
                    },
                    ..Patch::SILENT
                };
                one(emit, p, v * 0.7);
            }
            Sub => {
                let p = Patch {
                    freq: f,
                    tone: Tone {
                        amp: 0.9,
                        wave: Wave::Sine,
                        cut: 300.0,
                        attack: 0.004,
                        hold: (hit.dur * 0.85).max(0.05),
                        release: 0.05,
                        ..Tone::NONE
                    },
                    ..Patch::SILENT
                };
                one(emit, p, v * 0.75);
            }
            Stab | Pad => {
                let pad = self == Pad;
                for (i, hz) in chord.iter().enumerate() {
                    let p = Patch {
                        freq: *hz,
                        tone: Tone {
                            amp: 0.35,
                            wave: Wave::Saw,
                            detune: if pad { 9.0 } else { 14.0 },
                            cut: if pad { 700.0 } else { 900.0 },
                            q: if pad { 0.8 } else { 1.6 },
                            fenv: if pad { 1.6 } else { 4.0 },
                            fdecay: if pad { 1.5 } else { 0.07 },
                            attack: if pad { 0.9 } else { 0.003 },
                            hold: if pad { hit.dur * 0.9 } else { 0.04 },
                            release: if pad { 2.2 } else { 0.18 },
                            vib: if pad { 4.0 } else { 0.0 },
                            vib_rate: 0.3 + i as f32 * 0.07,
                            vowel: None,
                        },
                        ..Patch::SILENT
                    };
                    emit(Part {
                        patch: p,
                        delay: 0.0,
                        gain: v * if pad { 0.22 } else { 0.3 },
                    });
                }
            }
            Tapan => {
                let p = if s == 0 {
                    Patch {
                        mallet: 0.007,
                        strike_noise: 0.2,
                        ..membrane(f, 0.55, 1.1, 6)
                    }
                } else {
                    Patch {
                        noise: noise(0.5, Pass::Band, 3200.0, 1.4, 0.0005, 0.05),
                        ..body(f * 9.0, 0.0006, &[m(1.0, 0.4, 0.05), m(1.6, 0.2, 0.03)])
                    }
                };
                one(emit, p, v * if s == 0 { 1.1 } else { 0.6 });
            }
            Darbuka => {
                let p = match s {
                    0 => Patch {
                        mallet: 0.004,
                        strike_noise: 0.1,
                        ..membrane(f, 0.55, 1.2, 5)
                    },
                    _ => {
                        let hz = if s == 1 { f * 4.6 } else { f * 3.8 };
                        Patch {
                            noise: noise(0.4, Pass::Band, 4200.0, 1.0, 0.0004, 0.03),
                            strike_noise: 0.6,
                            gain: if s == 1 { 1.0 } else { 0.6 },
                            ..membrane(hz, 0.08, 0.4, 7)
                        }
                    }
                };
                one(emit, p, v * 0.8);
            }
            Tambura => {
                let p = string(f, 1.3, 0.9, 0.0, 0.1);
                if s == 1 {
                    // Tremolo picking across the step.
                    let n = 4;
                    for k in 0..n {
                        emit(Part {
                            patch: p,
                            delay: hit.dur * k as f32 / n as f32,
                            gain: v * (0.5 - 0.06 * k as f32),
                        });
                    }
                } else {
                    one(emit, p, v * 0.55);
                }
            }
            Gaida => {
                let p = Patch {
                    freq: f,
                    tone: Tone {
                        amp: 0.28,
                        wave: Wave::Square,
                        detune: 5.0,
                        cut: 1900.0,
                        q: 1.3,
                        fenv: 1.2,
                        fdecay: 0.3,
                        attack: 0.06,
                        hold: hit.dur,
                        release: 0.35,
                        vib: 6.0,
                        vib_rate: 5.2,
                        vowel: None,
                    },
                    ..Patch::SILENT
                };
                one(emit, p, v * 0.5);
            }
            Cajon => {
                let p = match s {
                    0 => Patch {
                        mallet: 0.006,
                        ..body(
                            f,
                            0.006,
                            &[m(1.0, 1.0, 0.28), m(1.72, 0.3, 0.12), m(2.6, 0.12, 0.06)],
                        )
                    },
                    _ => Patch {
                        noise: noise(
                            if s == 1 { 0.6 } else { 0.3 },
                            Pass::Band,
                            3000.0,
                            0.7,
                            0.001,
                            0.13,
                        ),
                        strike_noise: 0.8,
                        gain: if s == 1 { 1.0 } else { 0.45 },
                        ..body(f * 4.0, 0.0012, &[m(1.0, 0.5, 0.06), m(1.6, 0.3, 0.04)])
                    },
                };
                one(emit, p, v * 0.9);
            }
            Guitar => {
                match s {
                    // Rasgueado: fingers flicking across the strings, low to high or back.
                    0 | 1 => {
                        let down = s == 0;
                        let n = chord.len();
                        for i in 0..n {
                            let k = if down { i } else { n - 1 - i };
                            if let Some(hz) = chord.get(k) {
                                emit(Part {
                                    patch: string(*hz, 1.6, 0.8, 0.0, 0.13),
                                    delay: i as f32 * if down { 0.011 } else { 0.007 },
                                    gain: v * 0.22,
                                });
                            }
                        }
                    }
                    // Golpe: the hand on the top.
                    2 => one(
                        emit,
                        Patch {
                            strike_noise: 0.7,
                            ..body(180.0, 0.002, &[m(1.0, 1.0, 0.09), m(2.3, 0.4, 0.05)])
                        },
                        v * 0.5,
                    ),
                    _ => {
                        for (i, hz) in chord.iter().enumerate() {
                            emit(Part {
                                patch: string(*hz, 0.1, 0.6, 0.0, 0.13),
                                delay: i as f32 * 0.005,
                                gain: v * 0.18,
                            });
                        }
                    }
                }
            }
            Surdo => {
                let p = Patch {
                    mallet: 0.011,
                    strike_noise: 0.15,
                    ..membrane(f, 1.1, 1.3, 5)
                };
                one(emit, if s == 1 { p.damped(0.15) } else { p }, v * 1.1);
            }
            Caixa => {
                let p = Patch {
                    mallet: 0.0014,
                    noise: noise(0.7, Pass::Band, 3600.0, 0.6, 0.001, 0.16),
                    ..membrane(f, 0.14, 0.6, 6)
                };
                one(emit, p, v * if s == 1 { 0.3 } else { 0.6 });
            }
            TempleBell => {
                let p = bell(
                    f,
                    0.006,
                    7.0,
                    &[
                        (0.5, 0.6),
                        (1.0, 1.0),
                        (1.19, 0.4),
                        (1.5, 0.3),
                        (2.0, 0.45),
                        (2.51, 0.2),
                        (2.98, 0.14),
                        (4.0, 0.08),
                    ],
                );
                one(emit, p, v * 0.5);
            }
            Riff => {
                // No two picks alike: where the pick lands, how hard, a few
                // cents of tuning. That's what makes a second guitar a second take.
                // The tuning holds across a strike (one fretted note); where
                // and how hard each pick lands is drawn per pick.
                let cents = rng.range(-3.0, 3.0);
                let mut gtr = |hz: f32, t60: f32, bright: f32, pos: f32| Patch {
                    bus: 1,
                    ..string(
                        hz * (cents / 1200.0).exp2(),
                        t60,
                        (bright + rng.range(-0.06, 0.06)).clamp(0.0, 1.0),
                        0.0,
                        pos + rng.range(-0.02, 0.02),
                    )
                };
                let power = [1.0f32, 1.5, 2.0];
                match self.stroke_name(s) {
                    // Palm-muted chug: root and fifth, short and dark.
                    'c' => {
                        for (k, r) in power.iter().take(2).enumerate() {
                            emit(Part {
                                patch: gtr(f * r, 0.16 + 0.05 * v, 0.5, 0.12),
                                delay: k as f32 * 0.002,
                                gain: v * 0.42,
                            });
                        }
                    }
                    // Open power chord, let ring.
                    'o' => {
                        for (k, r) in power.iter().enumerate() {
                            emit(Part {
                                patch: gtr(f * r, 3.0, 0.8, 0.13),
                                delay: k as f32 * 0.006,
                                gain: v * 0.34,
                            });
                        }
                    }
                    // Tremolo picking: the chord (t) or the single note (m), picked fast across the step.
                    'l' => one(emit, gtr(f * 2.0, 2.2, 0.9, 0.15), v * 0.5),
                    // Pinch harmonic: the thumb kills the fundamental, the third harmonic squeals.
                    'p' => {
                        emit(Part {
                            patch: gtr(f * 3.0, 1.8, 1.0, 0.33),
                            delay: 0.0,
                            gain: v * 0.55,
                        });
                        emit(Part {
                            patch: gtr(f * 1.5, 0.8, 0.6, 0.2),
                            delay: 0.002,
                            gain: v * 0.18,
                        });
                    }
                    c => {
                        let picks = ((hit.dur / 0.042).round() as usize).clamp(2, 8);
                        let strings: &[f32] = if c == 'm' { &[2.0] } else { &power[..2] };
                        for k in 0..picks {
                            for (j, r) in strings.iter().enumerate() {
                                emit(Part {
                                    patch: gtr(f * r, 0.35, 0.75, 0.14),
                                    delay: hit.dur * k as f32 / picks as f32 + j as f32 * 0.001,
                                    gain: v * if k == 0 { 0.42 } else { 0.34 },
                                });
                            }
                        }
                    }
                }
            }
            Kit => {
                let p = match self.stroke_name(s) {
                    // Kick: a punchy pitch drop and the beater's click.
                    'k' => Patch {
                        glide: 2.6,
                        glide_time: 0.022,
                        mallet: 0.0007,
                        strike_noise: 0.5,
                        noise: noise(0.25, Pass::High, 3500.0, 0.7, 0.0002, 0.006),
                        gain: 1.5,
                        ..body(
                            56.0,
                            0.0007,
                            &[m(1.0, 1.0, 0.42), m(1.6, 0.12, 0.12), m(2.3, 0.05, 0.06)],
                        )
                    },
                    // Snare: the head's modes and the wires' crack.
                    's' | 'g' => Patch {
                        mallet: 0.0011,
                        strike_noise: 0.9,
                        noise: noise(1.1, Pass::Band, 4200.0, 0.55, 0.0005, 0.19),
                        gain: if s == 2 { 0.28 } else { 1.0 },
                        ..membrane(195.0, 0.2, 0.5, 6)
                    },
                    'h' | 'o' => {
                        let open = self.stroke_name(s) == 'o';
                        let decay = if open { 0.5 } else { 0.05 };
                        let ratios = [1.0, 1.342, 1.6, 1.83, 2.1, 2.48, 2.9, 3.3];
                        let mut modes = [Mode::default(); 8];
                        for (slot, r) in modes.iter_mut().zip(ratios) {
                            *slot = m(r, 0.1, decay * 1.3);
                        }
                        Patch {
                            noise: noise(1.0, Pass::High, 7800.0, 0.7, 0.0004, decay),
                            gain: 0.45,
                            ..body(3300.0, 0.0004, &modes)
                        }
                    }
                    // Ride: a bell ping over a long shimmer.
                    'r' => Patch {
                        noise: noise(0.3, Pass::High, 6500.0, 0.7, 0.001, 0.9),
                        gain: 0.38,
                        ..bell(
                            420.0,
                            0.0006,
                            3.5,
                            &[
                                (1.0, 0.5),
                                (2.13, 0.7),
                                (2.87, 0.6),
                                (3.94, 0.5),
                                (5.21, 0.4),
                                (6.33, 0.3),
                                (7.7, 0.25),
                                (8.9, 0.2),
                                (10.6, 0.15),
                                (12.1, 0.1),
                            ],
                        )
                    },
                    // Crash and china: a wash of dense high modes.
                    'c' | 'x' => {
                        let china = self.stroke_name(s) == 'x';
                        Patch {
                            noise: noise(
                                1.1,
                                if china { Pass::Band } else { Pass::High },
                                if china { 3200.0 } else { 4200.0 },
                                0.6,
                                0.002,
                                if china { 1.0 } else { 1.9 },
                            ),
                            strike_noise: 0.6,
                            gain: 0.5,
                            ..bell(
                                if china { 330.0 } else { 290.0 },
                                0.0008,
                                2.4,
                                &[
                                    (1.0, 0.3),
                                    (1.57, 0.35),
                                    (2.21, 0.4),
                                    (2.93, 0.4),
                                    (3.67, 0.35),
                                    (4.6, 0.3),
                                    (5.5, 0.28),
                                    (6.8, 0.25),
                                    (8.1, 0.2),
                                    (9.7, 0.15),
                                ],
                            )
                        }
                    }
                    // Tom.
                    _ => Patch {
                        glide: 1.15,
                        glide_time: 0.05,
                        mallet: 0.0015,
                        strike_noise: 0.3,
                        ..membrane(f.max(90.0) * 1.0, 0.55, 0.9, 6)
                    },
                };
                one(emit, p, v);
            }
            Harpsichord => {
                let t = if s == 1 { 0.15 } else { 1.5 };
                // The 8' and 4' choirs of strings, plucked by quills near the end.
                emit(Part {
                    patch: string(f, t, 1.0, 0.0, 0.07),
                    delay: 0.0,
                    gain: v * 0.36,
                });
                emit(Part {
                    patch: string(f * 2.0, t * 0.7, 1.0, 0.0, 0.06),
                    delay: 0.0015,
                    gain: v * 0.16,
                });
            }
            Organ | Choir => {
                let organ = self == Organ;
                for (i, hz) in chord.iter().enumerate() {
                    let tone = if organ {
                        Tone {
                            amp: 0.5,
                            wave: Wave::Organ,
                            cut: 7000.0,
                            q: 0.7,
                            fenv: 1.0,
                            attack: 0.025,
                            hold: hit.dur * 0.96,
                            release: 0.15,
                            vib: 4.0,
                            vib_rate: 6.3 + i as f32 * 0.1,
                            ..Tone::NONE
                        }
                    } else {
                        Tone {
                            amp: 0.45,
                            wave: Wave::Saw,
                            detune: 9.0,
                            cut: 3200.0,
                            q: 0.7,
                            fenv: 1.0,
                            attack: 0.45,
                            hold: hit.dur * 0.9,
                            release: 1.3,
                            vib: 9.0,
                            vib_rate: 4.6 + i as f32 * 0.23,
                            vowel: Some(if s == 1 { 3.0 } else { 0.0 }),
                            ..Tone::NONE
                        }
                    };
                    emit(Part {
                        patch: Patch {
                            freq: *hz,
                            tone,
                            ..Patch::SILENT
                        },
                        delay: 0.0,
                        gain: v * if organ { 0.2 } else { 0.24 },
                    });
                }
            }
            Reese | Lead | Flute => {
                let tone = match self {
                    Reese => Tone {
                        amp: 0.55,
                        wave: Wave::Saw,
                        detune: 24.0,
                        cut: 650.0,
                        q: 1.3,
                        fenv: 1.8,
                        fdecay: 0.25,
                        attack: 0.008,
                        hold: hit.dur * 0.95,
                        release: 0.08,
                        ..Tone::NONE
                    },
                    Lead => Tone {
                        amp: 0.4,
                        wave: Wave::Square,
                        detune: 7.0,
                        cut: 2600.0,
                        q: 2.0,
                        fenv: 2.4,
                        fdecay: 0.15,
                        attack: 0.004,
                        hold: hit.dur * 0.9,
                        release: 0.15,
                        vib: 14.0,
                        vib_rate: 5.6,
                        ..Tone::NONE
                    },
                    _ => Tone {
                        amp: 0.6,
                        wave: Wave::Sine,
                        cut: 4000.0,
                        attack: 0.06,
                        hold: hit.dur * 0.9,
                        release: 0.22,
                        vib: 11.0,
                        vib_rate: 5.0,
                        ..Tone::NONE
                    },
                };
                let mut p = Patch {
                    freq: f,
                    tone,
                    ..Patch::SILENT
                };
                if self == Flute {
                    p.noise = noise(0.04, Pass::Band, f * 2.0, 2.0, 0.04, hit.dur);
                }
                one(emit, p, v * 0.6);
            }
            Timpani => {
                let p = Patch {
                    mallet: 0.006,
                    glide: 1.015,
                    glide_time: 0.2,
                    ..body(
                        f,
                        0.006,
                        &[
                            m(1.0, 1.0, 2.6),
                            m(1.5, 0.6, 2.0),
                            m(1.98, 0.4, 1.6),
                            m(2.44, 0.25, 1.2),
                            m(2.94, 0.15, 0.9),
                        ],
                    )
                };
                one(emit, p, v * 0.9);
            }
            Bowl => {
                let p = body(
                    f,
                    0.02,
                    &[
                        m(1.0, 1.0, 16.0),
                        m(1.004, 0.7, 16.0),
                        m(2.71, 0.35, 7.0),
                        m(2.716, 0.3, 7.0),
                        m(5.15, 0.12, 3.0),
                        m(8.2, 0.05, 1.5),
                    ],
                );
                one(emit, p, v * 0.45);
            }
        }
    }
}
