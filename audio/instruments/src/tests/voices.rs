//! Every instrument of the list, through the one interface a track plays
//! it by.

use super::{all_finite, frames, its_note, level, loudest, on_the_music_thread, play};
use crate::{Instrument, Kind, Sound, Voice};

fn voice(instrument: Instrument, seed: u32) -> Box<dyn Voice> {
    let Some(voice) = instrument.voice(seed) else {
        panic!("{} has no voice", instrument.name());
    };
    voice
}

/// The rack's voices, the storm's own, and the modelled ones: three runs
/// side by side.
fn family(which: usize) -> Vec<Instrument> {
    let of = |i: &Instrument| match i {
        Instrument::Patch(_) => 0,
        Instrument::Model(_) => 2,
        _ => 1,
    };
    let all = Instrument::all();
    let family: Vec<Instrument> = all.into_iter().filter(|i| of(i) == which).collect();
    assert!(
        family.len() > 10,
        "a family of {} instruments",
        family.len()
    );
    family
}

/// Silent until struck; then it sounds, at a level a mix can take; what it
/// plays is added to what is there; and a seed's voice plays the same again.
fn sounds_alone(family: Vec<Instrument>) {
    for i in family {
        let name = i.name();
        let note = its_note(i);
        let mut first = voice(i, 7);
        let before = play(&mut *first, 0.01);
        assert!(loudest(&before) < 1e-4, "{name} sounds before it is struck");
        first.strike(note, 0.8, frames(0.25) as u64);
        let heard = play(&mut *first, 0.2);
        all_finite(&heard, name);
        let top = loudest(&heard);
        assert!(top > 2e-4, "{name} is silent ({top})");
        assert!(top < 4.0, "{name} is far over full scale ({top})");
        // Within a second of being struck it is plainly heard (a pad swells).
        let swell = if top > 0.003 {
            top
        } else {
            loudest(&play(&mut *first, 0.8))
        };
        assert!(swell > 0.003, "{name} peaks at {swell} in its first second");

        let mut again = voice(i, 7);
        drop(play(&mut *again, 0.01));
        again.strike(note, 0.8, frames(0.25) as u64);
        let mut over = vec![0.25f32; 2 * 3000];
        again.render(&mut over);
        for (k, (o, h)) in over.iter().zip(&heard).enumerate() {
            assert!(
                (o - 0.25 - h).abs() < 1e-5,
                "{name}, sample {k}: {o} over 0.25 and {h} alone"
            );
        }
    }
}

#[test]
fn every_rack_voice_sounds_alone() {
    sounds_alone(family(0));
}

#[test]
fn every_storm_instrument_sounds_alone() {
    sounds_alone(family(1));
}

#[test]
fn every_modelled_instrument_sounds_alone() {
    sounds_alone(family(2));
}

/// The notes a song, a game or a slip of either may send.
fn odd_notes() -> Vec<(Sound, f32, u64)> {
    let sounds = [
        Sound::Pitch(60.37),
        Sound::Pitch(-60.0),
        Sound::Pitch(0.0),
        Sound::Pitch(127.0),
        Sound::Pitch(190.0),
        Sound::Stroke(48.0, u8::MAX),
        Sound::Drum(u8::MAX, 0.0),
        Sound::Drum(3, 48.0),
        Sound::Drum(1, -48.0),
    ];
    let mut notes = Vec::new();
    for (k, sound) in sounds.into_iter().enumerate() {
        let loud = [0.0, 1.0, 1.5][k % 3];
        let lasts = [0, 1, u64::MAX, 4800][k % 4];
        notes.push((sound, loud, lasts));
        notes.push((sound, 0.7, 2400));
    }
    notes
}

fn takes_any_note(family: Vec<Instrument>) {
    let notes = odd_notes();
    for i in family {
        let name = i.name();
        let mut v = voice(i, 0xFFFF_FFFF);
        let mut out = vec![0.0f32; 2 * 300];
        for (sound, loud, lasts) in &notes {
            v.strike(*sound, *loud, *lasts);
            out.fill(0.0);
            v.render(&mut out);
            all_finite(
                &out,
                &format!("{name} after {sound:?} at {loud} for {lasts}"),
            );
            assert!(
                loudest(&out) < 8.0,
                "{name} after {sound:?}: {}",
                loudest(&out)
            );
        }
        // Nothing to fill, and half a frame: neither is written past.
        v.render(&mut []);
        let mut one = [0.0f32];
        v.render(&mut one);
        v.hush();
        let after = play(&mut *v, 0.05);
        all_finite(&after, name);
    }
}

#[test]
fn a_rack_voice_takes_any_note() {
    takes_any_note(family(0));
}

#[test]
fn a_storm_instrument_takes_any_note() {
    takes_any_note(family(1));
}

#[test]
fn a_modelled_instrument_takes_any_note() {
    takes_any_note(family(2));
}

/// The trait's promise: struck, rendered and hushed on the music thread.
#[test]
fn an_instrument_playing_allocates_nothing() {
    for i in Instrument::all() {
        let mut v = voice(i, 3);
        let mut out = vec![0.0f32; 2 * 700];
        let note = its_note(i);
        on_the_music_thread(|| {
            v.strike(note, 0.9, 20_000);
            v.render(&mut out);
            for k in 0..40u8 {
                v.strike(Sound::Drum(k, f32::from(k) - 20.0), 0.6, 300);
                v.strike(Sound::Pitch(30.0 + f32::from(k) * 2.0), 0.6, 300);
                v.strike(Sound::Stroke(52.0, k), 0.6, 300);
            }
            v.render(&mut out);
            v.hush();
            v.render(&mut out);
            v.holds()
        });
    }
}

/// A held instrument's note sounds for as long as it is written and
/// dies away after; hushed, it is let go.
fn holds_as_written(i: Instrument) {
    let name = i.name();
    let note = its_note(i);
    let window =
        |sound: &[f32], from: f32, to: f32| level(&sound[2 * frames(from)..2 * frames(to)]);

    let mut written = voice(i, 11);
    written.strike(note, 0.8, frames(1.0) as u64);
    let during = play(&mut *written, 1.0);
    let (early, end) = (window(&during, 0.2, 0.4), window(&during, 0.8, 1.0));
    assert!(
        early > 1e-4 && end > 1e-4,
        "{name} fell from {early} to {end} while held"
    );
    let after = play(&mut *written, 2.0);
    let over = window(&after, 1.8, 2.0);
    assert!(
        over < 0.5 * end,
        "{name} sounds on past its note: {over} of {end}"
    );

    let mut hushed = voice(i, 11);
    hushed.strike(note, 0.8, frames(30.0) as u64);
    let on = window(&play(&mut *hushed, 0.5), 0.3, 0.5);
    hushed.hush();
    let gone = window(&play(&mut *hushed, 2.0), 1.8, 2.0);
    assert!(
        on > 1e-4 && gone < 0.5 * on,
        "{name} hushed still sounds: {gone} of {on}"
    );
}

fn held() -> Vec<Instrument> {
    let mut held = Vec::new();
    for i in Instrument::all() {
        let Some(v) = i.voice(1) else { continue };
        // A pad holds; a drum never does.
        assert!(v.holds() || i.kind() != Kind::Pad, "{} is a pad", i.name());
        assert!(
            !v.holds() || i.kind() != Kind::Drums,
            "{} is a drum",
            i.name()
        );
        if v.holds() {
            held.push(i);
        }
    }
    assert!(
        held.len() >= 10,
        "{} instruments hold their notes",
        held.len()
    );
    held
}

#[test]
fn the_first_held_instruments_hold_as_written() {
    let held = held();
    held[..held.len() / 2]
        .iter()
        .copied()
        .for_each(holds_as_written);
}

#[test]
fn the_other_held_instruments_hold_as_written() {
    let held = held();
    held[held.len() / 2..]
        .iter()
        .copied()
        .for_each(holds_as_written);
}

fn heard(i: Instrument, sound: Sound, loud: f32) -> Vec<f32> {
    let mut v = voice(i, 5);
    v.strike(sound, loud, frames(0.2) as u64);
    play(&mut *v, 0.05)
}

/// "Stroke 0 is `Sound::Pitch`", and "an instrument with one way of
/// playing a note plays it that way": a stroke past its last is one of its
/// own again.
#[test]
fn a_pitch_with_a_stroke_is_that_pitch() {
    for i in Instrument::all() {
        if i.kind() == Kind::Drums {
            continue;
        }
        let ways = i.strokes().len() as u8;
        let plain = heard(i, Sound::Pitch(55.0), 0.8);
        assert_eq!(plain, heard(i, Sound::Stroke(55.0, 0), 0.8), "{}", i.name());
        assert_eq!(
            plain,
            heard(i, Sound::Stroke(55.0, ways), 0.8),
            "{}",
            i.name()
        );
    }
}

/// "A kit given notes plays their rhythm on its kick", a modelled drum on
/// its first stroke.
#[test]
fn a_drum_given_a_pitch_plays_its_first_drum() {
    let mut drums = 0;
    for i in Instrument::all() {
        let first = match i {
            Instrument::Kit | Instrument::TightKit => i.drum("kick"),
            Instrument::Model(m) if !m.pitched() => Some(0),
            _ => None,
        };
        let Some(first) = first else { continue };
        drums += 1;
        let hit = heard(i, Sound::Drum(first, 0.0), 0.8);
        assert!(loudest(&hit) > 1e-3, "{}", i.name());
        assert_eq!(hit, heard(i, Sound::Pitch(72.0), 0.8), "{}", i.name());
        assert_eq!(hit, heard(i, Sound::Stroke(31.0, 9), 0.8), "{}", i.name());
    }
    assert!(drums > 20);
    // A word the storm's kit has no drum for is a rest.
    let dha = crate::drum("dha").unwrap();
    assert_eq!(loudest(&heard(Instrument::Kit, dha, 1.0)), 0.0);
}

/// A harder hit is a louder one, and a drum's tuning is heard: on every
/// kit, and on the modelled drums that have a head to tune.
#[test]
fn a_drum_follows_how_hard_it_is_hit_and_how_it_is_tuned() {
    let (mut modelled, mut tuned) = (0, 0);
    for i in Instrument::all() {
        if i.kind() != Kind::Drums {
            continue;
        }
        let name = i.name();
        let (soft, hard) = (
            heard(i, Sound::Drum(0, 0.0), 0.2),
            heard(i, Sound::Drum(0, 0.0), 1.0),
        );
        let (soft, hard) = (level(&soft), level(&hard));
        assert!(hard > 1.5 * soft, "{name}: {soft} soft, {hard} hard");
        let tunes = heard(i, Sound::Drum(0, 0.0), 0.8) != heard(i, Sound::Drum(0, 7.0), 0.8);
        if matches!(i, Instrument::Model(_)) {
            modelled += 1;
            tuned += usize::from(tunes);
        } else {
            assert!(tunes, "{name} does not tune");
        }
    }
    assert!(
        2 * tuned > modelled,
        "{tuned} of {modelled} modelled drums tune"
    );
}

/// "A hat's closed stroke damps its open one."
#[test]
fn a_closed_hat_chokes_the_open_one() {
    let hats = [
        Instrument::Kit,
        Instrument::TightKit,
        Instrument::Model(wheel::Instrument::Hat),
        Instrument::Model(wheel::Instrument::Kit),
    ];
    for i in hats {
        let name = i.name();
        let (Some(open), Some(closed)) = (i.drum("open hat"), i.drum("hat")) else {
            panic!("{name} has no hats");
        };
        let ring = |choke: bool| {
            let mut v = voice(i, 2);
            v.strike(Sound::Drum(open, 0.0), 1.0, 9600);
            drop(play(&mut *v, 0.04));
            if choke {
                v.strike(Sound::Drum(closed, 0.0), 0.05, 9600);
            }
            drop(play(&mut *v, 0.08));
            level(&play(&mut *v, 0.1))
        };
        let (open, choked) = (ring(false), ring(true));
        assert!(open > 1e-4, "{name}'s open hat does not ring ({open})");
        assert!(
            choked < 0.5 * open,
            "{name}: {choked} after the closed hat, {open} without"
        );
    }
}

/// Which instruments hold, by the docs' own examples: "a pad, a drone, a
/// bowed or blown lead" do; "a struck or plucked note" does not.
#[test]
fn pads_and_blown_leads_hold_and_struck_ones_do_not() {
    use crate::storm::{BassKind, Keys, PadKind};
    use wheel::Instrument as M;
    let holding = [
        Instrument::Pads(PadKind::Dark),
        Instrument::Mono(Keys::Flute),
        Instrument::Patch("pad"),
        Instrument::Patch("strings"),
        Instrument::Model(M::Organ),
    ];
    let struck = [
        Instrument::Kit,
        Instrument::Guitars,
        Instrument::Bass(BassKind::Picked),
        Instrument::Keys(Keys::Harpsichord),
        Instrument::Patch("epiano"),
        Instrument::Patch("kit"),
        Instrument::Model(M::Conga),
        Instrument::Model(M::Marimba),
    ];
    for i in holding {
        assert!(voice(i, 1).holds(), "{} does not hold", i.name());
    }
    for i in struck {
        assert!(!voice(i, 1).holds(), "{} holds", i.name());
    }
}

/// The pads' voice: "a note of a pitch that sounds already carries it on
/// at the new level; another takes a silent voice, or the one nearest its
/// end".
#[test]
fn a_pad_note_again_carries_on_and_another_takes_a_voice() {
    let pads = Instrument::Pads(crate::storm::PadKind::Organ);
    let play_notes = |notes: &[(f32, f32)]| {
        let mut v = voice(pads, 4);
        for (pitch, loud) in notes {
            v.strike(Sound::Pitch(*pitch), *loud, frames(5.0) as u64);
        }
        let out = play(&mut *v, 1.5);
        level(&out[2 * frames(1.2)..])
    };
    let once = play_notes(&[(57.0, 0.8)]);
    assert!(once > 1e-3);
    // The same pitch again is the same voice: no louder for it.
    assert_eq!(play_notes(&[(57.0, 0.8), (57.0, 0.8)]), once);
    // At a new level it carries on at that level.
    let quieter = play_notes(&[(57.0, 0.8), (57.0, 0.2)]);
    assert!(
        (quieter / once - 0.25).abs() < 0.05,
        "a quarter the level is {}",
        quieter / once
    );
    // Another pitch is another voice, heard beside the first: the two are
    // louder than either alone.
    let (other, both) = (
        play_notes(&[(64.0, 0.8)]),
        play_notes(&[(57.0, 0.8), (64.0, 0.8)]),
    );
    assert!(
        other > 1e-3 && both > 1.03 * once.max(other),
        "{once} and {other} make {both}"
    );
    // More pitches than voices: the latest are still all taken.
    let many: Vec<(f32, f32)> = (0..20).map(|k| (40.0 + k as f32, 0.8)).collect();
    let crowd = play_notes(&many);
    assert!(crowd > 1.5 * once && crowd.is_finite());
}

/// "A string or a pipe sounds one note at a time": the next note damps the
/// last. A marimba's bars ring on beside each other.
#[test]
fn a_pipe_sounds_one_note_at_a_time_and_bars_ring_together() {
    use wheel::Instrument as M;
    // What is left of a first note, 0.15 s after a second has replaced it:
    // the two together less the second alone.
    let left_over = |model: M| {
        let i = Instrument::Model(model);
        let after = |first: bool| {
            let mut v = voice(i, 6);
            if first {
                v.strike(Sound::Pitch(52.0), 0.8, frames(3.0) as u64);
            }
            drop(play(&mut *v, 0.1));
            v.strike(Sound::Pitch(64.0), 0.8, frames(3.0) as u64);
            drop(play(&mut *v, 0.15));
            play(&mut *v, 0.1)
        };
        let (both, alone) = (after(true), after(false));
        let rest: Vec<f32> = both.iter().zip(&alone).map(|(b, a)| b - a).collect();
        assert!(level(&alone) > 1e-4, "{model:?} is silent");
        level(&rest) / level(&alone)
    };
    for pipe in [M::Flute, M::Lead, M::Reese] {
        let rest = left_over(pipe);
        assert!(
            rest < 0.05,
            "{pipe:?}'s first note still sounds under its second: {rest}"
        );
    }
    for bars in [M::Marimba, M::Glass] {
        let rest = left_over(bars);
        assert!(
            rest > 0.2,
            "{bars:?}'s first bar is damped by its second: {rest}"
        );
    }
}
