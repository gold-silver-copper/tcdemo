//! The list: names, kinds, strokes, drums and trims.

use crate::rack::patch;
use crate::storm::Hit;
use crate::{Instrument, KETTLE, Kind, Sound, TOMS, TRIMS, drum, kit_drum, kit_word, word};
use std::collections::BTreeSet;
use wheel::{KIT_NAMES, KIT_WORDS};

#[test]
fn every_instrument_has_one_name_and_is_found_by_it() {
    let all = Instrument::all();
    let names: BTreeSet<&str> = all.iter().map(|i| i.name()).collect();
    assert_eq!(names.len(), all.len(), "two instruments share a name");
    for i in &all {
        assert!(!i.name().is_empty());
        assert_eq!(Instrument::named(i.name()), Some(*i));
    }
    assert_eq!(Instrument::named("no such instrument"), None);
    assert_eq!(Instrument::named(""), None);
    // The rack's voices are in the list under their own names, first.
    for (name, listed) in patch::NAMES.iter().zip(&all) {
        assert_eq!(Instrument::patch(name), Some(Instrument::Patch(name)));
        assert_eq!(*listed, Instrument::Patch(name));
        assert!(listed.rack().is_some(), "{name} has no patch");
    }
    assert_eq!(Instrument::patch("no such voice"), None);
    assert_eq!(patch::get("no such voice"), None);
    assert_eq!(Instrument::Kit.rack(), None);
}

#[test]
fn every_wheel_instrument_is_played_by_one_in_the_list() {
    let all = Instrument::all();
    for model in wheel::Instrument::ALL {
        let plays = Instrument::of_model(model);
        assert!(
            all.contains(&plays),
            "{model:?} is played by {plays:?}, which is not listed"
        );
        match model.voice() {
            // One of the rack's: that voice.
            Some(voice) => assert_eq!(plays, Instrument::Patch(voice), "{model:?}"),
            None if model == wheel::Instrument::Riff => assert_eq!(plays.name(), "guitar"),
            None => assert_eq!(plays, Instrument::Model(model)),
        }
        // Whether a note of it is a pitch or a drum is the same on both sides.
        assert_eq!(plays.kind() == Kind::Drums, !model.pitched(), "{model:?}");
    }
}

#[test]
fn a_trim_is_a_listed_instruments_and_a_factor() {
    let all = Instrument::all();
    for (name, db) in TRIMS {
        let found = Instrument::named(name);
        assert!(
            found.is_some(),
            "a trim for {name}, which is not an instrument"
        );
        let trim = found.unwrap().trim();
        assert!((20.0 * trim.log10() - db).abs() < 1e-3, "{name}");
    }
    let named: BTreeSet<&str> = TRIMS.iter().map(|(n, _)| *n).collect();
    assert_eq!(named.len(), TRIMS.len(), "an instrument trimmed twice");
    for i in all {
        let trim = i.trim();
        assert!(
            trim.is_finite() && trim > 0.1 && trim < 10.0,
            "{}",
            i.name()
        );
        if !named.contains(i.name()) {
            assert_eq!(trim, 1.0, "{} is not trimmed", i.name());
        }
    }
}

#[test]
fn a_drum_is_found_by_the_name_a_player_says_and_says_it_back() {
    for i in Instrument::all() {
        let name = i.name();
        let strokes = i.strokes();
        assert!(!strokes.is_empty(), "{name}");
        if i.kind() != Kind::Drums {
            // What is pitched has no drums, and a plain pitch no stroke.
            assert_eq!(i.drum("kick"), None, "{name}");
            assert_eq!(i.stroke(Sound::Pitch(60.0)), None, "{name}");
            assert_eq!(i.stroke(Sound::Drum(0, 0.0)), None, "{name}");
            continue;
        }
        assert_eq!(i.drum("no such drum"), None, "{name}");
        assert_eq!(i.stroke(Sound::Pitch(60.0)), None, "{name}");
        let mut found = 0;
        for k in 0..=u8::MAX {
            // Any number is some stroke (a modelled drum's wrap round) or none.
            let Some(said) = i.stroke(Sound::Drum(k, 0.0)) else {
                assert!(usize::from(k) >= KIT_NAMES.len(), "{name} stroke {k}");
                continue;
            };
            let Some(first) = i.drum(said) else {
                panic!("{name} says {said:?} for {k} but has no drum of that name");
            };
            assert_eq!(i.stroke(Sound::Drum(first, 0.0)), Some(said), "{name}");
            found += 1;
        }
        assert!(found > 0, "{name} has no drum");
    }
    // The kits' drums are the kit's words, in their order.
    for (k, said) in KIT_NAMES.iter().enumerate() {
        let k = k as u8;
        for kit in [
            Instrument::Kit,
            Instrument::TightKit,
            Instrument::Patch("kit"),
        ] {
            assert_eq!(kit.stroke(Sound::Drum(k, 3.0)), Some(*said));
            assert_eq!(kit.drum(said), Some(k));
        }
    }
}

#[test]
fn a_pitch_is_played_with_one_of_its_instruments_strokes() {
    let mut several = 0;
    for i in Instrument::all() {
        let strokes = i.strokes();
        let Instrument::Model(model) = i else {
            assert_eq!(strokes, ["note"], "{}", i.name());
            continue;
        };
        if !model.pitched() {
            assert_eq!(strokes, ["note"], "{}", i.name());
            continue;
        }
        several += usize::from(strokes.len() > 1);
        for k in 0..=u8::MAX {
            let said = i.stroke(Sound::Stroke(57.0, k));
            assert_eq!(
                said,
                Some(strokes[usize::from(k) % strokes.len()]),
                "{}",
                i.name()
            );
        }
    }
    assert!(several > 0, "no instrument plays a pitch more than one way");
    assert_eq!(Sound::Stroke(57.5, 2).pitch(), Some(57.5));
    assert_eq!(Sound::Pitch(-3.0).pitch(), Some(-3.0));
    assert_eq!(Sound::Drum(4, 1.0).pitch(), None);
}

#[test]
fn a_kit_word_names_its_drum() {
    for (k, said) in KIT_WORDS.iter().enumerate() {
        assert_eq!(drum(said), Some(Sound::Drum(k as u8, 0.0)));
        // Every word the kits speak sounds on the rack.
        let [first, second] = patch::word(k as u8);
        assert!(
            first.body > 0.0 || first.noise > 0.0 || second.body > 0.0 || second.noise > 0.0,
            "the rack has no drum for {said:?}"
        );
    }
    assert_eq!(drum("no such word"), None);
    assert_eq!(patch::WORDS, KIT_WORDS);
    // A word past the kits' is silence, not a panic.
    for k in KIT_WORDS.len()..=usize::from(u8::MAX) {
        let [a, b] = patch::word(k as u8);
        assert_eq!((a.body, a.noise, b.body, b.noise), (0.0, 0.0, 0.0, 0.0));
    }
}

#[test]
fn a_modelled_stroke_has_a_nearest_drum_on_a_kit() {
    let at = |said: &str| KIT_WORDS.iter().position(|w| *w == said).unwrap() as u8;
    for model in wheel::Instrument::ALL {
        for stroke in 0..=u8::MAX {
            let k = kit_word(model, stroke);
            assert!(usize::from(k) < KIT_WORDS.len(), "{model:?} {stroke}");
            // A stroke past the last is one of its strokes again.
            let count = model.stroke_count().max(1) as u8;
            assert_eq!(k, kit_word(model, stroke % count), "{model:?} {stroke}");
        }
    }
    use wheel::Instrument as M;
    let stroke = |model: M, said: &str| {
        (0..model.stroke_count() as u8)
            .find(|k| model.stroke_word(*k) == said)
            .unwrap_or_else(|| panic!("{model:?} has no {said}"))
    };
    // The rack's kit speaks the kits' words themselves: each is its own.
    for k in 0..KIT_WORDS.len() as u8 {
        assert_eq!(
            kit_word(M::Drums, k),
            k,
            "the kit's {:?}",
            KIT_NAMES[usize::from(k)]
        );
    }
    assert_eq!(kit_word(M::Kick, 0), at("k"));
    assert_eq!(kit_word(M::Kit, stroke(M::Kit, "snare")), at("s"));
    assert_eq!(kit_word(M::Kit, stroke(M::Kit, "open hat")), at("o"));
    assert_eq!(kit_word(M::Kit, stroke(M::Kit, "crash")), at("cr"));
    assert_eq!(kit_word(M::Tabla, stroke(M::Tabla, "dha")), at("dha"));
    assert_eq!(kit_word(M::Clap, 0), at("cl"));
    assert_eq!(kit_word(M::Cowbell, 0), at("c"));
    assert_eq!(kit_word(M::Timpani, 0), at("timp"));
}

#[test]
fn a_storm_drum_and_its_word_are_the_same_drum() {
    let plain = [
        Hit::Kick,
        Hit::Snare,
        Hit::Ghost,
        Hit::Clap,
        Hit::Hat,
        Hit::OpenHat,
        Hit::Ride,
        Hit::Crash,
        Hit::China,
    ];
    for pitch in [0.25, 0.5, 1.0, 1.5, 4.0] {
        for hit in plain {
            let (k, tune) = word(hit, pitch);
            assert_eq!(kit_drum(k, tune), Some(hit));
            assert!((2f32.powf(tune / 12.0) - pitch).abs() < 1e-3 * pitch);
        }
        // A tom or a kettle drum of any pitch comes back at that pitch.
        for hz in [40.0, 85.0, 100.0, 120.0, 142.0, 165.0, 400.0] {
            let (k, tune) = word(Hit::Tom(hz), pitch);
            let Some(Hit::Tom(back)) = kit_drum(k, tune) else {
                panic!("a tom's word {k} is not a tom");
            };
            assert!(
                (back - hz * pitch).abs() < 1e-3 * hz * pitch,
                "{hz} x {pitch}: {back}"
            );
            let (k, tune) = word(Hit::Timpani(hz), pitch);
            let Some(Hit::Timpani(back)) = kit_drum(k, tune) else {
                panic!("a kettle drum's word {k} is not one");
            };
            assert!((back - hz * pitch).abs() < 1e-3 * hz * pitch);
        }
    }
    // Untuned, the toms' and the kettle's words are the pitches they name.
    for (said, hz) in ["t1", "t2", "t3"].iter().zip(TOMS) {
        let Some(Sound::Drum(k, tune)) = drum(said) else {
            panic!("no {said}");
        };
        assert_eq!(kit_drum(k, tune), Some(Hit::Tom(hz)));
        assert_eq!(word(Hit::Tom(hz), 1.0).0, k);
    }
    let Some(Sound::Drum(k, _)) = drum("timp") else {
        panic!("no kettle drum");
    };
    assert_eq!(kit_drum(k, 0.0), Some(Hit::Timpani(KETTLE)));
    // A pitch of nothing, or less, is still a tuning.
    for pitch in [0.0, -1.0] {
        assert!(word(Hit::Kick, pitch).1.is_finite());
        assert!(word(Hit::Tom(0.0), pitch).1.is_finite());
    }
    // A word the storm kit has no drum for, and one past the last.
    let dha = KIT_WORDS.iter().position(|w| *w == "dha").unwrap() as u8;
    assert_eq!(kit_drum(dha, 0.0), None);
    assert_eq!(kit_drum(u8::MAX, 0.0), None);
}

/// Hand-picked rows of the list, as its docs and names say them.
#[test]
fn the_list_holds_the_instruments_its_docs_name() {
    use crate::storm::{BassKind, Keys, PadKind};
    use wheel::Instrument as M;
    let rows = [
        ("storm kit", Instrument::Kit, Kind::Drums),
        ("tight kit", Instrument::TightKit, Kind::Drums),
        ("twin guitars", Instrument::Guitars, Kind::Chords),
        ("lead guitar", Instrument::LeadGuitar, Kind::Lead),
        ("808 bass", Instrument::Bass(BassKind::Sub), Kind::Bass),
        ("music box", Instrument::Keys(Keys::MusicBox), Kind::Colour),
        ("flute", Instrument::Mono(Keys::Flute), Kind::Lead),
        ("choir pads", Instrument::Pads(PadKind::Choir), Kind::Pad),
        ("kit", Instrument::Patch("kit"), Kind::Drums),
        ("bass", Instrument::Patch("bass"), Kind::Bass),
        ("guitar", Instrument::Patch("guitar"), Kind::Chords),
        ("strings", Instrument::Patch("strings"), Kind::Pad),
        ("fiddle", Instrument::Patch("fiddle"), Kind::Lead),
        ("vibes", Instrument::Patch("vibes"), Kind::Colour),
        ("struck tabla", Instrument::Model(M::Tabla), Kind::Drums),
        ("tumbao bass", Instrument::Model(M::Bass), Kind::Bass),
        ("struck organ", Instrument::Model(M::Organ), Kind::Pad),
        ("struck flute", Instrument::Model(M::Flute), Kind::Lead),
        (
            "struck marimba",
            Instrument::Model(M::Marimba),
            Kind::Colour,
        ),
    ];
    for (name, instrument, kind) in rows {
        assert_eq!(Instrument::named(name), Some(instrument));
        assert_eq!((instrument.name(), instrument.kind()), (name, kind));
    }
    // A wheel instrument the rack has a voice for is not listed twice.
    assert_eq!(Instrument::named("drums"), None);
    assert_eq!(Instrument::of_model(M::Drums), Instrument::Patch("kit"));
    assert_eq!(Instrument::of_model(M::Riff), Instrument::Patch("guitar"));
    // 12 dB up is four times; 12 down a quarter; untrimmed is as written.
    let trim = |name: &str| Instrument::named(name).map(Instrument::trim).unwrap();
    assert!((trim("glass") - 3.981).abs() < 1e-3 && (trim("flute") - 0.2512).abs() < 1e-4);
    assert_eq!(trim("storm kit"), 1.0);
    // A conga's slap is a drum of the conga's, and of nothing pitched.
    let conga = Instrument::Model(M::Conga);
    let slap = conga.drum("slap").unwrap();
    assert_eq!(conga.stroke(Sound::Drum(slap, 0.0)), Some("slap"));
    assert_eq!(Instrument::Guitars.drum("slap"), None);
    assert_eq!(Instrument::Kit.drum("kick"), Some(0));
    assert_eq!(
        Instrument::Kit.stroke(Sound::Drum(3, 0.0)),
        Some("open hat")
    );
    // A tres is played open or muted.
    let tres = Instrument::Model(M::Tres);
    assert!(tres.strokes().len() >= 2 && tres.strokes().contains(&"muted"));
    assert_eq!(tres.stroke(Sound::Stroke(60.0, 0)), Some(tres.strokes()[0]));
}
