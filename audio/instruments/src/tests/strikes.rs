//! What a stroke of each of wheels' instruments asks the band to sound.

use super::{all_finite, loudest};
use crate::SR;
use crate::modelled::{Hit, Part, Strike};
use crate::synth::{Patch, Voice};
use seed::Rng;
use wheel::Instrument;

fn parts(model: Instrument, hit: Hit, chord: &[f32], seed: u64) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut rng = Rng::new(seed);
    model.strike(hit, chord, &mut rng, &mut |part| parts.push(part));
    parts
}

/// Everything in a patch that is a number.
fn numbers(p: &Patch) -> Vec<f32> {
    let mut all = vec![
        p.freq,
        p.mallet,
        p.strike_noise,
        p.glide,
        p.glide_time,
        p.rattle,
        p.gain,
    ];
    for m in p.modes {
        all.extend([m.ratio, m.amp, m.t60]);
    }
    let (n, s, t) = (p.noise, p.string, p.tone);
    all.extend([n.amp, n.attack, n.decay, n.cut, n.q, n.gap, n.grain]);
    all.extend([s.amp, s.t60, s.bright, s.buzz, s.pos]);
    all.extend([
        t.amp, t.detune, t.cut, t.q, t.fenv, t.fdecay, t.attack, t.hold, t.release,
    ]);
    all.extend([t.vib, t.vib_rate, t.vowel.unwrap_or(0.0)]);
    all
}

/// Every stroke of every instrument, soft and hard, short and long, alone
/// and over a chord: the rack's voices ask for nothing here (they play on
/// the rack), every other for at least one sound, each a finite patch that
/// starts no earlier than the stroke.
#[test]
fn every_stroke_of_every_instrument_asks_for_sounds_the_band_can_play() {
    let chords: [&[f32]; 3] = [&[], &[220.0], &[110.0, 138.6, 164.8, 220.0, 277.2]];
    let mut voice = Voice::new(SR, 1);
    let mut out = vec![0.0f32; 600];
    for model in Instrument::ALL {
        let strokes = model.stroke_count() as u8;
        assert!(
            model.base_hz() > 0.0 && model.base_hz().is_finite(),
            "{model:?}"
        );
        let mut heard = 0.0f32;
        for stroke in (0..strokes).chain([strokes, u8::MAX]) {
            assert!(
                model.choke(stroke) <= 2,
                "{model:?} has no such choke group"
            );
            for (k, chord) in chords.iter().enumerate() {
                for (vel, dur) in [(0.0, 0.0), (0.05, 0.02), (0.7, 0.25), (1.2, 4.0)] {
                    let hz = if model.pitched() {
                        110.0 * (1 + k) as f32
                    } else {
                        model.base_hz()
                    };
                    let hit = Hit {
                        stroke,
                        vel,
                        hz,
                        dur,
                    };
                    let asked = parts(model, hit, chord, 5);
                    if model.voice().is_some() {
                        assert!(asked.is_empty(), "{model:?} plays on the rack");
                        continue;
                    }
                    assert!(
                        !asked.is_empty() || chord.is_empty(),
                        "{model:?} stroke {stroke} is nothing"
                    );
                    assert!(
                        asked.len() <= 64,
                        "{model:?} asks for {} sounds",
                        asked.len()
                    );
                    for part in &asked {
                        let what = format!("{model:?} stroke {stroke} at {vel} for {dur} s");
                        all_finite(&numbers(&part.patch), &what);
                        assert!(part.patch.freq > 0.0, "{what}: {} Hz", part.patch.freq);
                        assert!(
                            part.delay >= 0.0 && part.delay <= dur.max(0.1),
                            "{what}: {} s late",
                            part.delay
                        );
                        assert!(
                            part.gain >= 0.0 && part.gain <= 3.0,
                            "{what}: gain {}",
                            part.gain
                        );
                        assert!(part.patch.bus <= 1);
                        // And it plays.
                        voice.start(part.patch, 0, part.gain, (1.0, 1.0), 0.0, 0);
                        out.fill(0.0);
                        voice.render_mono(&mut out);
                        all_finite(&out, &what);
                        heard = heard.max(loudest(&out));
                    }
                }
            }
        }
        assert_eq!(
            heard > 1e-3,
            model.voice().is_none(),
            "{model:?} peaks at {heard}"
        );
    }
}

/// A stroke is its seed's: the same again, and for the few instruments
/// with a human hand in them, another with another seed.
#[test]
fn a_stroke_repeats_for_its_seed() {
    let mut human = 0;
    for model in Instrument::ALL {
        let hz = if model.pitched() {
            196.0
        } else {
            model.base_hz()
        };
        let mut differs = false;
        for stroke in 0..model.stroke_count() as u8 {
            let hit = Hit {
                stroke,
                vel: 0.8,
                hz,
                dur: 0.3,
            };
            let patches = |seed: u64| -> Vec<(Patch, f32, f32)> {
                let asked = parts(model, hit, &[hz, hz * 1.5], seed);
                asked.iter().map(|p| (p.patch, p.delay, p.gain)).collect()
            };
            assert_eq!(patches(1), patches(1), "{model:?}");
            differs |= patches(1) != patches(2);
        }
        human += usize::from(differs);
    }
    assert!(human >= 3, "{human} instruments vary from stroke to stroke");
}

/// What the docs of a stroke say of it: harder is louder, a pitched
/// instrument sounds the pitch it is given, a chordal one its chord.
#[test]
fn a_stroke_follows_its_hit() {
    for model in Instrument::ALL {
        if model.voice().is_some() {
            continue;
        }
        let hz = if model.pitched() {
            196.0
        } else {
            model.base_hz()
        };
        let at = |vel: f32, hz: f32, chord: &[f32]| {
            parts(
                model,
                Hit {
                    stroke: 0,
                    vel,
                    hz,
                    dur: 0.3,
                },
                chord,
                9,
            )
        };
        let gain = |asked: &[Part]| asked.iter().map(|p| p.gain * p.patch.gain).sum::<f32>();
        let (soft, hard) = (at(0.2, hz, &[hz]), at(1.0, hz, &[hz]));
        assert!(
            gain(&hard) > 2.0 * gain(&soft),
            "{model:?}: {} soft, {} hard",
            gain(&soft),
            gain(&hard)
        );
        if !model.pitched() {
            continue;
        }
        let nearest = |asked: &[Part], want: f32| {
            let off = |p: &Part| (p.patch.freq / want).log2().abs();
            asked.iter().map(off).fold(f32::MAX, f32::min) * 12.0
        };
        if model.chordal() {
            // Every tone of the chord is sounded, within a detuned twin's width.
            let chord = [130.8, 164.8, 196.0];
            let asked = at(0.8, 130.8, &chord);
            for tone in chord {
                assert!(
                    nearest(&asked, tone) < 0.3,
                    "{model:?} leaves {tone} Hz out of its chord"
                );
            }
        } else {
            for want in [98.0, 196.0, 523.3] {
                let asked = at(0.8, want, &[want]);
                let semis = nearest(&asked, want);
                assert!(
                    semis < 0.3,
                    "{model:?} given {want} Hz is {semis} semitones off"
                );
            }
        }
    }
}

/// The choke groups, by the docs' own examples: hi-hats (the closed
/// chokes the open), one voice at a time for a string or a mono synth,
/// none for a drum that rings.
#[test]
fn the_choke_groups_are_the_ones_the_docs_name() {
    use Instrument as M;
    for hat in [M::Hat, M::OpenHat] {
        assert_eq!((hat.choke(0), hat.choke(1)), (1, 1), "{hat:?}");
    }
    let kit = |name: char| M::Kit.stroke_of(name).map(|s| M::Kit.choke(s));
    assert_eq!(
        (kit('h'), kit('o'), kit('k'), kit('s')),
        (Some(1), Some(1), Some(0), Some(0))
    );
    for one in [M::Lead, M::Flute, M::Bass, M::Sitar, M::Acid, M::Riff] {
        assert_eq!(one.choke(0), 2, "{one:?}");
    }
    for rings in [M::Conga, M::Gong, M::Marimba, M::Pad, M::Guitar, M::Tabla] {
        assert_eq!(rings.choke(0), 0, "{rings:?}");
    }
    // A drum's head has a pitch of its own; a kick's is far under a clave's.
    assert!(M::Kick.base_hz() < 80.0 && M::Clave.base_hz() > 1500.0);
    assert!(M::Bongo.base_hz() > M::Conga.base_hz());
}
