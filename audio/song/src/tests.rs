//! What the song model promises its writers and players: scales that climb
//! an octave every time round, a chord for every bar of the form, and
//! tracks whose frozen clips no writer writes over.

use super::*;
use std::collections::BTreeSet;

const BAR_TICKS: u32 = BAR * TICKS;

fn note(at: u32) -> Note {
    Note {
        at,
        len: 120,
        sound: Sound::Pitch(40.0 + (at % 24) as f32),
        loud: 0.5 + (at % 5) as f32 * 0.1,
    }
}

/// Numbers below `below`, the same for a seed every time.
struct Dice(u32);

impl Dice {
    fn roll(&mut self, below: u32) -> u32 {
        self.0 = self.0.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        ((self.0 >> 16) ^ (self.0 >> 3)) % below.max(1)
    }
}

fn song(scale: &str, key: i32) -> Song {
    Song {
        bpm: 120.0,
        key,
        scale: Scale::named(scale).expect("a scale of the list"),
        ..Song::default()
    }
}

fn section(name: &str, bars: u32, prog: usize) -> Section {
    Section {
        name: name.to_string(),
        bars,
        energy: 1.0,
        parts: parts::ALL,
        prog,
        rests: Vec::new(),
    }
}

// ---- scales ----

#[test]
fn every_scale_of_the_list_climbs_from_its_tonic_inside_one_octave() {
    let mut names = BTreeSet::new();
    for (name, steps) in SCALES {
        assert!(names.insert(name), "{name} is listed twice");
        let scale = Scale::named(name).expect("named");
        assert_eq!((scale.name.as_str(), scale.steps.as_slice()), (name, steps));
        assert_eq!(steps.first(), Some(&0.0), "{name} starts on its tonic");
        assert!(steps.windows(2).all(|w| w[0] < w[1]), "{name} climbs");
        assert!(steps.iter().all(|s| (0.0..12.0).contains(s)), "{name}");
    }
    assert_eq!(Scale::named("no such scale"), None);
    assert_eq!(Scale::named(""), None);
}

#[test]
fn a_degree_is_an_octave_above_the_one_a_scales_length_below() {
    for (name, steps) in SCALES {
        let scale = Scale::named(name).unwrap();
        let n = steps.len() as i32;
        assert_eq!(scale.degree(0), 0.0);
        assert_eq!(scale.degree(n), 12.0);
        assert_eq!(scale.degree(-n), -12.0);
        for d in -40..40 {
            let octave = scale.degree(d + n) - scale.degree(d);
            assert!((octave - 12.0).abs() < 1e-3, "{name} {d}: {octave}");
            assert!(
                scale.degree(d + 1) > scale.degree(d),
                "{name} climbs at {d}"
            );
        }
        for d in [i32::MIN, i32::MIN + 1, i32::MAX - 1, i32::MAX] {
            assert!(scale.degree(d).is_finite(), "{name} degree {d}");
        }
    }
    // Steps that are not whole semitones are given as they are, in any
    // octave: rast's third is 3.5 above its tonic, its seventh 10.5.
    let rast = Scale::named("rast").unwrap();
    assert_eq!((rast.degree(2), rast.degree(6)), (3.5, 10.5));
    assert_eq!(
        (rast.degree(9), rast.degree(-1), rast.degree(-5)),
        (15.5, -1.5, -8.5)
    );
    assert_eq!(Scale::named("bayati").unwrap().degree(-6), -10.5);
    // A scale with no steps is its tonic in every octave.
    let none = Scale::default();
    assert_eq!(
        (none.degree(0), none.degree(3), none.degree(-2)),
        (0.0, 36.0, -24.0)
    );
    assert!(none.degree(i32::MIN).is_finite() && none.degree(i32::MAX).is_finite());
}

#[test]
fn a_scale_in_whole_semitones_is_kept_once_however_often_it_is_asked_for() {
    let rast = Scale::named("rast").unwrap();
    assert_eq!(
        rast.whole(),
        [0, 2, 4, 5, 7, 9, 11],
        "to the nearest semitone"
    );
    assert!(std::ptr::eq(rast.whole(), rast.whole()));
    // The same steps under another name are the same list.
    let major = Scale::named("major").unwrap();
    assert!(std::ptr::eq(rast.whole(), major.whole()));
    assert_eq!(
        Scale::named("minor").unwrap().whole(),
        [0, 2, 3, 5, 7, 8, 10]
    );
    assert!(Scale::default().whole().is_empty());
    let odd = Scale {
        name: "odd".into(),
        steps: vec![f32::NAN, 1e30, -1e30, 2.5],
    };
    assert_eq!(odd.whole(), [0, i32::MAX, i32::MIN, 3]);
}

// ---- tracks ----

#[test]
fn a_new_track_is_centred_unmuted_and_empty() {
    let t = Track::new(7, "lead", Instrument::Kit);
    assert_eq!(
        (t.id, t.name.as_str(), t.instrument),
        (7, "lead", Instrument::Kit)
    );
    assert_eq!((t.pan, t.mono, t.writer), (0.0, false, None));
    assert!((0.0..=1.0).contains(&t.room));
    assert_eq!(t.strip, Strip::default());
    assert!(t.strip.level > 0.0 && !t.strip.mute && !t.strip.solo);
    assert!(t.clips.is_empty() && t.notes().is_empty());
    let bus = Bus::default();
    assert_eq!(
        (bus.lofi, bus.echo, bus.level),
        (0.0, 0.0, 1.0),
        "a bus that changes nothing"
    );
}

#[test]
fn a_tracks_notes_are_its_clips_laid_on_the_songs_timeline() {
    let mut t = Track::new(1, "t", Instrument::Kit);
    let first: Arc<[Note]> = vec![note(0), note(960), note(BAR_TICKS + 5)].into();
    t.clips.push(Clip {
        at: 0,
        bars: 2,
        notes: Arc::clone(&first),
        frozen: false,
    });
    assert!(
        Arc::ptr_eq(&t.notes(), &first),
        "one clip from the start: its own list"
    );

    // A second clip, listed first though it comes later, with a note
    // past its own end.
    let later = vec![note(10), note(2 * BAR_TICKS - 1), note(2 * BAR_TICKS)];
    t.clips.insert(
        0,
        Clip {
            at: 6,
            bars: 2,
            notes: later.into(),
            frozen: true,
        },
    );
    let ticks: Vec<u32> = t.notes().iter().map(|n| n.at).collect();
    let six = 6 * BAR_TICKS;
    assert_eq!(
        ticks,
        [0, 960, BAR_TICKS + 5, six + 10, six + 2 * BAR_TICKS - 1]
    );
    let moved = t.notes()[3];
    assert_eq!(
        (moved.len, moved.sound, moved.loud),
        (note(10).len, note(10).sound, note(10).loud)
    );

    // One clip that does not start the song is moved to where it starts.
    t.clips.truncate(1);
    assert_eq!(t.notes().first().map(|n| n.at), Some(six + 10));
}

#[test]
fn with_nothing_frozen_a_writers_notes_are_the_tracks_own() {
    let mut t = Track::new(1, "t", Instrument::Kit);
    t.clips.push(Clip {
        at: 3,
        bars: 1,
        notes: vec![note(1)].into(),
        frozen: false,
    });
    let written: Arc<[Note]> = (0..64).map(|i| note(i * 480)).collect();
    t.write(&written, 8);
    assert_eq!(t.clips.len(), 1, "what was there is replaced");
    assert_eq!(
        (t.clips[0].at, t.clips[0].bars, t.clips[0].frozen),
        (0, 8, false)
    );
    assert!(Arc::ptr_eq(&t.notes(), &written), "shared, not copied");
    t.write(&Arc::from(Vec::new()), 8);
    assert!(t.notes().is_empty());
}

/// The bars of `0..bars` under the track's clips that are (or are not) frozen.
fn covered(t: &Track, frozen: bool, bars: u32) -> BTreeSet<u32> {
    let clips = t.clips.iter().filter(|c| c.frozen == frozen);
    clips
        .flat_map(|c| c.at..(c.at + c.bars).min(bars))
        .collect()
}

#[test]
fn a_writer_writes_every_bar_but_the_frozen_ones_whatever_the_clips() {
    let mut dice = Dice(7);
    for round in 0..200 {
        let bars = 1 + dice.roll(24);
        let mut t = Track::new(1, "t", Instrument::Kit);
        for _ in 0..dice.roll(5) {
            // Frozen clips anywhere: overlapping, touching, empty, past the end.
            let at = dice.roll(bars + 3);
            let len = dice.roll(6);
            let notes: Vec<Note> = (0..len * 2).map(|i| note(i * BAR_TICKS / 2 + 7)).collect();
            t.clips.push(Clip {
                at,
                bars: len,
                notes: notes.into(),
                frozen: dice.roll(4) > 0,
            });
        }
        let kept: Vec<Clip> = t.clips.iter().filter(|c| c.frozen).cloned().collect();
        let written: Arc<[Note]> = (0..bars * 4).map(|i| note(i * TICKS + 3)).collect();
        t.write(&written, bars);

        let now: Vec<Clip> = t.clips.iter().filter(|c| c.frozen).cloned().collect();
        let mut was = kept.clone();
        was.sort_by_key(|c| c.at);
        assert_eq!(now, was, "round {round}: frozen clips are as they were");
        assert!(t.clips.windows(2).all(|w| w[0].at <= w[1].at), "in order");

        // The written clips cover exactly the bars no frozen clip does.
        let frozen = covered(&t, true, bars);
        let free: BTreeSet<u32> = (0..bars).filter(|b| !frozen.contains(b)).collect();
        if kept.is_empty() {
            assert_eq!(covered(&t, false, bars), (0..bars).collect());
        } else {
            assert_eq!(covered(&t, false, bars), free, "round {round}");
            let open = t.clips.iter().filter(|c| !c.frozen);
            let total: u32 = open.map(|c| c.bars).sum();
            assert_eq!(total as usize, free.len(), "round {round}: no bar twice");
        }

        // Heard back: every written note of a free bar, where it was
        // written, and no written note of a frozen bar.
        let heard = t.notes();
        for n in written.iter() {
            let there = heard.iter().any(|h| h == n);
            let is_free = free.contains(&(n.at / BAR_TICKS));
            // Frozen notes sit 4 ticks later in the beat: never mistaken.
            assert_eq!(there, is_free, "round {round}: note at {}", n.at);
        }
        assert!(
            heard.windows(2).all(|w| w[0].at <= w[1].at),
            "in the order of time"
        );

        let once = t.clone();
        t.write(&written, bars);
        assert_eq!(t, once, "round {round}: written again, nothing changes");
    }
}

#[test]
fn clips_at_the_far_end_of_the_numbers_are_written_round_without_overflow() {
    let mut t = Track::new(1, "t", Instrument::Kit);
    for (at, bars) in [(u32::MAX, u32::MAX), (u32::MAX - 1, 7), (2, u32::MAX)] {
        t.clips.push(Clip {
            at,
            bars,
            notes: vec![note(0), note(u32::MAX)].into(),
            frozen: true,
        });
    }
    let written: Arc<[Note]> = vec![note(0), note(BAR_TICKS), note(u32::MAX)].into();
    t.write(&written, 16);
    assert_eq!(t.clips.iter().filter(|c| c.frozen).count(), 3);
    let open: Vec<(u32, u32)> = t
        .clips
        .iter()
        .filter(|c| !c.frozen)
        .map(|c| (c.at, c.bars))
        .collect();
    assert_eq!(open, [(0, 2)], "the two bars before the first frozen clip");
    let heard = t.notes();
    assert!(
        heard.iter().any(|n| n.at == 0),
        "the first note of the song"
    );
    assert!(heard.iter().any(|n| n.at == BAR_TICKS));
    assert!(heard.windows(2).all(|w| w[0].at <= w[1].at));
    t.write(&written, u32::MAX);
}

#[test]
fn a_song_too_long_for_32_bit_ticks_is_written_to_its_last_bar() {
    // Two million bars end past tick u32::MAX, and a frozen clip beyond
    // the song's end makes the writer cut its notes into the one stretch
    // before it: where that stretch ends must be counted in wider numbers.
    let mut t = Track::new(1, "t", Instrument::Kit);
    t.clips.push(Clip {
        at: 3_000_000,
        bars: 1,
        notes: vec![note(7)].into(),
        frozen: true,
    });
    let written: Arc<[Note]> = vec![note(0), note(BAR_TICKS), note(u32::MAX)].into();
    t.write(&written, 2_000_000);
    let open: Vec<&Clip> = t.clips.iter().filter(|c| !c.frozen).collect();
    assert_eq!(open.len(), 1);
    assert_eq!((open[0].at, open[0].bars), (0, 2_000_000));
    let ticks: Vec<u32> = open[0].notes.iter().map(|n| n.at).collect();
    assert_eq!(
        ticks,
        [0, BAR_TICKS, u32::MAX],
        "every note, where it was written"
    );
}

#[test]
fn a_written_note_on_a_bar_line_belongs_to_the_bar_it_starts() {
    // Bars 2 and 3 are frozen in a song of 8: the writer has bars 0..2
    // and 4..8. A note exactly on a bar line is in the bar after the line.
    let mut t = Track::new(1, "t", Instrument::Kit);
    t.clips.push(Clip {
        at: 2,
        bars: 2,
        notes: vec![note(5)].into(),
        frozen: true,
    });
    let edges = [
        (0, true),
        (2 * BAR_TICKS - 1, true),
        (2 * BAR_TICKS, false),
        (4 * BAR_TICKS - 1, false),
        (4 * BAR_TICKS, true),
        (8 * BAR_TICKS - 1, true),
        (8 * BAR_TICKS, false),
    ];
    let written: Arc<[Note]> = edges.iter().map(|(at, _)| note(*at)).collect();
    t.write(&written, 8);
    let heard: Vec<u32> = t.notes().iter().map(|n| n.at).collect();
    let mut want: Vec<u32> = edges
        .iter()
        .filter(|(_, kept)| *kept)
        .map(|(at, _)| *at)
        .collect();
    want.push(2 * BAR_TICKS + 5);
    want.sort_unstable();
    assert_eq!(
        heard, want,
        "the frozen note and the written ones outside its bars"
    );
    let open: Vec<(u32, u32, Vec<u32>)> = t
        .clips
        .iter()
        .filter(|c| !c.frozen)
        .map(|c| (c.at, c.bars, c.notes.iter().map(|n| n.at).collect()))
        .collect();
    let second = vec![0, 4 * BAR_TICKS - 1];
    assert_eq!(
        open,
        [(0, 2, vec![0, 2 * BAR_TICKS - 1]), (4, 4, second)],
        "each counted from its own start"
    );
}

// ---- the song ----

#[test]
fn every_bar_of_the_form_gets_the_chord_its_section_walks_to() {
    let mut s = song("minor", 0);
    s.progressions = vec![vec![0, 5, 3], vec![4], Vec::new()];
    s.chord_bars = 2;
    s.form = vec![
        section("a", 7, 0),
        section("b", 3, 1),
        section("empty", 2, 2),
        section("none", 0, 0),
        section("wraps", 2, 4),
    ];
    s.lay_chords();
    let a = [0, 0, 5, 5, 3, 3, 0];
    let want: Vec<i32> = [&a[..], &[4, 4, 4], &[0, 0], &[4, 4]].concat();
    assert_eq!(s.chords, want, "each section starts its progression over");
    assert_eq!(s.bars(), 14);
    assert_eq!(
        s.seconds(),
        14.0 * 4.0 * 0.5,
        "bars of four beats at 120 a minute"
    );

    // A chord lasts at least a bar, and a song with no progressions sits
    // on its tonic.
    s.chord_bars = 0;
    s.lay_chords();
    assert_eq!(s.chords[..7], [0, 5, 3, 0, 5, 3, 0]);
    s.progressions.clear();
    s.lay_chords();
    assert_eq!(s.chords, [0; 14]);
    s.form.clear();
    s.lay_chords();
    assert_eq!((s.bars(), s.seconds()), (0, 0.0));
}

#[test]
fn a_song_lasts_a_finite_time_at_any_tempo() {
    let mut s = song("major", 0);
    s.chords = vec![0; 8];
    for bpm in [0.0, -120.0, f32::NAN, f32::INFINITY, 1e-9, 60.0, 999.0] {
        s.bpm = bpm;
        let secs = s.seconds();
        assert!(secs.is_finite() && secs >= 0.0, "{bpm} bpm: {secs} s");
    }
    s.bpm = 60.0;
    assert_eq!(s.seconds(), 32.0);
}

#[test]
fn every_bar_is_in_one_section_and_bars_past_the_form_in_none() {
    let mut s = song("major", 0);
    assert!(s.section_at(0).is_none(), "no form, no section");
    s.form = vec![
        section("a", 3, 0),
        section("skip", 0, 0),
        section("b", 5, 0),
    ];
    let mut bar = 0;
    for sec in &s.form {
        for inside in 0..sec.bars {
            let (found, at) = s.section_at(bar).expect("inside the form");
            assert_eq!(
                (found.name.as_str(), at),
                (sec.name.as_str(), inside),
                "bar {bar}"
            );
            bar += 1;
        }
    }
    assert!(s.section_at(8).is_none() && s.section_at(u32::MAX).is_none());
    // Sections longer than the numbers hold do not wrap round.
    s.form = vec![section("long", u32::MAX, 0), section("more", u32::MAX, 0)];
    assert_eq!(
        s.section_at(u32::MAX - 1)
            .map(|(sec, at)| (sec.name.as_str(), at)),
        Some(("long", u32::MAX - 1))
    );
    assert_eq!(
        s.section_at(u32::MAX).map(|(sec, _)| sec.name.as_str()),
        Some("more")
    );
}

#[test]
fn chords_are_named_as_a_player_would_call_them() {
    let mut s = song("major", 0);
    s.chords = (0..7).collect();
    let names: Vec<String> = (0..7).map(|bar| s.chord_name(bar)).collect();
    assert_eq!(names, ["C", "Dm", "Em", "F", "G", "Am", "Bdim"]);
    assert_eq!(s.chord_tones(4), [7, 11, 2], "G B D");
    assert_eq!(s.chord_name(99), "C", "past the song: the tonic's chord");
    assert_eq!(s.key_name(), "C");

    let mut s = song("minor", 9);
    s.chords = vec![3, 2];
    s.tracks.push(Track::new(1, "t", Instrument::Kit));
    assert_eq!(
        (s.chord_name(0), s.chord_name(1)),
        ("Dm".to_string(), "C".to_string())
    );
    assert_eq!(
        s.key_name(),
        "Am",
        "the key, whatever the first bar's chord"
    );
    assert_eq!(
        (s.chords.len(), s.tracks.len()),
        (2, 1),
        "asking changes nothing"
    );

    let mut s = song("harmonic", 0);
    s.chords = vec![2];
    assert_eq!(
        s.chord_name(0),
        "Eb+",
        "the raised seventh makes it augmented"
    );
    assert_eq!(s.degree(6), 11);
    assert_eq!(s.degree(-1), -1);
}

#[test]
fn chord_tones_are_pitch_classes_for_any_key_chord_and_scale() {
    let wild = [
        i32::MIN,
        i32::MIN + 1,
        -13,
        -1,
        0,
        1,
        11,
        12,
        1000,
        i32::MAX - 2,
        i32::MAX,
    ];
    for (name, _) in SCALES {
        for key in wild {
            let mut s = song(name, key);
            s.chords = wild.to_vec();
            for bar in 0..wild.len() + 1 {
                let tones = s.chord_tones(bar);
                assert!(
                    tones.iter().all(|t| (0..12).contains(t)),
                    "{name} key {key} bar {bar}: {tones:?}"
                );
                assert!(!s.chord_name(bar).is_empty());
            }
            assert!(!s.key_name().is_empty());
        }
    }
    // Inside the range a song uses, a key moves every tone by itself.
    for key in -24..24 {
        let (mut a, mut b) = (song("dorian", 0), song("dorian", key));
        a.chords = vec![-9, -1, 0, 4, 13];
        b.chords = a.chords.clone();
        for bar in 0..5 {
            let moved = a.chord_tones(bar).map(|t| (t + key).rem_euclid(12));
            assert_eq!(b.chord_tones(bar), moved);
        }
    }
}

#[test]
fn band_members_and_tracks_are_found_by_what_names_them() {
    let mut s = song("major", 0);
    for (by, role, plays) in [
        (By::Wheels, "bass", true),
        (By::Grammar, "bass", false),
        (By::Field, "air", true),
    ] {
        s.band.push(Member {
            by,
            role: role.to_string(),
            instrument: Instrument::Kit,
            plays,
        });
    }
    assert_eq!(By::default(), By::Wheels);
    assert_eq!(s.member(By::Grammar, "bass").map(|m| m.plays), Some(false));
    assert_eq!(s.member(By::Wheels, "bass").map(|m| m.plays), Some(true));
    assert!(s.member(By::Field, "bass").is_none() && s.member(By::Wheels, "").is_none());

    s.tracks = vec![
        Track::new(5, "five", Instrument::Kit),
        Track::new(9, "nine", Instrument::Kit),
    ];
    assert_eq!(s.track(9).map(|t| t.name.as_str()), Some("nine"));
    assert!(s.track(6).is_none() && s.track_mut(6).is_none());
    s.track_mut(5).expect("track 5").pan = -1.0;
    assert_eq!(s.track(5).map(|t| t.pan), Some(-1.0));
}

#[test]
fn the_words_for_who_plays_name_every_flag_once() {
    let mut all = 0u8;
    let mut words = BTreeSet::new();
    for (flag, word) in parts::WORDS {
        assert_eq!(flag.count_ones(), 1, "{word} is one flag");
        assert_eq!(all & flag, 0, "{word}'s flag is its own");
        assert!(words.insert(word), "{word} is one word");
        all |= flag;
    }
    assert_eq!(all, u8::MAX, "every flag has a word");
    let players = parts::DRUMS | parts::RIFF | parts::LEAD | parts::PAD | parts::BASS;
    assert_eq!(parts::ALL, players);
    assert_eq!(
        parts::ALL & (parts::HALF | parts::OPEN | parts::RUSH),
        0,
        "ways of playing are not players"
    );
}

#[test]
fn the_longest_song_fits_its_ticks_in_the_numbers() {
    let bars = u64::from(MAX_SECTION_BARS) * MAX_SECTIONS as u64;
    assert!(bars * u64::from(BAR_TICKS) < u64::from(u32::MAX));
    assert!((0..=127).contains(&MAX_KEY));
}
