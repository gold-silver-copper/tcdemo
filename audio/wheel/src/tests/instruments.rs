//! The instruments a song names: every one in the list, findable by the
//! name the text and grammar's rules give it, its strokes by their letters.

use crate::{Instrument, KIT_NAMES, KIT_WORDS};

#[test]
fn every_instrument_is_listed_once_under_names_of_its_own() {
    let all = Instrument::ALL;
    for (i, a) in all.iter().enumerate() {
        assert!(!a.name().is_empty());
        for b in &all[..i] {
            assert_ne!(a, b);
            assert_ne!(a.name(), b.name());
            // The text writes an instrument as `{:?}` and reads it back by it.
            assert_ne!(format!("{a:?}"), format!("{b:?}"));
        }
    }
    assert_eq!(all[all.len() - 1], Instrument::Drums);
}

#[test]
fn a_grammar_voice_names_one_instrument_and_every_kit_is_the_drums() {
    let mut voices = 0;
    for i in Instrument::ALL {
        if let Some(v) = i.voice() {
            assert_eq!(Instrument::of_voice(v), Some(i), "voice {v:?}");
            // Grammar's voices play the scale, all but the drums.
            assert_eq!(i.pitched(), i != Instrument::Drums, "{i:?}");
            voices += 1;
        }
        assert!(
            !i.chordal() || i.pitched(),
            "{i:?} plays chords of no pitch"
        );
    }
    assert_eq!(voices, 38);
    for kit in ["kit", "tabla", "darbuka", "bodhran", "kendhang"] {
        assert_eq!(Instrument::of_voice(kit), Some(Instrument::Drums));
    }
    assert_eq!(Instrument::of_voice("kazoo"), None);
    let pitched = |i: Instrument| i.pitched();
    assert!(pitched(Instrument::Bass) && pitched(Instrument::Riff) && pitched(Instrument::Timpani));
    assert!(!pitched(Instrument::Kit) && !pitched(Instrument::Conga) && !pitched(Instrument::Gong));
    assert!(Instrument::Organ.chordal() && !Instrument::Bass.chordal());
}

#[test]
fn a_strokes_letter_finds_it_and_its_word_says_it() {
    for i in Instrument::ALL {
        if i == Instrument::Drums {
            continue;
        }
        let letters: Vec<char> = i.strokes().chars().collect();
        assert_eq!(i.stroke_count(), letters.len());
        for (k, c) in letters.iter().enumerate() {
            assert!(!letters[..k].contains(c), "{i:?} has two strokes {c}");
            assert_eq!(i.stroke_name(k as u8), *c);
            // `x` is any instrument's first stroke, whatever its letters.
            let at = if *c == 'x' { 0 } else { k as u8 };
            assert_eq!(i.stroke_of(*c), Some(at), "{i:?} {c}");
            assert_eq!(
                i.stroke_of(c.to_ascii_uppercase()),
                Some(at),
                "an accent is the same stroke"
            );
            assert!(!i.stroke_word(k as u8).is_empty());
        }
        assert_eq!(i.stroke_of('x'), Some(0));
        assert_eq!(i.stroke_of('!'), None);
        // A stroke it has not is called as its plainest.
        assert_eq!(i.stroke_name(200), 'x');
        assert!(!i.stroke_word(200).is_empty());
    }
    let words = |i: Instrument| {
        (0..i.stroke_count() as u8)
            .map(|k| i.stroke_word(k))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        words(Instrument::Kit),
        [
            "kick", "snare", "ghost", "hat", "open hat", "ride", "crash", "china", "tom"
        ]
    );
    assert_eq!(
        words(Instrument::Riff),
        [
            "chug",
            "open chord",
            "tremolo",
            "high note",
            "trem note",
            "squeal"
        ]
    );
    assert_eq!(words(Instrument::Bass), ["note", "muted"]);
    assert_eq!(words(Instrument::Kick), ["hit"]);
    assert_eq!(
        words(Instrument::Tabla),
        ["dha", "dhin", "ta", "tin", "na", "ge", "ke", "te"]
    );
}

#[test]
fn the_drums_speak_every_drum_word() {
    let drums = Instrument::Drums;
    assert_eq!(drums.stroke_count(), KIT_WORDS.len());
    for (k, w) in KIT_WORDS.iter().enumerate() {
        assert!(!KIT_WORDS[..k].contains(w), "two drum words {w}");
        assert_eq!(drums.stroke_word(k as u8), KIT_NAMES[k]);
        // A word of one letter is that letter's stroke.
        let mut letters = w.chars();
        if let (Some(c), None) = (letters.next(), letters.next()) {
            assert_eq!(drums.stroke_of(c), Some(k as u8));
            assert_eq!(drums.stroke_of(c.to_ascii_uppercase()), Some(k as u8));
        }
    }
    assert_eq!(
        (KIT_NAMES[0], KIT_NAMES[1], KIT_NAMES[2]),
        ("kick", "snare", "hat")
    );
    assert_eq!(drums.stroke_of('x'), None, "no drum word is x");
    assert_eq!(drums.stroke_word(200), "hit");
}
