//! The reading of a round: what each part plays, where a line's hand is,
//! and the notes that come out.

use super::{
    any_line, any_song, chain, line, notes_of, phrase, played_line, rest, solo, strike, tone,
    tones_of, ways,
};
use crate::Way;
use crate::unfold::{
    Hand, MAX_PLAYED, MOST_VISITED, Note, Scratch, VISITED, chord_at, chords_into, line_into,
    origin, playing, reach, timeline_chord, unfold,
};
use crate::{
    Body, Cell, Change, Chord, Fit, Grow, Hit, Instrument, Layer, Line, Link, Loud, MAX_DEPTH,
    MAX_LINKS, Manner, Part, Phrase, Pick, Played, Quality, Section, Song, Speed, Step, Tie, Tone,
    Turn,
};
use seed::Rng;

/// The riff the transforms are heard on: two beats, three notes and a rest.
fn riff() -> Line {
    line(vec![tone(48, 0), tone(24, 2), rest(24), tone(96, 4)])
}

/// The riff as a bass plays it through one bar under `played`.
fn riff_played(played: Played) -> Vec<(u64, u16, i8)> {
    let link = Link {
        played,
        ..Link::to(0)
    };
    let song = solo(Instrument::Bass, vec![ways(vec![riff()])], link, 1);
    assert_eq!(song.check(), Ok(()));
    let l = played_line(&song, 0, 0, 0);
    assert_eq!(l.ticks(), 384, "a played line lasts as long as its section");
    tones_of(&l)
}

#[test]
fn a_link_plays_its_phrase_transformed() {
    let p = Played::AS_WRITTEN;
    // Twice in the bar, as written.
    let twice = [
        (0, 48, 0),
        (48, 24, 2),
        (96, 96, 4),
        (192, 48, 0),
        (240, 24, 2),
        (288, 96, 4),
    ];
    assert_eq!(riff_played(Played { times: 2, ..p }), twice);
    // Twice as long a step up; half as long a step down.
    let slow = riff_played(Played { stretch: 1, ..p });
    assert_eq!(slow, [(0, 96, 0), (96, 48, 2), (192, 192, 4)]);
    let fast = riff_played(Played { stretch: -1, ..p });
    assert_eq!(fast.len(), 12);
    assert_eq!(
        fast[..4],
        [(0, 24, 0), (24, 12, 2), (48, 48, 4), (96, 24, 0)]
    );
    // Scale steps up; upside down about its first note.
    let up: Vec<i8> = riff_played(Played { shift: 2, ..p })
        .iter()
        .map(|n| n.2)
        .collect();
    assert_eq!(up[..3], [2, 4, 6]);
    let down: Vec<i8> = riff_played(Played { upside: true, ..p })
        .iter()
        .map(|n| n.2)
        .collect();
    assert_eq!(down[..3], [0, -2, -4]);
    // Backwards: each note ends where it began, counted from the end.
    let back = riff_played(Played {
        backwards: true,
        ..p
    });
    assert_eq!(back[..3], [(0, 96, 4), (120, 24, 2), (144, 48, 0)]);
    // Tremolo: every note longer than a sixteenth picked in sixteenths.
    let song = solo(
        Instrument::Bass,
        vec![ways(vec![riff()])],
        Link {
            played: Played { tremolo: true, ..p },
            ..Link::to(0)
        },
        1,
    );
    let picked = notes_of(&played_line(&song, 0, 0, 0));
    let first: Vec<(u64, u16, Loud)> = picked
        .iter()
        .take(7)
        .map(|n| (n.0, n.1, n.2.loud))
        .collect();
    assert_eq!(
        first,
        [
            (0, 24, Loud::Plain),
            (24, 24, Loud::Soft),
            (48, 24, Loud::Plain),
            (96, 24, Loud::Plain),
            (120, 24, Loud::Soft),
            (144, 24, Loud::Soft),
            (168, 24, Loud::Soft),
        ]
    );
}

#[test]
fn a_shift_moves_each_kind_of_tone_its_own_way() {
    let hit = |tone| Step {
        len: 96,
        hit: Some(Hit {
            stroke: 3,
            loud: Loud::Plain,
            tone,
        }),
    };
    let tones = vec![
        hit(Tone::Chord { n: 1, alter: 0 }),
        hit(Tone::Chord { n: 5, alter: 1 }),
        hit(Tone::Full {
            octave: 1,
            power: true,
        }),
        hit(Tone::Loop),
    ];
    let link = Link {
        played: Played {
            shift: 1,
            ..Played::AS_WRITTEN
        },
        ..Link::to(0)
    };
    let read = |instrument| {
        let song = solo(instrument, vec![ways(vec![line(tones.clone())])], link, 1);
        notes_of(&played_line(&song, 0, 0, 0))
            .iter()
            .map(|n| n.2.tone)
            .collect::<Vec<Tone>>()
    };
    // A tone of the chord moves by tones, from the seventh to the next
    // root; the whole chord stays; a pitched part's note of the loop is
    // its scale step.
    assert_eq!(
        read(Instrument::Bass),
        [
            Tone::Chord { n: 3, alter: 0 },
            Tone::Chord { n: 8, alter: 1 },
            Tone::Full {
                octave: 1,
                power: true
            },
            Tone::Step { step: 1, alter: 0 },
        ]
    );
    // A drum is tuned up, and keeps its stroke.
    assert_eq!(read(Instrument::Kit)[3], Tone::Shift(1));
}

#[test]
fn a_plain_line_plays_as_it_is_and_any_other_cell_is_read_through_its_section() {
    for seed in 0..120 {
        let song = any_song(seed);
        let mut scratch = Scratch::new();
        for round in [0, 1, 7] {
            for (k, section) in song.sections.iter().enumerate() {
                let total = u64::from(section.bars) * u64::from(song.bar);
                for (i, part) in song.parts.iter().enumerate() {
                    let cell = section.cells[part.tie.map_or(i, |t| t.part)];
                    let mut out = Line::room();
                    let before = (out.steps.as_ptr(), out.steps.capacity(), out.notes.as_ptr());
                    let read = line_into(&song, round, k, i, &mut scratch, &mut out);
                    let what = format!("seed {seed} round {round} section {k} part {i}");
                    let Some(link) = cell.plays else {
                        assert_eq!(read, None, "{what}: a silent cell plays");
                        continue;
                    };
                    let (ph, way) = read.unwrap();
                    assert_eq!(ph, link.phrase, "{what}");
                    let p = &song.phrases[ph];
                    let wheel = cell.ends.is_none()
                        && link.plain()
                        && p.grow.is_none()
                        && p.carry.is_none()
                        && p.line(song.seed, way).is_some();
                    if wheel {
                        assert_eq!(Some(&out), p.line(song.seed, way).as_deref(), "{what}");
                    } else {
                        assert_eq!(out.ticks(), total, "{what}");
                        assert_eq!((out.turn, out.speed), (Turn::WithSection, Speed::SAME));
                    }
                    assert!(
                        out.steps.len() <= MAX_PLAYED && !out.notes.is_empty(),
                        "{what}"
                    );
                    // Nothing was allocated for it, and it is the same read again afresh.
                    let after = (out.steps.as_ptr(), out.steps.capacity(), out.notes.as_ptr());
                    assert_eq!(before, after, "{what}: the line's room was not enough");
                    assert_eq!(playing(&song, round, k, i), Some((ph, way, out)), "{what}");
                }
            }
        }
    }
}

#[test]
fn the_notes_of_a_section_are_in_part_order_inside_it_and_the_same_every_time() {
    for seed in 0..120 {
        let song = any_song(seed);
        for round in [0, 3] {
            for (k, section) in song.sections.iter().enumerate() {
                let total = f64::from(section.bars) * f64::from(song.bar);
                let notes = unfold(&song, round, k);
                assert_eq!(notes, unfold(&song, round, k));
                for pair in notes.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    assert!(
                        a.part < b.part || (a.part == b.part && a.at <= b.at),
                        "seed {seed}"
                    );
                }
                for n in &notes {
                    let part = &song.parts[n.part];
                    assert!(
                        (0.0..total).contains(&n.at),
                        "seed {seed}: a note at {}",
                        n.at
                    );
                    assert!(n.len >= 0.0 && n.key == song.key(round));
                    assert!(!matches!(n.tone, Tone::Loop) || !part.instrument.pitched());
                    if !part.instrument.pitched() {
                        assert_eq!(n.degree, 0);
                    }
                    if let Some(Tie {
                        stroke: Some(s), ..
                    }) = part.tie
                    {
                        assert_eq!(n.stroke, s);
                    }
                }
                // A part whose cell is silent has no notes.
                for (i, part) in song.parts.iter().enumerate() {
                    let from = part.tie.map_or(i, |t| t.part);
                    if section.cells[from].plays.is_none() {
                        assert!(notes.iter().all(|n| n.part != i), "seed {seed}");
                    }
                }
            }
        }
        assert!(unfold(&song, 0, song.sections.len()).is_empty());
    }
}

/// A song of `sections` one-bar sections in which one part plays phrase 0.
fn bars(instrument: Instrument, l: Line, sections: usize) -> Song {
    let mut song = solo(instrument, vec![ways(vec![l])], Link::to(0), 1);
    song.sections = vec![song.sections[0].clone(); sections];
    song
}

#[test]
fn a_free_line_turns_on_the_songs_clock_and_a_sections_own_starts_with_it() {
    // Thirteen sixteenths, struck on the first: free, it never restarts.
    let mut l = line(vec![rest(24); 13]);
    l.steps[0] = strike(24, 0);
    l.turn = Turn::Free;
    let song = bars(Instrument::Kit, l.clone(), 3);
    let mut heard = Vec::new();
    for round in 0..2 {
        for k in 0..3 {
            let start = song.section_start(round, k);
            heard.extend(unfold(&song, round, k).iter().map(|n| start + n.at as u64));
        }
    }
    let want: Vec<u64> = (0..)
        .map(|turn| turn * 312)
        .take_while(|t| *t < 2 * 3 * 384)
        .collect();
    assert_eq!(heard, want);
    // With its section, it starts again on every downbeat.
    l.turn = Turn::WithSection;
    let song = bars(Instrument::Kit, l, 3);
    for k in 0..3 {
        let at: Vec<f64> = unfold(&song, 1, k).iter().map(|n| n.at).collect();
        assert_eq!(at, [0.0, 312.0]);
    }
    assert_eq!(origin(song.phrases[0].ways[0].line().unwrap(), 99), 99);
    assert_eq!(origin(&Line::room(), 99), 0);
}

#[test]
fn a_free_line_comes_back_from_a_detour_where_it_would_have_been() {
    // Thirteen steps of 40 ticks against bars of 384: the part plays
    // another phrase for a section and returns part-way round, in the same
    // places of its note loop as if it had never stopped.
    let mut l = line(vec![strike(40, 0); 13]);
    l.turn = Turn::Free;
    l.notes = vec![0, 1, 2, 3, 4];
    let straight = bars(Instrument::Marimba, l, 3);
    let mut detour = straight.clone();
    detour
        .phrases
        .push(ways(vec![line(vec![strike(96, 0); 4])]));
    detour.sections[1].cells[0] = Cell::to(1);
    assert_eq!((straight.check(), detour.check()), (Ok(()), Ok(())));
    for round in 0..3 {
        let back = unfold(&detour, round, 2);
        assert!(back.len() >= 9);
        assert_eq!(back, unfold(&straight, round, 2), "round {round}");
        let away: Vec<f64> = unfold(&detour, round, 1).iter().map(|n| n.at).collect();
        assert_eq!(away, [0.0, 96.0, 192.0, 288.0]);
    }
    // 768 ticks in, the hand is 248 ticks round its 520: the next step is at 280.
    assert_eq!(unfold(&detour, 0, 2)[0].at, 32.0);
}

#[test]
fn the_note_loop_moves_a_place_a_written_hit() {
    // Three hits a turn against five notes: rhythm and melody are two loops.
    let mut l = line(vec![strike(96, 0), strike(96, 0), rest(96), strike(96, 0)]);
    l.turn = Turn::Free;
    l.notes = vec![0, 1, 2, 3, 4];
    let mut song = bars(Instrument::Bass, l, 2);
    song.parts[0].octave = 1;
    let mut heard = Vec::new();
    for round in 0..3 {
        for k in 0..2 {
            for n in unfold(&song, round, k) {
                assert_eq!(n.degree, 7 + heard.len() as i32 % 5);
                heard.push(n.tone);
            }
        }
    }
    assert_eq!(heard.len(), 18);
    for (i, t) in heard.iter().enumerate() {
        assert_eq!(
            *t,
            Tone::Step {
                step: (i % 5) as i8,
                alter: 0
            }
        );
    }
}

#[test]
fn a_hand_is_on_the_first_step_at_or_after_its_tick() {
    for seed in 0..300 {
        let r = &mut Rng::new(seed);
        let l = any_line(r);
        let (num, den) = (u64::from(l.speed.num), u64::from(l.speed.den));
        // Walked step by step from the origin, the hand passes every step
        // in turn; found by tick, it is where the walk first reaches it.
        let mut walked = Hand::at(&l, 0);
        assert_eq!(walked, Hand::default());
        let mut since = 0;
        let (mut hits, mut ticks) = (0, 0);
        for _ in 0..3 * l.steps.len() {
            // The hand's step starts at song tick `at x den / num`.
            let starts = walked.at * den;
            while since * num <= starts {
                assert_eq!(Hand::at(&l, since), walked, "seed {seed} tick {since}");
                since += 1 + r.below(40) as u64;
            }
            assert_eq!((walked.at, walked.place(&l)), (ticks, hits), "seed {seed}");
            assert_eq!(walked.tick(&l, 1000), 1000.0 + starts as f64 / num as f64);
            let step = l.steps[walked.step];
            hits += u64::from(step.hit.is_some());
            ticks += u64::from(step.len);
            walked.next(&l);
        }
        assert_eq!(walked.turn, 3);
    }
}

#[test]
fn the_same_phrase_takes_the_same_way_all_round_and_a_fresh_one_draws_again() {
    let a = line(vec![tone(96, 0)]);
    let b = line(vec![tone(96, 1)]);
    let two = ways(vec![a, b]);
    let steps = |song: &Song, round| -> Vec<i8> {
        tones_of(&played_line(song, round, 0, 0))
            .iter()
            .map(|n| n.2)
            .collect()
    };
    // The same all round: the phrase's way of the round, four times.
    let same = solo(
        Instrument::Bass,
        vec![two.clone(), chain(&[Link::to(0); 4])],
        Link::to(1),
        1,
    );
    let mut ways_heard = [false; 2];
    // And in another section playing it in the same round, that way again.
    let mut same = same;
    same.sections.push(same.sections[0].clone());
    for round in 0..12 {
        let way = same.phrases[0].way(same.seed, round);
        assert_eq!(steps(&same, round), [way as i8; 4], "round {round}");
        let again = tones_of(&played_line(&same, round, 1, 0));
        assert!(again.iter().all(|n| n.2 == way as i8) && again.len() == 4);
        ways_heard[way] = true;
    }
    assert_eq!(ways_heard, [true; 2]);
    // Always one way.
    let fixed = Link {
        pick: Pick::Fixed(1),
        ..Link::to(0)
    };
    let song = solo(
        Instrument::Bass,
        vec![two.clone(), chain(&[fixed; 4])],
        Link::to(1),
        1,
    );
    assert!((0..12).all(|round| steps(&song, round) == [1; 4]));
    // Afresh at each occurrence: both ways within a bar of sixteen, but
    // never a way that is never chosen.
    let fresh = Link {
        pick: Pick::Fresh,
        played: Played {
            stretch: -2,
            ..Played::AS_WRITTEN
        },
        ..Link::to(0)
    };
    let mut song = solo(
        Instrument::Bass,
        vec![two, chain(&[fresh; 16])],
        Link::to(1),
        1,
    );
    let mut mixed = 0;
    for round in 0..12 {
        let heard = steps(&song, round);
        assert_eq!(heard.len(), 16);
        mixed += usize::from(heard.contains(&0) && heard.contains(&1));
    }
    assert!(
        mixed >= 10,
        "a fresh link drew one way all bar in {} rounds of 12",
        12 - mixed
    );
    song.phrases[0].ways[0].often = 0;
    assert!((0..12).all(|round| steps(&song, round) == [1; 16]));
}

#[test]
fn a_changed_repeat_makes_one_choice_inside_it_again() {
    let two = ways(vec![line(vec![tone(96, 0)]), line(vec![tone(96, 1)])]);
    let plain = solo(
        Instrument::Bass,
        vec![two, chain(&[Link::to(0)])],
        Link::to(1),
        1,
    );
    let mut changed = plain.clone();
    changed.sections[0].cells[0].plays.as_mut().unwrap().changed = true;
    for round in 0..12 {
        let way = plain.phrases[0].way(plain.seed, round) as i8;
        let read = |song: &Song| tones_of(&played_line(song, round, 0, 0))[0].2;
        assert_eq!(
            (read(&plain), read(&changed)),
            (way, 1 - way),
            "round {round}"
        );
    }
}

#[test]
fn a_carried_phrase_is_the_same_every_round_until_it_wears() {
    let three = ways((0..3).map(|k| line(vec![tone(96, k)])).collect());
    let mut song = solo(Instrument::Bass, vec![three], Link::to(0), 1);
    let heard = |song: &Song| -> Vec<i8> {
        (0..12)
            .map(|round| tones_of(&played_line(song, round, 0, 0))[0].2)
            .collect()
    };
    // Not carried, it moves to another way every round.
    let free = heard(&song);
    assert!(free.windows(2).all(|w| w[0] != w[1]), "{free:?}");
    // Carried and never wearing: one way for ever.
    song.phrases[0].carry = Some(0.0);
    let kept = heard(&song);
    assert!(kept.windows(2).all(|w| w[0] == w[1]), "{kept:?}");
    // Wearing every round: its one choice is made again each round.
    song.phrases[0].carry = Some(1.0);
    let worn = heard(&song);
    assert_eq!(worn[0], kept[0]);
    assert!(worn.iter().skip(1).all(|w| *w != worn[0]), "{worn:?}");
    assert_eq!(worn, heard(&song));
}

#[test]
fn at_most_sixteen_choices_of_a_carried_phrase_stay_worn() {
    // Twenty choices between two notes, one made again every round.
    let two = ways(vec![line(vec![tone(12, 0)]), line(vec![tone(12, 1)])]);
    let fresh = Link {
        pick: Pick::Fresh,
        ..Link::to(0)
    };
    let mut worn = chain(&[fresh; 20]);
    worn.carry = Some(1.0);
    let song = solo(Instrument::Bass, vec![two, worn], Link::to(1), 1);
    assert_eq!(song.check(), Ok(()));
    let heard = |round| -> Vec<i8> {
        let read = tones_of(&played_line(&song, round, 0, 0));
        read.iter().take(20).map(|n| n.2).collect()
    };
    let new = heard(0);
    let worn = |round| {
        heard(round)
            .iter()
            .zip(&new)
            .filter(|(a, b)| a != b)
            .count()
    };
    assert_eq!(worn(1), 1);
    for round in 2..40 {
        assert!(worn(round) <= round.min(16) as usize, "round {round}");
        // A choice worn stays worn, or goes back when a seventeenth wears.
        assert!(worn(round).abs_diff(worn(round - 1)) <= 1, "round {round}");
    }
    assert_eq!(worn(300), 16);
}

#[test]
fn layers_sound_together_and_the_ones_that_fit_last_as_long_as_the_longest() {
    let hat = line(vec![strike(48, 1)]);
    let layer = |phrase, fit| Layer {
        link: Link::to(phrase),
        fit,
    };
    let mut song = solo(
        Instrument::Kit,
        vec![
            ways(vec![line(vec![strike(96, 0), rest(96)])]),
            ways(vec![hat]),
            phrase(Body::Layers(vec![
                layer(0, Fit::Once),
                layer(1, Fit::Longest),
            ])),
        ],
        Link::to(2),
        1,
    );
    assert_eq!(song.check(), Ok(()));
    let at = |song: &Song, stroke: u8| -> Vec<u64> {
        notes_of(&played_line(song, 0, 0, 0))
            .iter()
            .filter(|n| n.2.stroke == stroke)
            .map(|n| n.0)
            .collect()
    };
    assert_eq!(at(&song, 0), [0, 192]);
    assert_eq!(at(&song, 1), [0, 48, 96, 144, 192, 240, 288, 336]);
    assert_eq!(reach(&song, 0, Link::to(2)), 192);
    // Every layer fitting: as long as the longest of them, once.
    let Body::Layers(layers) = &mut song.phrases[2].ways[0].body else {
        panic!("not layers")
    };
    layers[0].fit = Fit::Longest;
    assert_eq!(reach(&song, 0, Link::to(2)), 192);
    assert_eq!(at(&song, 1).len(), 8);
    // Once each: the short one is not repeated.
    let Body::Layers(layers) = &mut song.phrases[2].ways[0].body else {
        panic!("not layers")
    };
    layers[0].fit = Fit::Once;
    layers[1].fit = Fit::Once;
    assert_eq!(at(&song, 1), [0, 192]);
}

#[test]
fn an_ending_takes_the_sections_last_bars() {
    let mut song = solo(
        Instrument::Kit,
        vec![
            ways(vec![line(vec![strike(96, 0), strike(96, 0)])]),
            ways(vec![line(vec![strike(48, 5), strike(48, 6)])]),
            chain(&[Link::to(0)]),
        ],
        Link::to(2),
        2,
    );
    song.sections[0].cells[0].ends = Some(Link::to(1));
    assert_eq!(song.check(), Ok(()));
    let l = played_line(&song, 0, 0, 0);
    assert_eq!(l.ticks(), 768);
    let notes = notes_of(&l);
    let (body, fill): (Vec<(u64, u16, Hit)>, Vec<_>) = notes.iter().partition(|n| n.0 < 672);
    assert_eq!(body.len(), 7);
    assert!(
        body.iter()
            .all(|n| n.2.stroke == 0 && n.0 + u64::from(n.1) <= 672)
    );
    let fill: Vec<(u64, u8)> = fill.iter().map(|n| (n.0, n.2.stroke)).collect();
    assert_eq!(fill, [(672, 5), (720, 6)]);
    // An ending longer than the section is all the section plays.
    song.sections[0].bars = 1;
    song.bar = 48;
    let l = played_line(&song, 0, 0, 0);
    assert_eq!(notes_of(&l), [(0, 48, Hit::new(5, Loud::Plain))]);
}

#[test]
fn a_growing_phrase_gains_its_cells_round_by_round() {
    let mut riff = ways(vec![line(vec![tone(96, 0)])]);
    let grow = Grow { cell: 1, most: 3 };
    riff.grow = Some(grow);
    let song = solo(
        Instrument::Bass,
        vec![riff, ways(vec![line(vec![tone(24, 5)])])],
        Link::to(0),
        4,
    );
    assert_eq!(song.check(), Ok(()));
    for round in 0..9 {
        let cells = grow.cells(round);
        assert_eq!(u64::from(reach(&song, round, Link::to(0))), 96 + 24 * cells);
        let read = tones_of(&played_line(&song, round, 0, 0));
        let first: Vec<i8> = read.iter().take(1 + cells as usize).map(|n| n.2).collect();
        let mut want = vec![5; 1 + cells as usize];
        want[0] = 0;
        assert_eq!(first, want, "round {round}");
    }
}

#[test]
fn reach_is_how_long_a_link_lasts_as_played() {
    let mut l = line(vec![tone(96, 0), rest(48)]);
    l.speed = Speed { num: 2, den: 1 };
    let song = solo(Instrument::Bass, vec![ways(vec![l])], Link::to(0), 1);
    let link = |stretch, times| Link {
        played: Played {
            stretch,
            times,
            ..Played::AS_WRITTEN
        },
        ..Link::to(0)
    };
    assert_eq!(reach(&song, 0, Link::to(0)), 72);
    assert_eq!(reach(&song, 0, link(0, 3)), 216);
    assert_eq!(reach(&song, 0, link(2, 1)), 288);
    assert_eq!(reach(&song, 0, link(-1, 2)), 72);
    assert_eq!(
        reach(&song, 0, Link::to(9)),
        0,
        "a phrase out of the song lasts nothing"
    );
}

#[test]
fn a_sections_row_of_chords_is_read_to_its_end_and_the_loop_plays_without_one() {
    let (c1, c2) = (Chord::on(1, Quality::Major), Chord::on(4, Quality::Minor));
    let row = |a: u16, b: u16| {
        phrase(Body::Chords(vec![
            Change { chord: c1, len: a },
            Change { chord: c2, len: b },
        ]))
    };
    let mut song = solo(
        Instrument::Bass,
        vec![
            ways(vec![line(vec![tone(96, 0)])]),
            row(96, 192),
            row(96, 0),
        ],
        Link::to(0),
        1,
    );
    song.sections[0].chords = Some(Link::to(1));
    song.sections.push(Section {
        chords: Some(Link::to(2)),
        ..song.sections[0].clone()
    });
    song.sections.push(Section {
        chords: None,
        ..song.sections[0].clone()
    });
    song.chords.list = vec![Chord::on(0, Quality::Scale), Chord::on(6, Quality::Scale)];
    assert_eq!(song.check(), Ok(()));
    let mut scratch = Scratch::new();
    // Again and again to the section's end.
    assert_eq!(chords_into(&song, 0, 0, &mut scratch), Some((1, 0)));
    assert_eq!(scratch.timeline(), [(0, c1), (96, c2), (288, c1)]);
    // A chord of no length lasts to the end.
    assert_eq!(chords_into(&song, 0, 1, &mut scratch), Some((2, 0)));
    assert_eq!(scratch.timeline(), [(0, c1), (96, c2)]);
    assert_eq!(chord_at(&song, 0, 1, 384, 95, &mut scratch), c1);
    assert_eq!(chord_at(&song, 0, 1, 384, 96, &mut scratch), c2);
    // No row of its own: the song's loop, by the bar it is in.
    assert_eq!(chords_into(&song, 0, 2, &mut scratch), None);
    assert!(scratch.timeline().is_empty());
    assert_eq!(chord_at(&song, 0, 2, 768, 10, &mut scratch).root, 0);
    assert_eq!(chord_at(&song, 1, 2, 768 + 1152, 10, &mut scratch).root, 6);
    assert_eq!(chords_into(&song, 0, 3, &mut scratch), None);
    // The notes are under the chord sounding as they start.
    let roots = |k| -> Vec<i8> { unfold(&song, 0, k).iter().map(|n| n.chord.root).collect() };
    assert_eq!(roots(0), [1, 4, 4, 1]);
    assert_eq!(roots(1), [1, 4, 4, 4]);
    assert_eq!(roots(2), [0; 4]);
    // A timeline's first chord sounds until the next; none: the key's own.
    assert_eq!(timeline_chord(&[(10, c1), (20, c2)], 0), c1);
    assert_eq!(timeline_chord(&[(10, c1), (20, c2)], 20), c2);
    assert_eq!(timeline_chord(&[], 5), Chord::on(0, Quality::Scale));
}

#[test]
fn a_tied_part_plays_what_its_source_plays_with_its_own_stroke() {
    let mut song = solo(
        Instrument::Bass,
        vec![ways(vec![line(vec![tone(96, 2), strike(96, 1)])])],
        Link::to(0),
        1,
    );
    let mut kick = Part::new("kick", Instrument::Kit, Manner::Groove);
    kick.tie = Some(Tie {
        part: 0,
        stroke: Some(4),
    });
    song.parts.push(kick);
    song.sections[0].cells.push(Cell::SILENT);
    assert_eq!(song.check(), Ok(()));
    assert_eq!(playing(&song, 0, 0, 1), playing(&song, 0, 0, 0));
    let notes = unfold(&song, 0, 0);
    let (riff, kick): (Vec<Note>, Vec<Note>) = notes.iter().partition(|n| n.part == 0);
    assert_eq!(riff.len(), 4);
    assert_eq!(kick.len(), 4);
    for (a, b) in riff.iter().zip(&kick) {
        assert_eq!((a.at, a.len, b.stroke, b.degree), (b.at, b.len, 4, 0));
    }
    // Nobody there: nothing plays.
    assert_eq!(playing(&song, 0, 0, 2), None);
    assert_eq!(playing(&song, 0, 1, 0), None);
}

#[test]
fn a_reading_ends_in_a_moment_however_deep_the_song_nests() {
    // Layers of layers, each played as often as a link can be, as deep as
    // phrases go: no song (check refuses it), but a reading reads anything.
    let mut phrases = vec![ways(vec![line(vec![strike(1, 0)])])];
    for k in 0..MAX_DEPTH + 2 {
        let layer = Layer {
            link: Link {
                played: Played {
                    times: u8::MAX,
                    ..Played::AS_WRITTEN
                },
                ..Link::to(k)
            },
            fit: Fit::Longest,
        };
        phrases.push(phrase(Body::Layers(vec![layer; MAX_LINKS])));
    }
    let top = phrases.len() - 1;
    let mut song = solo(Instrument::Kit, phrases, Link::to(top), 64);
    assert!(song.check().is_err());
    VISITED.set(0);
    let (_, _, l) = playing(&song, 0, 0, 0).unwrap();
    let visited = VISITED.get();
    assert!(
        visited <= MOST_VISITED,
        "a reading visited {visited} phrases"
    );
    assert!(l.steps.len() <= MAX_PLAYED);
    // A phrase that names itself, stretched beyond any song, read from
    // every side.
    let wild = Link {
        played: Played {
            stretch: 100,
            shift: 127,
            upside: true,
            backwards: true,
            tremolo: true,
            times: 0,
        },
        ..Link::to(0)
    };
    song.phrases = vec![
        chain(&[wild, Link::to(1)]),
        ways(vec![line(vec![tone(u16::MAX, 127)])]),
    ];
    if let Some(Body::Chain(links)) = song.phrases.get_mut(0).map(|p| &mut p.ways[0].body) {
        links[1].played.stretch = -100;
    }
    song.phrases[0].grow = Some(Grow { cell: 0, most: 200 });
    song.phrases[0].carry = Some(1.0);
    song.sections[0].cells[0] = Cell {
        plays: Some(wild),
        ends: Some(wild),
    };
    song.sections[0].chords = Some(wild);
    assert!(song.check().is_err());
    for round in [1, 50] {
        VISITED.set(0);
        let _ = unfold(&song, round, 0);
        let _ = reach(&song, round, wild);
        assert!(VISITED.get() <= 4 * MOST_VISITED);
    }
}

/// Every section of a song read as notes and as part 0's line, and its last
/// phrase's reach: (the phrases visited, the readings made).
fn read_all(song: &Song) -> (u64, u64) {
    VISITED.set(0);
    let mut scratch = Scratch::new();
    let mut out = Line::room();
    for k in 0..song.sections.len() {
        let _ = unfold(song, 0, k);
        let _ = line_into(song, 1, k, 0, &mut scratch, &mut out);
        let _ = chord_at(song, 1, k, 0, 5, &mut scratch);
        assert!(out.steps.len() <= MAX_PLAYED);
    }
    let _ = reach(song, 0, Link::to(song.phrases.len().saturating_sub(1)));
    // A section's notes read its chords and every part; then one part
    // again, the chords again, and the link.
    let readings = song.sections.len() as u64 * (song.parts.len() as u64 + 3) + 1;
    (VISITED.get(), readings)
}

#[test]
fn what_lasts_longer_than_a_song_is_refused_and_read_anyway() {
    let played = |stretch, times, tremolo| Played {
        stretch,
        times,
        tremolo,
        ..Played::AS_WRITTEN
    };
    let over = |phrase, played| {
        chain(&[Link {
            played,
            ..Link::to(phrase)
        }])
    };
    let slow = |step: Step, den| {
        let mut l = line(vec![step]);
        l.speed = Speed { num: 1, den };
        ways(vec![l])
    };
    let mut half = line(vec![strike(1, 0)]);
    half.speed = Speed { num: 2, den: 1 };
    let silent = Layer {
        link: Link::to(0),
        fit: Fit::Longest,
    };
    let huge = Layer {
        link: Link {
            played: played(3, 64, false),
            ..Link::to(1)
        },
        fit: Fit::Once,
    };
    let longer: Vec<(&str, Vec<Phrase>)> = vec![
        (
            "one rest at the slowest speed, three times",
            vec![slow(rest(u16::MAX), u16::MAX), over(0, played(0, 3, false))],
        ),
        (
            "a silent layer until a huge one ends",
            vec![
                ways(vec![line(vec![rest(1)])]),
                slow(rest(u16::MAX), 256),
                phrase(Body::Layers(vec![silent, huge])),
            ],
        ),
        (
            "stretches inside stretches, picked in sixteenths",
            vec![
                slow(strike(u16::MAX, 0), 256),
                over(0, played(3, 1, false)),
                over(1, played(3, 1, false)),
                over(2, played(3, 1, true)),
            ],
        ),
        (
            // Half a tick by its speed, a whole one as it is played.
            "a step shorter than a tick, stretched and repeated",
            vec![
                ways(vec![half]),
                over(0, played(3, 64, false)),
                over(1, played(3, 64, false)),
                over(2, played(3, 64, false)),
                over(3, played(3, 1, false)),
                over(4, played(3, 1, false)),
            ],
        ),
    ];
    for (what, phrases) in longer {
        let top = phrases.len() - 1;
        let song = solo(Instrument::Kit, phrases, Link::to(top), 1);
        let why = song.check().unwrap_err();
        assert!(why.contains("lasts"), "{what}: {why}");
        let back = crate::read(&crate::text(&song));
        assert!(back.is_err(), "{what}: its text is a song");
        let (visited, readings) = read_all(&song);
        assert!(
            visited <= readings * MOST_VISITED,
            "{what}: visited {visited}"
        );
    }
    // Eight phrases each of 32 layers of the one before: 32 to the eighth
    // readings of a rest, if a reading made them all.
    let mut phrases = vec![ways(vec![line(vec![rest(1)])])];
    for k in 0..8 {
        let layer = Layer {
            link: Link::to(k),
            fit: Fit::Once,
        };
        phrases.push(phrase(Body::Layers(vec![layer; MAX_LINKS])));
    }
    let (visited, readings) = read_all(&solo(Instrument::Kit, phrases, Link::to(8), 1));
    assert!(
        visited <= readings * MOST_VISITED,
        "layers of layers: {visited}"
    );
}

/// A song from a seed with up to five things in it pushed to an extreme,
/// some that a song allows and some that it does not.
fn wild_song(seed: u64) -> Song {
    let mut s = any_song(seed);
    let r = &mut Rng::new(seed ^ 0x511D);
    for _ in 0..r.below(6) {
        let ph = r.below(s.phrases.len());
        let k = r.below(s.sections.len());
        let part = r.below(s.parts.len());
        let dice = r.below(1000) as u64;
        match r.below(14) {
            0 => s.sections[k].bars = 64,
            1 => s.phrases[ph].carry = Some(*r.pick(&[1.0, 2.0, f32::NAN]).unwrap()),
            2 => {
                let cell = r.below(s.phrases.len());
                s.phrases[ph].grow = Some(Grow { cell, most: 17 });
            }
            3 => s.phrases[ph].ways.clear(),
            4 => {
                let to = r.below(s.phrases.len() + 2);
                s.sections[k].cells[part].plays = Some(Link::to(to));
            }
            5..=8 => {
                let speeds = [(1, 256), (1, u16::MAX), (u16::MAX, 1), (0, 1), (3, 7)];
                let (num, den) = *r.pick(&speeds).unwrap();
                let len = *r.pick(&[0, 1, 2, u16::MAX]).unwrap();
                for l in s.phrases[ph].ways.iter_mut().filter_map(Way::line_mut) {
                    match dice % 4 {
                        0 => l.speed = Speed { num, den },
                        1 => l.steps.iter_mut().for_each(|s| s.len = len),
                        2 => l.steps.clear(),
                        _ => l.notes.clear(),
                    }
                }
            }
            _ => {
                let times = *r.pick(&[0, 2, 64, 65, 255]).unwrap();
                let stretch = *r.pick(&[-128, -3, 3, 4, 127]).unwrap();
                let mut n = 0;
                crate::edit::each_link(&mut s, |l| {
                    n += 1;
                    if n % 3 == dice % 3 {
                        l.played.times = times;
                        l.played.stretch = stretch;
                        l.played.tremolo = dice.is_multiple_of(2);
                        l.changed = dice.is_multiple_of(5);
                    }
                });
                for w in &mut s.phrases[ph].ways {
                    if let Body::Layers(layers) = &mut w.body {
                        layers.iter_mut().for_each(|l| l.fit = Fit::Longest);
                    }
                }
            }
        }
    }
    s
}

#[test]
fn any_tree_reads_in_a_moment_whether_or_not_it_is_a_song() {
    let (mut taken, mut refused) = (0, 0);
    for seed in 0..300 {
        let song = wild_song(seed);
        if song.check().is_ok() {
            taken += 1;
        } else {
            refused += 1;
        }
        let (visited, readings) = read_all(&song);
        assert!(
            visited <= readings * MOST_VISITED,
            "seed {seed}: {visited} phrases visited in {readings} readings"
        );
    }
    assert!(
        taken > 40 && refused > 40,
        "taken {taken}, refused {refused}"
    );
}

#[test]
fn a_bar_of_more_notes_than_a_line_holds_keeps_the_first_of_them() {
    // 64 bars of sixty-fourths against a line's room: the reading stops
    // when the room is full, in order, and never past the section.
    let dense: Phrase = ways(vec![line(vec![strike(6, 0); 64])]);
    let song = solo(
        Instrument::Kit,
        vec![dense, chain(&[Link::to(0)])],
        Link::to(1),
        64,
    );
    assert_eq!(song.check(), Ok(()));
    let l = played_line(&song, 0, 0, 0);
    assert!(l.steps.len() <= MAX_PLAYED && l.hits() > MAX_PLAYED / 2);
    assert!(l.ticks() <= 64 * 384);
    let notes = notes_of(&l);
    assert!(notes.iter().enumerate().all(|(i, n)| n.0 == 6 * i as u64));
}
