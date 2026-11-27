//! The themes a phrase writes for itself: the same for the same song, new
//! for every theme number, and always lines a song can hold.

use super::{any_fresh, any_line, between, chain, line, rest, strike, ways};
use crate::fresh::{MAX_DEPTH, MAX_LEAP, MAX_SPAN, arp, chug_riff, chug_theme, walk};
use crate::{Fresh, Instrument, Line, Link, Loud, MAX_NOTES, Speed, Turn, WHEEL_STEPS, Writes};
use seed::Rng;
use std::borrow::Cow;

#[test]
fn a_walk_stays_in_its_span_and_steps_no_wider_than_its_leap() {
    for seed in 0..400 {
        let r = &mut Rng::new(seed);
        let (leap, span) = (between(r, 1, 12), between(r, 0, 48));
        let mut notes = vec![9; 40];
        walk(r, leap as i8, span as i8, &mut notes);
        assert!([5, 7, 8, 9, 11, 12].contains(&notes.len()));
        assert_eq!(notes[0], 0, "a walk starts at home");
        assert!(
            notes
                .iter()
                .all(|d| (-span / 2..=span).contains(&i32::from(*d))),
            "{notes:?}"
        );
        // The last steps lean a degree towards home.
        for w in notes.windows(2) {
            assert!(
                (i32::from(w[1]) - i32::from(w[0])).abs() <= leap + 1,
                "{notes:?}"
            );
        }
    }
}

#[test]
fn an_arpeggio_is_three_to_seven_chord_tones() {
    for seed in 0..200 {
        let mut notes = vec![1; 20];
        arp(&mut Rng::new(seed), &mut notes);
        assert!((3..=7).contains(&notes.len()));
        assert!(
            notes.iter().all(|d| [0, 2, 4, 7, 9, 11].contains(d)),
            "{notes:?}"
        );
    }
}

#[test]
fn a_chug_riff_is_pulses_from_an_accented_chug() {
    let riff = Instrument::Riff;
    let chug = riff.stroke_of('c').unwrap();
    let rings = [riff.stroke_of('o').unwrap(), riff.stroke_of('p').unwrap()];
    let mut rung = 0;
    for seed in 0..200 {
        let (mut steps, mut notes) = (vec![rest(1); 3], vec![5; 9]);
        chug_theme(&mut Rng::new(seed), &mut steps, &mut notes);
        assert!([11, 13, 15, 17, 19, 23].contains(&steps.len()));
        assert!(
            steps.iter().all(|s| s.len == 24),
            "a chug's step is a sixteenth"
        );
        assert_eq!(
            steps[0],
            crate::Step {
                len: 24,
                hit: Some(crate::Hit::new(chug, Loud::Accent))
            }
        );
        assert!((3..=5).contains(&notes.len()) && notes[0] == 0, "{notes:?}");
        // Chugs, and perhaps one ringing chord or squeal to end on.
        let ring: Vec<usize> = (0..steps.len())
            .filter(|k| steps[*k].hit.is_some_and(|h| h.stroke != chug))
            .collect();
        if let [at] = ring[..] {
            assert_eq!(at, steps.len() - 3);
            assert!(rings.contains(&steps[at].hit.unwrap().stroke));
            assert!(
                steps[at + 1..].iter().all(|s| s.hit.is_none()),
                "the chord rings"
            );
            rung += 1;
        } else {
            assert!(ring.is_empty());
        }
    }
    assert!(rung > 20 && rung < 180);
    // Any length asked for is kept within a wheel's.
    for len in [0, 3, 4, 10, WHEEL_STEPS, 500] {
        let mut steps = Vec::new();
        chug_riff(&mut Rng::new(len as u64), len, &mut steps);
        assert_eq!(steps.len(), len.clamp(4, WHEEL_STEPS));
    }
}

#[test]
fn a_writer_writes_the_same_theme_for_the_same_song_and_a_new_one_for_the_next() {
    let writers = [
        Writes::Chug { stream: 3 },
        Writes::Arp { stream: 3 },
        Writes::Walk {
            stream: 3,
            leap: 3,
            span: 9,
        },
    ];
    for w in &writers {
        let write = |seed, theme| {
            let (mut steps, mut notes) = (vec![strike(7, 7)], vec![99]);
            let own = w.write(seed, theme, &mut steps, &mut notes);
            // Only a chug writes steps: any other leaves the written ones.
            assert_eq!(own, matches!(w, Writes::Chug { .. }));
            assert!(own || steps == [strike(7, 7)]);
            (steps, notes)
        };
        let themes: Vec<_> = (0..30).map(|t| write(5, t)).collect();
        assert_eq!(themes[4], write(5, 4));
        let different = (0..30)
            .filter(|i| !themes[..*i].contains(&themes[*i]))
            .count();
        assert!(different >= 15, "{w:?} wrote {different} themes of 30");
        assert_ne!(
            themes,
            (0..30).map(|t| write(6, t)).collect::<Vec<_>>(),
            "another song"
        );
    }
}

#[test]
fn a_repeat_plays_each_note_of_its_writer_again() {
    for rep in 0..=40u8 {
        let of = Writes::Walk {
            stream: 1,
            leap: 2,
            span: 7,
        };
        let (mut steps, mut plain) = (Vec::new(), Vec::new());
        of.write(8, u64::from(rep), &mut steps, &mut plain);
        let mut notes = vec![3; 50];
        let repeat = Writes::Repeat {
            rep,
            of: Box::new(of),
        };
        assert!(!repeat.write(8, u64::from(rep), &mut steps, &mut notes));
        let times = usize::from(rep.max(1));
        let want: Vec<i8> = plain
            .iter()
            .flat_map(|d| vec![*d; times])
            .take(MAX_NOTES)
            .collect();
        assert_eq!(notes, want, "{rep} times");
    }
}

#[test]
fn a_writer_out_of_bounds_is_refused() {
    let walk = |leap, span| Writes::Walk {
        stream: 0,
        leap,
        span,
    };
    assert_eq!(walk(1, 0).check(), Ok(()));
    assert_eq!(walk(MAX_LEAP, MAX_SPAN).check(), Ok(()));
    for (leap, span) in [
        (0, 7),
        (MAX_LEAP + 1, 7),
        (-1, 7),
        (2, -1),
        (2, MAX_SPAN + 1),
    ] {
        assert!(
            walk(leap, span).check().is_err(),
            "a walk of leap {leap} and span {span}"
        );
    }
    let repeats = |n: usize, rep| {
        (0..n).fold(Writes::Arp { stream: 0 }, |of, _| Writes::Repeat {
            rep,
            of: Box::new(of),
        })
    };
    assert_eq!(repeats(MAX_DEPTH, 2).check(), Ok(()));
    assert!(repeats(MAX_DEPTH + 1, 2).check().is_err());
    assert!(repeats(1, 0).check().is_err());
    assert!(
        Writes::Repeat {
            rep: 1,
            of: Box::new(walk(0, 0))
        }
        .check()
        .is_err()
    );
}

#[test]
fn a_theme_is_a_change_of_the_written_line_and_a_line_a_song_takes() {
    for seed in 0..200 {
        let r = &mut Rng::new(seed);
        let (fresh, written) = (any_fresh(r), any_line(r));
        assert_eq!(fresh.writes.check(), Ok(()));
        let mut out = Line::room();
        let room = (out.steps.as_ptr(), out.notes.as_ptr());
        for theme in 0..20 {
            fresh.write(&written, seed, theme, &mut out);
            assert_eq!((out.turn, out.speed), (written.turn, written.speed));
            assert!(
                (1..=WHEEL_STEPS).contains(&out.steps.len()) && out.steps.iter().all(|s| s.len > 0)
            );
            assert!((1..=MAX_NOTES).contains(&out.notes.len()));
            let chugs = matches!(fresh.writes, Writes::Chug { .. });
            let want = fresh.stroke;
            if !chugs {
                // New notes on the written steps (every hit as the stroke asked for).
                assert_eq!(out.steps.len(), written.steps.len());
                for (a, b) in out.steps.iter().zip(&written.steps) {
                    assert_eq!((a.len, a.hit.is_some()), (b.len, b.hit.is_some()));
                    assert_eq!(
                        a.hit.map(|h| h.stroke),
                        b.hit.map(|h| want.unwrap_or(h.stroke))
                    );
                }
            }
            if let Some(stroke) = want {
                assert!(
                    out.steps
                        .iter()
                        .filter_map(|s| s.hit)
                        .all(|h| h.stroke == stroke)
                );
            }
            // Its notes are number `base + theme` of its writer's.
            let (mut steps, mut notes) = (Vec::new(), Vec::new());
            let number = fresh.base.wrapping_add(theme);
            fresh.writes.write(seed, number, &mut steps, &mut notes);
            assert_eq!(out.notes, notes);
        }
        assert_eq!(
            (out.steps.as_ptr(), out.notes.as_ptr()),
            room,
            "a theme is written in place"
        );
    }
}

#[test]
fn a_phrases_ways_go_on_as_its_themes_after_the_ones_written_down() {
    let mut first = line(vec![strike(24, 0), rest(24), strike(48, 1)]);
    (first.turn, first.speed) = (Turn::Free, Speed { num: 3, den: 2 });
    let second = line(vec![strike(96, 2)]);
    let mut p = ways(vec![first.clone(), second.clone()]);
    // Written down: the way itself, borrowed. Past them, with no writer: none.
    assert!(matches!(p.line(1, 1), Some(Cow::Borrowed(l)) if *l == second));
    assert_eq!(p.line(1, 2), None);
    // Theme `t` is number `base + t` of the writer's dice, wrapping past
    // the last number: here themes 0 to 5 are numbers MAX - 5 to MAX, and
    // theme 6 is number 0.
    let writes = Writes::Arp { stream: 2 };
    let fresh = Fresh {
        base: u64::MAX - 5,
        writes: writes.clone(),
        stroke: None,
    };
    p.fresh = Some(fresh.clone());
    let number = |writes: &Writes, n: u64| {
        let (mut steps, mut notes) = (Vec::new(), Vec::new());
        writes.write(1, n, &mut steps, &mut notes);
        notes
    };
    for way in 2..40u64 {
        let got = p.line(1, way as usize);
        assert!(matches!(got, Some(Cow::Owned(_))));
        let got = got.unwrap();
        let n = if way < 6 { u64::MAX - 5 + way } else { way - 6 };
        assert_eq!(got.notes, number(&writes, n), "theme {way}");
        assert_eq!(
            (&got.steps, got.turn, got.speed),
            (&first.steps, first.turn, first.speed)
        );
    }
    // The numbers are themes of their own, and so are another stream's
    // and another song's.
    let themes = |writes: &Writes, seed| -> Vec<Vec<i8>> {
        (0..20)
            .map(|n| {
                let (mut steps, mut notes) = (Vec::new(), Vec::new());
                writes.write(seed, n, &mut steps, &mut notes);
                notes
            })
            .collect()
    };
    let ours = themes(&writes, 1);
    assert!(ours.windows(2).filter(|w| w[0] != w[1]).count() >= 15);
    assert_ne!(ours, themes(&Writes::Arp { stream: 3 }, 1));
    assert_ne!(ours, themes(&writes, 2));
    let mut out = Line::room();
    assert!(p.line_into(1, 0, &mut out) && out == first);
    // A phrase that is no line has no line to give, written down or not.
    let mut links = chain(&[Link::to(0)]);
    links.fresh = Some(fresh);
    assert_eq!((links.line(1, 0), links.line(1, 5)), (None, None));
    assert!(!links.line_into(1, 0, &mut out) && !links.line_into(1, 5, &mut out));
}
