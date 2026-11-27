//! The instrument library: every patch a grammar's `voice` line can name,
//! and the drum words its kits speak.

use super::Vibrato;
use super::adsr;
use super::drum::{Hit, hit};
use super::fm::{Fm, Op, op};
use super::wavetable::Wave;
use dsp::{GuitarPatch, Voicing};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Patch {
    Fm(Fm),
    Wave(Wave),
    /// Plays drum words (any kit's).
    Kit,
    /// audio/dsp's guitar chain: strings, maybe through an amp.
    Str(GuitarPatch),
}

/// Every patch [`get`] knows, in the order a voice line steps through them.
pub const NAMES: &[&str] = &[
    "guitar",
    "thall",
    "eight string",
    "lead",
    "clean",
    "bassgtr",
    "harpsichord",
    "darkpad",
    "horn",
    "epiano",
    "harmonica",
    "sitar",
    "tanpura",
    "marimba",
    "vibes",
    "bell",
    "saron",
    "bonang",
    "gong",
    "oud",
    "bass",
    "upright",
    "brass",
    "pluck",
    "kanun",
    "organ",
    "choir",
    "chant",
    "reed",
    "fiddle",
    "strings",
    "bansuri",
    "ney",
    "pad",
    "glass",
    "sub",
    "subbass",
    "acid",
    "kit",
    "tabla",
    "darbuka",
    "bodhran",
    "kendhang",
];

const fn fm(ops: [Op; 4], route: ([u8; 4], u8), feedback: f32, gain: f32) -> Fm {
    Fm {
        ops,
        mods: route.0,
        carriers: route.1,
        feedback,
        vibrato: Vibrato {
            rate: 0.0,
            depth: 0.0,
            delay: 0.0,
        },
        glide: 0.0,
        scoop: 0.0,
        gain,
    }
}

const fn beat(mut o: Op, hz: f32) -> Op {
    o.hz = hz;
    o
}

const fn wave(set: u8, amp: super::Adsr, gain: f32) -> Wave {
    Wave {
        set,
        morph: (0.5, 0.5, 0.5),
        lfo: (0.0, 0.0),
        amp,
        cutoff: (30.0, 0.0, 0.1),
        q: 0.9,
        breath: 0.0,
        vibrato: Vibrato {
            rate: 0.0,
            depth: 0.0,
            delay: 0.0,
        },
        detune: 0.0,
        glide: 0.0,
        scoop: 0.0,
        gain,
    }
}

/// A single-take string patch through `voicing` (none: clean); each note
/// rings its own length, as the grammar holds it.
const fn strung(voicing: Option<Voicing>, gain: f32) -> GuitarPatch {
    GuitarPatch {
        voicing,
        palm: 0.0,
        double: 0.0,
        strum: 0.003,
        choke: false,
        gain,
        ..GuitarPatch::RHYTHM
    }
}

const fn vib(rate: f32, depth: f32, delay: f32) -> Vibrato {
    Vibrato { rate, depth, delay }
}

pub fn get(name: &str) -> Option<Patch> {
    let p = match name {
        // Rhythm guitars: tight and bright.
        "guitar" => Patch::Str(GuitarPatch {
            bright: 0.55,
            ring: 3.0,
            palm: 0.2,
            ..strung(Some(Voicing::RHYTHM), 0.9)
        }),
        // Thall: an 8-string's low end kept through the amp.
        "thall" => Patch::Str(GuitarPatch {
            bright: 0.42,
            ring: 3.5,
            palm: 0.22,
            ..strung(Some(Voicing::HEAVY), 1.0)
        }),
        // An 8-string, tight and huge: each track is two takes, and a new
        // stroke stops the last, so a chug ends where it is written.
        "eight string" => Patch::Str(GuitarPatch {
            bright: 0.55,
            ring: 3.5,
            palm: 0.22,
            double: 4.0,
            late: 0.003,
            width: 0.5,
            choke: true,
            ..strung(Some(Voicing::LOW), 1.0)
        }),
        "lead" => Patch::Str(GuitarPatch {
            bright: 0.72,
            ring: 6.0,
            vibrato: (5.5, 0.35),
            glide: 0.05,
            ..strung(Some(Voicing::LEAD), 0.8)
        }),
        // Two clean takes, a few cents apart.
        "clean" => Patch::Str(GuitarPatch {
            bright: 0.6,
            ring: 3.0,
            double: 9.0,
            vibrato: (5.0, 0.15),
            glide: 0.04,
            ..strung(None, 0.7)
        }),
        // A bass straight into the desk: an amp's low cut would take its
        // fundamental, the doom's floor.
        "bassgtr" => Patch::Str(GuitarPatch {
            bright: 0.15,
            ring: 2.2,
            palm: 0.15,
            ..strung(None, 2.6)
        }),
        "harpsichord" => Patch::Str(GuitarPatch {
            bright: 0.97,
            ring: 1.6,
            octave: 0.45,
            strum: 0.0,
            ..strung(None, 0.55)
        }),
        "darkpad" => Patch::Wave(Wave {
            morph: (0.1, 0.45, 5.0),
            lfo: (0.05, 0.3),
            cutoff: (3.0, 0.0, 0.1),
            detune: 14.0,
            ..wave(5, adsr(1.0, 1.5, 0.85, 3.0), 0.24)
        }),
        "horn" => Patch::Fm(Fm {
            vibrato: vib(4.8, 0.1, 0.5),
            scoop: 0.4,
            ..fm(
                [
                    op(1.0, 0.8, adsr(0.09, 0.4, 0.8, 0.3)),
                    op(1.0, 1.6, adsr(0.12, 0.5, 0.55, 0.3)),
                    beat(op(1.0, 0.4, adsr(0.1, 0.4, 0.8, 0.3)), 0.6),
                    op(2.0, 0.5, adsr(0.15, 0.5, 0.4, 0.3)),
                ],
                Fm::PAIRS,
                0.0,
                0.3,
            )
        }),
        "epiano" => Patch::Fm(fm(
            [
                op(1.0, 0.8, adsr(0.002, 2.6, 0.18, 0.45)),
                op(1.0, 1.5, adsr(0.001, 0.7, 0.15, 0.4)),
                beat(op(1.0, 0.35, adsr(0.002, 1.8, 0.1, 0.4)), 0.7),
                op(14.0, 0.9, adsr(0.001, 0.07, 0.0, 0.05)),
            ],
            Fm::PAIRS,
            0.0,
            0.5,
        )),
        "harmonica" => Patch::Fm(Fm {
            vibrato: vib(5.4, 0.22, 0.45),
            glide: 0.04,
            scoop: 1.2,
            ..fm(
                [
                    op(1.0, 0.9, adsr(0.035, 0.3, 0.8, 0.14)),
                    op(1.0, 2.1, adsr(0.03, 0.4, 0.75, 0.15)),
                    op(3.0, 0.7, adsr(0.02, 0.3, 0.5, 0.1)),
                    op(2.0, 0.5, adsr(0.02, 0.5, 0.6, 0.1)),
                ],
                Fm::STACK,
                0.45,
                0.32,
            )
        }),
        "sitar" => Patch::Fm(Fm {
            glide: 0.12,
            ..fm(
                [
                    op(1.0, 0.85, adsr(0.001, 3.2, 0.0, 0.7)),
                    op(1.0, 1.1, adsr(0.001, 1.6, 0.2, 0.5)),
                    op(3.01, 1.6, adsr(0.002, 0.9, 0.3, 0.4)),
                    op(7.0, 1.4, adsr(0.06, 1.2, 0.2, 0.4)),
                ],
                Fm::TREE,
                0.3,
                0.38,
            )
        }),
        "tanpura" => Patch::Fm(fm(
            [
                op(1.0, 0.8, adsr(0.01, 5.5, 0.0, 2.5)),
                op(1.0, 0.7, adsr(0.01, 3.0, 0.1, 2.0)),
                op(2.0, 1.2, adsr(0.3, 3.0, 0.3, 2.0)),
                op(9.0, 1.6, adsr(0.45, 3.5, 0.2, 2.0)),
            ],
            Fm::TREE,
            0.25,
            0.22,
        )),
        "marimba" => Patch::Fm(fm(
            [
                op(1.0, 0.9, adsr(0.001, 0.7, 0.0, 0.3)),
                op(4.0, 1.1, adsr(0.001, 0.05, 0.0, 0.05)),
                op(3.93, 0.12, adsr(0.001, 0.25, 0.0, 0.1)),
                op(10.0, 0.4, adsr(0.001, 0.03, 0.0, 0.03)),
            ],
            Fm::PAIRS,
            0.0,
            0.5,
        )),
        "vibes" => Patch::Fm(Fm {
            vibrato: vib(4.5, 0.06, 0.1),
            ..fm(
                [
                    op(1.0, 0.8, adsr(0.001, 3.2, 0.0, 1.0)),
                    op(1.0, 0.45, adsr(0.001, 0.8, 0.0, 0.5)),
                    op(4.0, 0.18, adsr(0.001, 1.0, 0.0, 0.4)),
                    op(10.0, 0.05, adsr(0.001, 0.2, 0.0, 0.1)),
                ],
                Fm::BELLS,
                0.0,
                0.42,
            )
        }),
        "bell" => Patch::Fm(fm(
            [
                op(1.0, 0.7, adsr(0.001, 4.0, 0.0, 2.5)),
                op(3.5, 2.0, adsr(0.001, 2.0, 0.0, 2.0)),
                op(2.76, 0.3, adsr(0.001, 3.0, 0.0, 2.0)),
                op(5.4, 0.15, adsr(0.001, 1.2, 0.0, 1.0)),
            ],
            Fm::BELLS,
            0.0,
            0.3,
        )),
        "saron" => Patch::Fm(fm(
            [
                op(1.0, 0.8, adsr(0.001, 2.4, 0.0, 1.2)),
                op(2.76, 1.0, adsr(0.001, 0.15, 0.0, 0.1)),
                beat(op(1.0, 0.7, adsr(0.001, 2.6, 0.0, 1.2)), 2.8),
                op(5.4, 0.2, adsr(0.001, 0.5, 0.0, 0.3)),
            ],
            Fm::BELLS,
            0.0,
            0.32,
        )),
        "bonang" => Patch::Fm(fm(
            [
                op(1.0, 0.8, adsr(0.001, 1.3, 0.0, 0.6)),
                op(1.5, 0.6, adsr(0.001, 0.2, 0.0, 0.1)),
                beat(op(2.0, 0.45, adsr(0.001, 1.0, 0.0, 0.5)), 1.5),
                op(3.0, 0.25, adsr(0.001, 0.6, 0.0, 0.3)),
            ],
            Fm::BELLS,
            0.0,
            0.32,
        )),
        "gong" => Patch::Fm(fm(
            [
                op(1.0, 0.8, adsr(0.01, 9.0, 0.0, 5.0)),
                op(1.41, 1.4, adsr(0.4, 4.0, 0.3, 3.0)),
                beat(op(1.0, 0.7, adsr(0.01, 8.0, 0.0, 5.0)), 1.2),
                op(2.3, 0.2, adsr(0.01, 3.0, 0.0, 2.0)),
            ],
            Fm::BELLS,
            0.0,
            0.5,
        )),
        "oud" => Patch::Fm(Fm {
            glide: 0.06,
            ..fm(
                [
                    op(1.0, 0.9, adsr(0.001, 1.3, 0.0, 0.25)),
                    op(2.0, 1.5, adsr(0.001, 0.3, 0.1, 0.2)),
                    op(1.0, 0.5, adsr(0.001, 0.6, 0.1, 0.2)),
                    op(5.0, 0.8, adsr(0.001, 0.08, 0.0, 0.05)),
                ],
                Fm::TREE,
                0.2,
                0.45,
            )
        }),
        "bass" => Patch::Fm(fm(
            [
                op(1.0, 0.9, adsr(0.002, 0.9, 0.5, 0.12)),
                op(1.0, 1.7, adsr(0.001, 0.25, 0.3, 0.1)),
                op(0.5, 0.4, adsr(0.001, 0.5, 0.2, 0.1)),
                op(3.0, 0.3, adsr(0.001, 0.05, 0.0, 0.05)),
            ],
            Fm::STACK,
            0.1,
            0.5,
        )),
        "upright" => Patch::Fm(fm(
            [
                op(1.0, 0.9, adsr(0.002, 1.5, 0.0, 0.15)),
                op(1.0, 1.0, adsr(0.001, 0.15, 0.05, 0.1)),
                op(2.0, 0.15, adsr(0.002, 0.8, 0.0, 0.1)),
                op(3.0, 0.4, adsr(0.001, 0.04, 0.0, 0.03)),
            ],
            Fm::PAIRS,
            0.0,
            0.62,
        )),
        "brass" => Patch::Fm(Fm {
            vibrato: vib(5.0, 0.12, 0.4),
            scoop: 0.6,
            ..fm(
                [
                    op(1.0, 0.85, adsr(0.05, 0.3, 0.75, 0.15)),
                    beat(op(1.0, 2.6, adsr(0.07, 0.35, 0.6, 0.15)), 0.4),
                    op(1.0, 0.0, adsr(0.01, 0.1, 0.0, 0.1)),
                    op(1.0, 0.0, adsr(0.01, 0.1, 0.0, 0.1)),
                ],
                Fm::STACK,
                0.0,
                0.3,
            )
        }),
        "pluck" => Patch::Fm(fm(
            [
                op(1.0, 0.8, adsr(0.001, 1.6, 0.0, 0.3)),
                op(3.0, 1.2, adsr(0.001, 0.22, 0.0, 0.1)),
                beat(op(1.0, 0.55, adsr(0.001, 1.4, 0.0, 0.3)), 1.4),
                op(3.0, 0.8, adsr(0.001, 0.18, 0.0, 0.1)),
            ],
            Fm::PAIRS,
            0.0,
            0.38,
        )),
        "kanun" => Patch::Fm(fm(
            [
                op(1.0, 0.8, adsr(0.001, 2.0, 0.0, 0.5)),
                op(4.0, 0.9, adsr(0.001, 0.12, 0.0, 0.1)),
                beat(op(2.0, 0.25, adsr(0.001, 1.2, 0.0, 0.4)), 0.9),
                op(6.0, 0.6, adsr(0.001, 0.1, 0.0, 0.1)),
            ],
            Fm::PAIRS,
            0.0,
            0.36,
        )),
        "organ" => Patch::Wave(Wave {
            morph: (0.55, 0.6, 0.3),
            breath: 0.01,
            detune: 1.2,
            ..wave(0, adsr(0.025, 0.1, 1.0, 0.18), 0.2)
        }),
        "choir" => Patch::Wave(Wave {
            morph: (0.0, 0.3, 2.5),
            lfo: (0.13, 0.08),
            vibrato: vib(5.0, 0.13, 0.6),
            detune: 9.0,
            breath: 0.03,
            ..wave(1, adsr(0.3, 0.6, 0.85, 0.9), 0.3)
        }),
        "chant" => Patch::Wave(Wave {
            morph: (0.1, 0.45, 1.5),
            lfo: (0.09, 0.12),
            vibrato: vib(4.6, 0.08, 0.8),
            detune: 6.0,
            breath: 0.02,
            glide: 0.09,
            ..wave(1, adsr(0.18, 0.5, 0.9, 0.7), 0.36)
        }),
        "reed" => Patch::Wave(Wave {
            morph: (0.35, 0.6, 0.4),
            detune: 5.0,
            ..wave(2, adsr(0.04, 0.25, 0.9, 0.2), 0.22)
        }),
        "fiddle" => Patch::Wave(Wave {
            morph: (0.25, 0.7, 0.25),
            cutoff: (7.0, 6.0, 0.15),
            vibrato: vib(5.8, 0.17, 0.22),
            breath: 0.012,
            glide: 0.03,
            scoop: 0.35,
            ..wave(3, adsr(0.035, 0.3, 0.85, 0.12), 0.3)
        }),
        "strings" => Patch::Wave(Wave {
            morph: (0.15, 0.3, 1.0),
            cutoff: (5.0, 0.0, 0.1),
            vibrato: vib(5.0, 0.08, 0.5),
            detune: 11.0,
            ..wave(3, adsr(0.45, 0.6, 0.9, 1.1), 0.2)
        }),
        "bansuri" => Patch::Wave(Wave {
            morph: (0.15, 0.6, 0.3),
            breath: 0.07,
            vibrato: vib(5.0, 0.15, 0.35),
            glide: 0.07,
            scoop: 0.5,
            ..wave(4, adsr(0.06, 0.3, 0.85, 0.22), 0.42)
        }),
        "ney" => Patch::Wave(Wave {
            morph: (0.3, 0.5, 0.5),
            breath: 0.14,
            vibrato: vib(4.4, 0.2, 0.4),
            glide: 0.1,
            scoop: 0.8,
            ..wave(4, adsr(0.12, 0.4, 0.85, 0.3), 0.4)
        }),
        "pad" => Patch::Wave(Wave {
            morph: (0.2, 0.6, 4.0),
            lfo: (0.07, 0.35),
            cutoff: (6.0, 0.0, 0.1),
            detune: 12.0,
            ..wave(5, adsr(1.4, 1.0, 0.8, 2.8), 0.2)
        }),
        "glass" => Patch::Wave(Wave {
            morph: (0.8, 0.4, 1.5),
            lfo: (0.2, 0.15),
            detune: 7.0,
            ..wave(5, adsr(0.004, 2.6, 0.15, 2.2), 0.26)
        }),
        "sub" => Patch::Wave(Wave {
            morph: (0.0, 0.0, 1.0),
            ..wave(4, adsr(0.01, 0.2, 0.9, 0.2), 0.5)
        }),
        "subbass" => Patch::Wave(Wave {
            morph: (0.8, 0.8, 1.0),
            ..wave(7, adsr(0.01, 0.2, 0.9, 0.2), 0.5)
        }),
        "acid" => Patch::Wave(Wave {
            morph: (0.0, 0.2, 0.3),
            cutoff: (1.6, 9.0, 0.18),
            q: 0.18,
            glide: 0.05,
            ..wave(6, adsr(0.002, 0.3, 0.6, 0.08), 0.28)
        }),
        "kit" | "tabla" | "darbuka" | "bodhran" | "kendhang" => Patch::Kit,
        _ => return None,
    };
    Some(p)
}

/// Every drum word, in id order (a drum stroke is its place).
pub const WORDS: &[&str] = &wheel::KIT_WORDS;

const fn noise(mut h: Hit, level: f32, hz: f32, q: f32, decay: f32) -> Hit {
    h.noise = level;
    h.noise_hz = hz;
    h.noise_q = q;
    h.noise_decay = decay;
    h
}

const fn sweep(mut h: Hit, from: f32, t: f32) -> Hit {
    h.sweep = from;
    h.sweep_t = t;
    h
}

const fn ring(mut h: Hit, ratio: f32, index: f32) -> Hit {
    h.fm_ratio = ratio;
    h.fm_index = index;
    h
}

const fn tuned(mut h: Hit) -> Hit {
    h.tuned = true;
    h
}

const fn bend(mut h: Hit, semis: f32) -> Hit {
    h.bend = semis;
    h
}

const NONE: Hit = hit(1.0, 0.001, 0.0);

/// The one or two hits a word sounds.
pub fn word(id: u8) -> [Hit; 2] {
    let ge = bend(sweep(hit(92.0, 0.75, 1.0), 1.25, 0.012), 5.0);
    let na = noise(
        ring(tuned(hit(1.0, 0.35, 0.7)), 2.0, 0.6),
        0.2,
        4000.0,
        1.0,
        0.01,
    );
    let tin = ring(tuned(hit(1.0, 0.65, 0.7)), 1.0, 0.3);
    let ti = noise(
        ring(hit(780.0, 0.05, 0.3), 2.3, 1.0),
        0.3,
        2500.0,
        1.0,
        0.03,
    );
    let one = |h: Hit| [h, NONE];
    match WORDS.get(usize::from(id)).copied().unwrap_or("") {
        "k" => [
            sweep(hit(54.0, 0.3, 1.2), 4.0, 0.022),
            noise(
                ring(hit(1800.0, 0.006, 0.25), 1.5, 2.0),
                0.3,
                4500.0,
                1.0,
                0.004,
            ),
        ],
        "s" => [
            ring(sweep(hit(195.0, 0.1, 0.6), 1.3, 0.01), 1.7, 0.8),
            noise(hit(330.0, 0.05, 0.2), 0.95, 4200.0, 0.5, 0.17),
        ],
        "g" => [
            ring(hit(195.0, 0.05, 0.18), 1.7, 0.6),
            noise(hit(330.0, 0.03, 0.05), 0.3, 4200.0, 0.5, 0.06),
        ],
        "h" => one(noise(
            ring(hit(6100.0, 0.025, 0.12), 1.48, 6.0),
            0.35,
            10000.0,
            0.5,
            0.03,
        )),
        "o" => one(noise(
            ring(hit(6100.0, 0.25, 0.1), 1.48, 6.0),
            0.35,
            9500.0,
            0.5,
            0.3,
        )),
        "cr" => one(noise(
            ring(hit(520.0, 1.6, 0.18), 2.73, 8.0),
            0.5,
            7000.0,
            0.4,
            1.4,
        )),
        "ch" => one(noise(
            ring(hit(610.0, 1.0, 0.22), 3.31, 10.0),
            0.55,
            5000.0,
            0.5,
            0.9,
        )),
        "t1" => one(noise(
            sweep(hit(165.0, 0.35, 0.9), 1.4, 0.03),
            0.1,
            2500.0,
            1.0,
            0.02,
        )),
        "t2" => one(noise(
            sweep(hit(120.0, 0.4, 0.9), 1.4, 0.03),
            0.1,
            2200.0,
            1.0,
            0.02,
        )),
        "t3" => one(noise(
            sweep(hit(85.0, 0.5, 1.0), 1.4, 0.03),
            0.1,
            2000.0,
            1.0,
            0.02,
        )),
        "boom" => one(bend(sweep(hit(46.0, 1.4, 1.15), 2.6, 0.04), -2.0)),
        "ak" => [
            ring(sweep(hit(64.0, 0.2, 1.1), 2.5, 0.02), 1.5, 0.5),
            noise(hit(1.0, 0.001, 0.0), 0.6, 3500.0, 1.0, 0.008),
        ],
        "as" => [
            // The break's snare: its wires crack above the 808.
            ring(sweep(hit(232.0, 0.13, 0.55), 1.2, 0.01), 1.6, 0.7),
            noise(hit(1.0, 0.001, 0.0), 1.4, 4500.0, 0.6, 0.2),
        ],
        "ag" => [
            ring(hit(232.0, 0.06, 0.2), 1.6, 0.5),
            noise(hit(1.0, 0.001, 0.0), 0.6, 4500.0, 0.7, 0.08),
        ],
        "ar" => one(noise(
            ring(hit(450.0, 0.5, 0.14), 2.4, 5.0),
            0.22,
            9000.0,
            0.6,
            0.3,
        )),
        "timp" => one(ring(sweep(tuned(hit(0.5, 1.3, 1.0)), 1.05, 0.03), 1.5, 0.4)),
        "war" => one(noise(
            sweep(hit(72.0, 0.6, 1.1), 1.3, 0.03),
            0.2,
            900.0,
            1.0,
            0.05,
        )),
        "b" => one(noise(hit(1.0, 0.001, 0.0), 0.5, 4800.0, 1.4, 0.22)),
        "c" => one(ring(hit(1700.0, 0.03, 0.5), 1.6, 2.0)),
        "rd" => one(noise(
            ring(hit(420.0, 0.9, 0.22), 2.42, 4.0),
            0.12,
            8000.0,
            0.7,
            0.5,
        )),
        "cl" => one(noise(hit(1.0, 0.001, 0.0), 0.9, 1500.0, 0.8, 0.09)),
        "sh" => one(noise(hit(1.0, 0.001, 0.0), 0.35, 7000.0, 0.6, 0.06)),
        "dha" => [na, ge],
        "dhin" => [tin, ge],
        "na" => one(na),
        "tin" => one(tin),
        "ta" => one(noise(
            ring(tuned(hit(1.0, 0.25, 0.7)), 3.0, 0.8),
            0.25,
            4500.0,
            1.0,
            0.01,
        )),
        "tun" => one(ring(tuned(hit(1.0, 0.9, 0.8)), 1.0, 0.15)),
        "ge" => one(ge),
        "ke" => one(noise(hit(120.0, 0.06, 0.7), 0.2, 800.0, 1.0, 0.03)),
        "dhi" => [ti, ge],
        "ti" | "te" => one(ti),
        "re" => one(noise(
            ring(hit(900.0, 0.04, 0.25), 2.1, 0.8),
            0.35,
            3000.0,
            1.0,
            0.025,
        )),
        "dum" => one(sweep(hit(84.0, 0.32, 1.0), 1.6, 0.02)),
        "tek" => one(noise(
            ring(hit(700.0, 0.05, 0.4), 1.5, 1.2),
            0.5,
            5000.0,
            1.0,
            0.03,
        )),
        "ka" => one(noise(hit(500.0, 0.04, 0.3), 0.4, 3000.0, 1.0, 0.04)),
        "sl" => one(noise(hit(300.0, 0.06, 0.3), 0.8, 2200.0, 0.6, 0.06)),
        "bom" => one(noise(
            sweep(hit(68.0, 0.36, 1.0), 1.4, 0.02),
            0.1,
            600.0,
            1.0,
            0.04,
        )),
        "tap" => one(noise(hit(160.0, 0.1, 0.5), 0.2, 1200.0, 1.0, 0.03)),
        "rim" => one(noise(hit(900.0, 0.03, 0.3), 0.3, 3000.0, 1.0, 0.02)),
        "dhe" => one(bend(sweep(hit(80.0, 0.25, 1.0), 1.5, 0.05), -3.0)),
        "tak" => one(noise(hit(600.0, 0.03, 0.3), 0.6, 3500.0, 1.0, 0.03)),
        "dung" => one(bend(hit(140.0, 0.35, 0.8), 3.0)),
        "ket" => one(noise(hit(300.0, 0.06, 0.5), 0.2, 2000.0, 1.0, 0.03)),
        _ => [NONE, NONE],
    }
}
