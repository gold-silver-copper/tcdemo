//! The edits: each does what its gesture says, ignores a pick out of
//! range, and leaves a song that holds together.

use super::{
    LOUDS, among, any_chord, any_fresh, any_line, any_link, any_song, any_tone, between, chain,
    line, notes_of, phrase, rest, solo, strike, tone, ways,
};
use crate::edit::{self, GROWN};
use crate::unfold::{Note, unfold};
use crate::{
    Body, Cell, Change, Chord, Fit, Fresh, Grow, Hit, Instrument, KINDS, Kind, Layer, Line, Link,
    Loud, MAX_BARS, MAX_NOTES, MAX_PARTS, MAX_SECTIONS, MAX_STEPS, MAX_WAYS, Manner, Part, Phrase,
    Pick, Played, Quality, Scale, Section, Song, Speed, Step, Tie, Tone, Travel, Turn, Writes,
};
use seed::Rng;

/// A bass riff through both sections, a kit with a beat in the verse and
/// another in the peak: plain lines, so a copy plays what its original does.
fn band() -> Song {
    let mut s = Song::blank(3);
    s.parts = vec![
        Part::new("Bass", Instrument::Bass, Manner::Bass),
        Part::new("Kit", Instrument::Kit, Manner::Groove),
    ];
    let mut riff = ways(vec![line(vec![tone(96, 0), tone(48, 2), rest(48)])]);
    riff.name = "Riff".into();
    let beat = ways(vec![line(vec![strike(48, 0), strike(48, 1)])]);
    let blast = ways(vec![line(vec![strike(24, 2); 4])]);
    s.phrases = vec![riff, beat, blast];
    let verse = Section {
        kind: Kind::Verse,
        bars: 1,
        energy: 0.5,
        cells: vec![Cell::to(0), Cell::to(1)],
        chords: None,
    };
    let peak = Section {
        kind: Kind::Peak,
        cells: vec![Cell::to(0), Cell::to(2)],
        ..verse.clone()
    };
    s.sections = vec![verse, peak];
    assert_eq!(s.check(), Ok(()));
    s
}

/// What part `part` plays through a round: (section, tick, ticks, stroke, tone).
fn part_plays(song: &Song, part: usize) -> Vec<(usize, f64, f64, u8, Tone)> {
    let mut out = Vec::new();
    for k in 0..song.sections.len() {
        let notes: Vec<Note> = unfold(song, 0, k);
        out.extend(
            notes
                .iter()
                .filter(|n| n.part == part)
                .map(|n| (k, n.at, n.len, n.stroke, n.tone)),
        );
    }
    out
}

fn first_line(song: &Song) -> Line {
    song.phrases[0].ways[0].line().unwrap().clone()
}

#[test]
fn the_line_edits_change_the_line_they_name() {
    let mut s = band();
    let accent = Some(Hit::new(4, Loud::Accent));
    edit::set_step(&mut s, 0, 0, 2, accent);
    assert_eq!(
        first_line(&s).steps[2],
        Step {
            len: 48,
            hit: accent
        }
    );
    edit::move_hit(&mut s, 0, 0, 2, 0);
    assert_eq!(
        (first_line(&s).steps[0].hit, first_line(&s).steps[2].hit),
        (accent, None)
    );
    // A rest has no hit to move, and a hit does not move out of the line.
    let was = s.clone();
    edit::move_hit(&mut s, 0, 0, 2, 1);
    edit::move_hit(&mut s, 0, 0, 0, 3);
    assert_eq!(s, was);
    edit::set_step(&mut s, 0, 0, 0, None);
    assert_eq!(first_line(&s).hits(), 1);
    // A step more is a rest as long as the last; one always stays.
    edit::length(&mut s, 0, 0, 2);
    assert_eq!(first_line(&s).steps[3..], [rest(48), rest(48)]);
    edit::length(&mut s, 0, 0, -99);
    assert_eq!(first_line(&s).steps, [rest(96)]);
    edit::length(&mut s, 0, 0, i32::MAX);
    assert_eq!(first_line(&s).steps.len(), MAX_STEPS);
    edit::length(&mut s, 0, 0, i32::MIN);
    edit::length(&mut s, 0, 0, 7);
    // Hits spread as evenly as they go, each like the nearest old one.
    let ghost = Some(Hit::new(5, Loud::Ghost));
    edit::set_step(&mut s, 0, 0, 3, ghost);
    edit::spread(&mut s, 0, 0, 3);
    let hits: Vec<Option<Hit>> = first_line(&s).steps.iter().map(|x| x.hit).collect();
    assert_eq!(hits, [ghost, None, None, ghost, None, None, ghost, None]);
    edit::strokes(&mut s, 0, 0, 9);
    assert!(
        first_line(&s)
            .steps
            .iter()
            .filter_map(|x| x.hit)
            .all(|h| h.stroke == 9)
    );
    edit::spread(&mut s, 0, 0, 0);
    assert_eq!(first_line(&s).hits(), 0);
    // With no old hit to copy: the one accented, the line's main stroke.
    edit::spread(&mut s, 0, 0, 99);
    let all = first_line(&s);
    assert_eq!(all.steps[0].hit, Some(Hit::new(7, Loud::Accent)));
    assert!(
        all.steps[1..]
            .iter()
            .all(|x| x.hit == Some(Hit::new(7, Loud::Plain)))
    );
    // A step is never of no length; a line always turns.
    edit::step_len(&mut s, 0, 0, 1, 0);
    edit::step_len(&mut s, 0, 0, 2, 300);
    assert_eq!(
        (
            all.steps[1].len,
            first_line(&s).steps[1].len,
            first_line(&s).steps[2].len
        ),
        (96, 1, 300)
    );
    for (num, den) in [(0, 1), (1, 0), (3, 2)] {
        edit::speed(&mut s, 0, 0, Speed { num, den });
    }
    edit::turning(&mut s, 0, 0, Turn::Free);
    assert_eq!(
        (first_line(&s).speed, first_line(&s).turn),
        (Speed { num: 3, den: 2 }, Turn::Free)
    );
    // The pattern turns later and back; all the way round is where it was.
    let was = first_line(&s);
    edit::turn(&mut s, 0, 0, 1);
    assert_eq!(first_line(&s).steps[1..], was.steps[..7]);
    edit::turn(&mut s, 0, 0, -9);
    assert_eq!(first_line(&s), was);
    // A note's tone and loudness; a rest has neither.
    edit::set_step(&mut s, 0, 0, 1, None);
    for k in [0, 1] {
        edit::tone(&mut s, 0, 0, k, Tone::Shift(3));
        edit::loudness(&mut s, 0, 0, k, Loud::Soft);
    }
    let hit = Hit {
        stroke: 7,
        loud: Loud::Soft,
        tone: Tone::Shift(3),
    };
    assert_eq!(
        (first_line(&s).steps[0].hit, first_line(&s).steps[1].hit),
        (Some(hit), None)
    );
    assert_eq!(s.check(), Ok(()));
}

#[test]
fn the_note_loop_keeps_a_note_and_stays_within_three_octaves() {
    let mut s = band();
    for _ in 0..MAX_NOTES + 5 {
        edit::add_note(&mut s, 0, 0);
    }
    assert_eq!(first_line(&s).notes, [0; MAX_NOTES]);
    edit::note(&mut s, 0, 0, 1, 100);
    edit::note(&mut s, 0, 0, 2, -100);
    edit::note(&mut s, 0, 0, 3, 5);
    edit::note(&mut s, 0, 0, MAX_NOTES, 5);
    assert_eq!(first_line(&s).notes[..5], [0, 21, -21, 5, 0]);
    edit::add_note(&mut s, 0, 0);
    edit::remove_note(&mut s, 0, 0, 0);
    edit::remove_note(&mut s, 0, 0, MAX_NOTES);
    assert_eq!(first_line(&s).notes[..3], [21, -21, 5]);
    for _ in 0..MAX_NOTES + 5 {
        edit::remove_note(&mut s, 0, 0, 0);
    }
    assert_eq!(first_line(&s).notes, [0]);
    assert_eq!(s.check(), Ok(()));
}

#[test]
fn a_way_becomes_a_new_line_only_if_it_plays() {
    let mut s = band();
    let good = line(vec![strike(12, 1), rest(36)]);
    let bad = [
        line(Vec::new()),
        line(vec![strike(12, 1), strike(0, 2)]),
        line(vec![rest(1); MAX_STEPS + 1]),
        Line {
            notes: Vec::new(),
            ..good.clone()
        },
        Line {
            notes: vec![0; MAX_NOTES + 1],
            ..good.clone()
        },
        Line {
            speed: Speed { num: 0, den: 1 },
            ..good.clone()
        },
        Line {
            speed: Speed { num: 1, den: 0 },
            ..good.clone()
        },
    ];
    let was = s.clone();
    for l in bad {
        edit::set_line(&mut s, 0, 0, l);
    }
    edit::set_line(&mut s, 0, 1, good.clone());
    edit::set_line(&mut s, 9, 0, good.clone());
    assert_eq!(s, was);
    edit::set_line(&mut s, 0, 0, good.clone());
    assert_eq!(first_line(&s), good);
}

#[test]
fn a_pick_out_of_range_changes_nothing() {
    for seed in 0..20 {
        let was = any_song(seed);
        let mut s = was.clone();
        let (ph, k, part) = (s.phrases.len(), s.sections.len(), s.parts.len());
        let hit = Some(Hit::new(1, Loud::Plain));
        let link = Link::to(0);
        for (ph, way) in [(ph, 0), (ph + 7, 3)] {
            edit::set_step(&mut s, ph, way, 0, hit);
            edit::move_hit(&mut s, ph, way, 0, 1);
            edit::length(&mut s, ph, way, 1);
            edit::spread(&mut s, ph, way, 2);
            edit::strokes(&mut s, ph, way, 2);
            edit::step_len(&mut s, ph, way, 0, 9);
            edit::speed(&mut s, ph, way, Speed::SAME);
            edit::turning(&mut s, ph, way, Turn::Free);
            edit::note(&mut s, ph, way, 0, 3);
            edit::add_note(&mut s, ph, way);
            edit::remove_note(&mut s, ph, way, 0);
            edit::set_line(&mut s, ph, way, line(vec![rest(5)]));
            edit::turn(&mut s, ph, way, 1);
            edit::put(&mut s, ph, way, 0, 5, hit);
            edit::tone(&mut s, ph, way, 0, Tone::Loop);
            edit::loudness(&mut s, ph, way, 0, Loud::Soft);
            edit::note_len(&mut s, ph, way, 0, 5);
            edit::move_note(&mut s, ph, way, 0, 5);
            edit::link(&mut s, ph, way, 0, |l| l.changed = !l.changed);
            edit::fit(&mut s, ph, way, 0, Fit::Longest);
            edit::carry(&mut s, ph, Some(0.5));
            assert_eq!(edit::add_way(&mut s, ph, way), None);
            edit::drop_way(&mut s, ph, way);
            edit::often(&mut s, ph, way, 2);
            edit::grow(&mut s, ph, Some(Grow { cell: 0, most: 3 }));
            edit::move_link(&mut s, ph, way, 0, 1);
            edit::drop_link(&mut s, ph, way, 0);
            edit::change_chord(&mut s, ph, way, 0, Chord::on(1, Quality::Major));
            assert!(!edit::changeable(&s, ph, way));
            assert_eq!(edit::names(&s, ph), 0);
            assert_eq!(edit::graft(&mut s, &was, ph), None);
        }
        edit::instrument(&mut s, part, Instrument::Kit);
        edit::mute(&mut s, part);
        edit::alone(&mut s, part);
        edit::steady(&mut s, part);
        edit::level(&mut s, part, 0.1);
        edit::pan(&mut s, part, 0.1);
        edit::room(&mut s, part, 0.1);
        edit::varies(&mut s, part, 0.1);
        edit::octave(&mut s, part, 2);
        assert_eq!(edit::copy_part(&mut s, part), None);
        edit::remove_part(&mut s, part);
        edit::tie(&mut s, part, 0, None);
        edit::tie(&mut s, 0, part, None);
        edit::tie(&mut s, 0, 0, None);
        edit::untie(&mut s, part);
        for (k, part) in [(k, 0), (0, part)] {
            assert_eq!(edit::only_here(&mut s, k, part), None);
            assert_eq!(edit::own(&mut s, k, part, &[]), None);
            edit::point(&mut s, k, part, link);
            edit::cell_link(&mut s, k, part, |l| l.changed = !l.changed);
            edit::plays(&mut s, k, part, None);
            edit::played(&mut s, k, part, Played::AS_WRITTEN);
            edit::ends(&mut s, k, part, None);
            assert!(!edit::shared_tree(&s, k, part));
        }
        edit::point(&mut s, 0, 0, Link::to(ph));
        edit::plays(&mut s, 0, 0, Some(Link::to(ph)));
        edit::ends(&mut s, 0, 0, Some(Link::to(ph)));
        edit::move_section(&mut s, k, 0);
        edit::move_section(&mut s, 0, k);
        edit::remove_section(&mut s, k);
        edit::section_bars(&mut s, k, 3);
        edit::section_kind(&mut s, k, Kind::Peak, 0.5);
        let chords = s.chords.list.len();
        edit::chord(&mut s, chords, Chord::on(1, Quality::Major));
        assert_eq!(s, was, "seed {seed}");
    }
}

#[test]
fn a_note_put_in_a_line_takes_its_place_and_the_line_keeps_its_length() {
    for seed in 0..600 {
        let r = &mut Rng::new(seed);
        let written = any_line(r);
        let total = written.ticks();
        let mut s = solo(
            Instrument::Bass,
            vec![ways(vec![written.clone()])],
            Link::to(0),
            1,
        );
        let (at, len) = (r.below(total as usize + 20) as u64, r.below(200) as u64);
        let hit = r.chance(0.7).then(|| Hit::new(9, among(r, &LOUDS)));
        let what = format!("seed {seed}: {len} ticks at {at} of {total}");
        match r.below(3) {
            0 => {
                edit::put(&mut s, 0, 0, at, len, hit);
                let now = first_line(&s);
                if at >= total || len == 0 {
                    assert_eq!(now, written, "{what}");
                    continue;
                }
                let end = (at + len).min(total);
                let notes = notes_of(&now);
                if let Some(hit) = hit {
                    assert!(notes.contains(&(at, (end - at) as u16, hit)), "{what}");
                }
                // Every other note is where it was, cut short if the new one starts in it.
                for (start, ticks, h) in notes_of(&written) {
                    if start >= end {
                        assert!(notes.contains(&(start, ticks, h)), "{what}");
                    } else if start < at {
                        let ticks = u64::from(ticks).min(at - start) as u16;
                        assert!(notes.contains(&(start, ticks, h)), "{what}");
                    }
                }
                let between = notes.iter().filter(|n| (at..end).contains(&n.0)).count();
                assert_eq!(between, usize::from(hit.is_some()), "{what}");
                // The rests it leaves are one rest.
                let rests = |w: &[Step]| w[0].hit.is_none() && w[1].hit.is_none();
                assert!(!now.steps.windows(2).any(rests), "{what}");
            }
            1 => {
                // A note made longer or shorter: it starts where it did.
                let k = r.below(written.steps.len());
                edit::note_len(&mut s, 0, 0, k, len);
                let (start, step) = (written.start_of(k), written.steps[k]);
                if let Some(h) = step.hit {
                    let ticks = len.clamp(1, total - start) as u16;
                    assert!(
                        notes_of(&first_line(&s)).contains(&(start, ticks, h)),
                        "{what}"
                    );
                } else {
                    assert_eq!(notes_of(&first_line(&s)), notes_of(&written), "{what}");
                }
            }
            _ => {
                // A note moved: as long as it was, unless the line ends first.
                let k = r.below(written.steps.len());
                edit::move_note(&mut s, 0, 0, k, at);
                let step = written.steps[k];
                let moved = notes_of(&first_line(&s));
                match step.hit {
                    Some(h) if at < total => {
                        let ticks = u64::from(step.len).min(total - at) as u16;
                        assert!(moved.contains(&(at, ticks, h)), "{what}");
                        assert!(moved.len() <= written.hits());
                    }
                    // No note there to move, or nowhere in the line to move it to.
                    _ => assert_eq!(moved, notes_of(&written), "{what}"),
                }
            }
        }
        let now = first_line(&s);
        assert_eq!(now.ticks(), total, "{what}");
        assert_eq!(s.check(), Ok(()), "{what}");
    }
}

#[test]
fn an_edit_of_a_theme_writes_it_down_with_the_ones_before_it() {
    let mut s = band();
    s.phrases[0].fresh = Some(Fresh {
        base: 10,
        writes: Writes::Walk {
            stream: 4,
            leap: 3,
            span: 9,
        },
        stroke: None,
    });
    let heard = |s: &Song| -> Vec<Line> {
        (0..8)
            .map(|way| s.phrases[0].line(s.seed, way).unwrap().into_owned())
            .collect()
    };
    let was = heard(&s);
    assert!(edit::changeable(&s, 0, 0) && edit::changeable(&s, 0, MAX_WAYS - 1));
    assert!(!edit::changeable(&s, 0, MAX_WAYS) && !edit::changeable(&s, 1, 1));
    // Held two rounds each, theme n plays in rounds 2n and 2n + 1.
    s.phrases[0].hold = 2;
    for round in 0..16u64 {
        let (_, way, l) = crate::unfold::playing(&s, round, 0, 0).unwrap();
        let theme = (round / 2) as usize;
        assert_eq!((way, &l), (theme, &was[theme]));
    }
    edit::strokes(&mut s, 0, 3, 9);
    // Themes 0 to 3 are written down; every theme but the edited one is as it was.
    assert_eq!(s.phrases[0].ways.len(), 4);
    let now = heard(&s);
    for way in 0..8 {
        if way == 3 {
            assert!(notes_of(&now[3]).iter().all(|n| n.2.stroke == 9));
            assert_eq!(
                (&now[3].notes, now[3].steps.len()),
                (&was[3].notes, was[3].steps.len())
            );
        } else {
            assert_eq!(now[way], was[way], "theme {way}");
        }
    }
    // A theme too late to write down is not changed, and a phrase that
    // writes its own themes has no ways added or dropped by hand.
    let before = s.clone();
    edit::strokes(&mut s, 0, MAX_WAYS, 1);
    assert_eq!(edit::add_way(&mut s, 0, 0), None);
    edit::drop_way(&mut s, 0, 1);
    assert_eq!(s, before);
    assert_eq!(s.check(), Ok(()));
}

#[test]
fn a_cell_gets_phrases_of_its_own_before_it_alone_is_changed() {
    let mut s = band();
    s.phrases.push(chain(&[Link::to(0), Link::to(0)]));
    s.phrases[3].name = "Twice".into();
    s.phrases[3].grow = Some(Grow { cell: 1, most: 2 });
    for section in &mut s.sections {
        section.cells[0] = Cell::to(3);
    }
    s.parts[1].licks = Some(3);
    assert_eq!(s.check(), Ok(()));
    // Named by both sections' cells and the kit's licks.
    assert_eq!(
        (edit::names(&s, 3), edit::names(&s, 0), edit::names(&s, 2)),
        (3, 2, 1)
    );
    assert!(edit::shared_tree(&s, 0, 0));
    let was = (part_plays(&s, 0), part_plays(&s, 1));
    // The verse's bass gets its own copy, named for the section; the peak keeps the old.
    assert_eq!(edit::only_here(&mut s, 0, 0), Some(4));
    assert_eq!(s.phrases[4].name, "Twice (Verse)");
    assert_eq!(
        (
            s.sections[0].cells[0].phrase(),
            s.sections[1].cells[0].phrase()
        ),
        (Some(4), Some(3))
    );
    assert_eq!(
        edit::only_here(&mut s, 0, 0),
        Some(4),
        "its own already: no copy"
    );
    assert_eq!(s.phrases.len(), 5);
    // Down the path: the chain's second link, then the cell it grows by.
    assert_eq!(edit::follow(&s, 4, &[(0, 1)]), Some(0));
    assert_eq!(edit::follow(&s, 4, &[(0, GROWN)]), Some(1));
    assert_eq!(edit::follow(&s, 4, &[(0, 2)]), None);
    assert_eq!(edit::follow(&s, 4, &[(0, 1), (0, GROWN)]), None);
    assert_eq!(edit::own(&mut s, 0, 0, &[(0, 1)]), Some(5));
    assert_eq!(s.phrases[5].name, "Riff (Verse)");
    assert_eq!(edit::follow(&s, 4, &[(0, 1)]), Some(5));
    assert_eq!(
        edit::follow(&s, 4, &[(0, 0)]),
        Some(0),
        "the other link plays the shared riff"
    );
    assert_eq!(edit::own(&mut s, 0, 0, &[(0, GROWN)]), Some(6));
    assert_eq!(s.phrases[4].grow, Some(Grow { cell: 6, most: 2 }));
    assert_eq!(edit::own(&mut s, 0, 0, &[(0, 7)]), None);
    assert_eq!(
        edit::own(&mut s, 0, 0, &[(0, 1)]),
        Some(5),
        "its own already"
    );
    // Nothing is heard of it until the copy is changed, and then in the verse alone.
    assert_eq!((part_plays(&s, 0), part_plays(&s, 1)), was);
    assert!(
        edit::shared_tree(&s, 0, 0),
        "its first link still plays the shared riff"
    );
    assert_eq!(edit::own(&mut s, 0, 0, &[(0, 0)]), Some(7));
    assert!(!edit::shared_tree(&s, 0, 0) && edit::shared_tree(&s, 1, 0));
    edit::strokes(&mut s, 7, 0, 5);
    let now = part_plays(&s, 0);
    let verse = |plays: &[(usize, f64, f64, u8, Tone)]| plays.iter().filter(|n| n.0 == 0).count();
    assert_eq!(
        now.iter().filter(|n| n.3 == 5).count(),
        now.iter().filter(|n| n.0 == 0).count() / 2
    );
    assert_eq!(verse(&now), verse(&was.0));
    assert!(now.iter().all(|n| n.0 == 0 || n.3 == 0));
    assert_eq!(s.check(), Ok(()));
    // Every line of a tree, for a variation of the whole of it.
    let mut lines = edit::lines_of(&s, 4);
    lines.sort();
    assert_eq!(lines, [(5, 0), (6, 0), (7, 0)]);
    assert_eq!(edit::lines_of(&s, 99), []);
}

#[test]
fn tidying_drops_what_nothing_plays_and_changes_nothing_heard() {
    for seed in 0..80 {
        let mut s = any_song(seed);
        let r = &mut Rng::new(seed);
        // Phrases nobody plays, one of them naming one that is played.
        let n = s.phrases.len();
        s.phrases.insert(0, ways(vec![any_line(r)]));
        edit::each_name(&mut s, |p| *p += 1);
        s.phrases.push(chain(&[Link::to(1), Link::to(0)]));
        assert_eq!(s.check(), Ok(()));
        let to = edit::tidy(&mut s);
        assert_eq!(s.check(), Ok(()), "seed {seed}");
        assert_eq!((to.len(), to[0], to[n + 1]), (n + 2, None, None));
        // What is kept keeps its order.
        let kept: Vec<usize> = to.iter().flatten().copied().collect();
        assert_eq!(kept, (0..s.phrases.len()).collect::<Vec<usize>>());
        assert!(
            (0..s.phrases.len()).all(|p| edit::names(&s, p) > 0),
            "seed {seed}: tidied twice"
        );
        let after = edit::tidy(&mut s);
        assert!(after.iter().enumerate().all(|(i, to)| *to == Some(i)));
    }
    // A song of plain lines sounds the same.
    let mut s = band();
    let was = (part_plays(&s, 0), part_plays(&s, 1));
    s.phrases.insert(0, ways(vec![line(vec![rest(5)])]));
    edit::each_name(&mut s, |p| *p += 1);
    assert_eq!(edit::tidy(&mut s), [None, Some(0), Some(1), Some(2)]);
    assert_eq!((part_plays(&s, 0), part_plays(&s, 1)), was);
}

#[test]
fn parts_are_added_copied_tied_and_removed() {
    let mut s = band();
    // A new part: one hit on the one of sixteen steps, in every section.
    let hat = edit::add_part(&mut s, "Hat", Instrument::Hat).unwrap();
    assert_eq!(
        (hat, s.parts[hat].manner, s.phrases.len()),
        (2, Manner::Groove, 4)
    );
    assert_eq!(
        edit::add_part(&mut s, "Pad", Instrument::Pad).map(|p| s.parts[p].manner),
        Some(Manner::Melody)
    );
    edit::remove_part(&mut s, 3);
    assert_eq!(
        part_plays(&s, hat)
            .iter()
            .map(|n| n.1)
            .collect::<Vec<f64>>(),
        [0.0, 0.0]
    );
    assert_eq!(s.phrases[3].ways[0].line().unwrap().steps.len(), 16);
    // A copy plays the same from phrases of its own.
    let copy = edit::copy_part(&mut s, 1).unwrap();
    assert_eq!((s.parts[copy].name.as_str(), s.phrases.len()), ("Kit 2", 6));
    assert_eq!(part_plays(&s, copy), part_plays(&s, 1));
    edit::strokes(&mut s, 4, 0, 7);
    assert_ne!(
        part_plays(&s, copy),
        part_plays(&s, 1),
        "the copy's edit is its own"
    );
    // Tied: it plays its source's line with its own stroke, its own phrases gone.
    edit::tie(&mut s, copy, 0, Some(6));
    assert_eq!(
        s.parts[copy].tie,
        Some(Tie {
            part: 0,
            stroke: Some(6)
        })
    );
    assert_eq!(s.phrases.len(), 4);
    let tied = part_plays(&s, copy);
    let bass = part_plays(&s, 0);
    assert_eq!(tied.len(), bass.len());
    assert!(
        tied.iter()
            .zip(&bass)
            .all(|(a, b)| (a.0, a.1, a.2, a.3) == (b.0, b.1, b.2, 6))
    );
    // Neither a tied part nor one that is followed ties on; nobody ties to itself.
    let was = s.clone();
    edit::tie(&mut s, hat, copy, None);
    edit::tie(&mut s, 0, hat, None);
    edit::tie(&mut s, copy, 1, None);
    edit::tie(&mut s, hat, hat, None);
    edit::untie(&mut s, hat);
    assert_eq!(s, was);
    // Untied, it keeps what it played. So does a part whose source goes.
    edit::untie(&mut s, copy);
    assert_eq!(
        (s.parts[copy].tie, part_plays(&s, copy)),
        (None, tied.clone())
    );
    edit::tie(&mut s, copy, 0, Some(6));
    edit::tie(&mut s, hat, 0, None);
    edit::remove_part(&mut s, 0);
    assert_eq!(
        s.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["Kit", "Hat", "Kit 2"]
    );
    assert!(s.parts.iter().all(|p| p.tie.is_none()));
    assert_eq!(part_plays(&s, 2), tied);
    assert_eq!(part_plays(&s, 1).len(), bass.len());
    assert_eq!(s.check(), Ok(()));
    // A tie to a later part follows it down when an earlier part goes.
    edit::tie(&mut s, 1, 2, None);
    edit::remove_part(&mut s, 0);
    assert_eq!(
        s.parts[0].tie,
        Some(Tie {
            part: 1,
            stroke: None
        })
    );
    assert_eq!(s.check(), Ok(()));
    // No more parts than a song holds.
    while edit::add_part(&mut s, "more", Instrument::Kick).is_some() {}
    assert_eq!(
        (s.parts.len(), edit::copy_part(&mut s, 1)),
        (MAX_PARTS, None)
    );
    assert_eq!(s.check(), Ok(()));
}

#[test]
fn sections_are_added_moved_and_removed() {
    let mut s = band();
    // A new section plays what another of its kind plays, else what the last does.
    assert_eq!(edit::add_section(&mut s, Kind::Verse, 7.0, 0), Some(2));
    assert_eq!(
        (
            s.sections[2].cells.clone(),
            s.sections[2].bars,
            s.sections[2].energy
        ),
        (s.sections[0].cells.clone(), 1, 1.0)
    );
    assert_eq!(
        edit::add_section(&mut s, Kind::Outro, f32::NAN, 200),
        Some(3)
    );
    assert_eq!(
        (
            s.sections[3].cells.clone(),
            s.sections[3].bars,
            s.sections[3].energy
        ),
        (s.sections[2].cells.clone(), MAX_BARS, 0.5)
    );
    edit::section_bars(&mut s, 3, 0);
    edit::section_bars(&mut s, 2, 255);
    assert_eq!((s.sections[3].bars, s.sections[2].bars), (1, MAX_BARS));
    // A section changes kind: it plays what the other of that kind plays.
    edit::section_kind(&mut s, 3, Kind::Peak, f32::NAN);
    assert_eq!(
        (
            s.sections[3].kind,
            s.sections[3].energy,
            &s.sections[3].cells
        ),
        (Kind::Peak, 0.5, &s.sections[1].cells)
    );
    edit::section_kind(&mut s, 3, Kind::Bridge, 3.0);
    assert_eq!(
        (
            s.sections[3].kind,
            s.sections[3].energy,
            &s.sections[3].cells
        ),
        (Kind::Bridge, 1.0, &s.sections[1].cells)
    );
    edit::move_section(&mut s, 3, 0);
    let kinds = |s: &Song| s.sections.iter().map(|x| x.kind).collect::<Vec<Kind>>();
    assert_eq!(
        kinds(&s),
        [Kind::Bridge, Kind::Verse, Kind::Peak, Kind::Verse]
    );
    // Removing the sections that play the peak's beat drops the beat; one section always stays.
    edit::remove_section(&mut s, 0);
    edit::remove_section(&mut s, 1);
    assert_eq!(
        (kinds(&s), s.phrases.len()),
        (vec![Kind::Verse, Kind::Verse], 2)
    );
    edit::remove_section(&mut s, 0);
    edit::remove_section(&mut s, 0);
    assert_eq!(s.sections.len(), 1);
    assert_eq!(s.check(), Ok(()));
    while edit::add_section(&mut s, Kind::Build, 0.3, 2).is_some() {}
    assert_eq!(s.sections.len(), MAX_SECTIONS);
    assert_eq!(s.check(), Ok(()));
}

#[test]
fn a_number_out_of_its_range_is_brought_into_it_and_no_number_is_ignored() {
    let mut s = band();
    let was = s.clone();
    edit::bpm(&mut s, f32::NAN);
    edit::heavy(&mut s, f32::INFINITY);
    for f in [edit::level, edit::pan, edit::room, edit::varies] {
        f(&mut s, 0, f32::NAN);
    }
    edit::carry(&mut s, 0, Some(f32::NAN));
    edit::carry(&mut s, 0, Some(1.5));
    edit::scale(
        &mut s,
        Scale {
            name: "none".into(),
            cents: Vec::new(),
        },
    );
    edit::scale(
        &mut s,
        Scale {
            name: "high".into(),
            cents: vec![0, 1200],
        },
    );
    edit::scale(
        &mut s,
        Scale {
            name: "off".into(),
            cents: vec![10, 20],
        },
    );
    edit::scale(
        &mut s,
        Scale {
            name: "wide".into(),
            cents: (0..13).collect(),
        },
    );
    for (every, keys) in [
        (0, vec![0]),
        (1, Vec::new()),
        (1, vec![0; 13]),
        (1, vec![13]),
    ] {
        edit::travel(&mut s, Travel::Keys { every, keys });
    }
    assert_eq!(s, was);
    edit::bpm(&mut s, 5.0);
    edit::heavy(&mut s, 99.0);
    edit::key(&mut s, 3);
    edit::level(&mut s, 0, 9.0);
    edit::pan(&mut s, 0, -9.0);
    edit::room(&mut s, 0, 9.0);
    edit::varies(&mut s, 0, -9.0);
    edit::octave(&mut s, 0, 99);
    edit::octave(&mut s, 1, -99);
    let p = &s.parts[0];
    assert_eq!((s.bpm, s.bus.heavy, s.home), (20.0, 2.5, 12));
    assert_eq!(
        (
            p.level,
            p.pan,
            p.room,
            p.varies,
            p.octave,
            s.parts[1].octave
        ),
        (2.0, -1.0, 1.0, 0.0, 4, -3)
    );
    edit::bpm(&mut s, 999.0);
    edit::key(&mut s, 200);
    assert_eq!((s.bpm, s.home), (400.0, 108));
    // What fits is taken as it is.
    let slendro = Scale {
        name: "slendro".into(),
        cents: vec![0, 240, 480, 720, 960],
    };
    edit::scale(&mut s, slendro.clone());
    let keys = Travel::Keys {
        every: 2,
        keys: vec![-12, 12],
    };
    edit::travel(&mut s, keys.clone());
    edit::travel(&mut s, Travel::Wander);
    edit::travel(&mut s, keys.clone());
    edit::carry(&mut s, 0, Some(1.0));
    edit::chord(&mut s, 0, Chord::on(4, Quality::Major));
    edit::instrument(&mut s, 1, Instrument::Tabla);
    for f in [edit::mute, edit::alone, edit::steady] {
        f(&mut s, 1);
        f(&mut s, 0);
        f(&mut s, 0);
    }
    let (a, b) = (&s.parts[0], &s.parts[1]);
    assert_eq!(
        (b.mute, b.alone, b.steady, b.instrument),
        (true, true, true, Instrument::Tabla)
    );
    assert_eq!((a.mute, a.alone, a.steady), (false, false, false));
    assert_eq!(
        (
            &s.scale,
            &s.travel,
            s.phrases[0].carry,
            s.chords.list[0].root
        ),
        (&slendro, &keys, Some(1.0), 4)
    );
    edit::carry(&mut s, 0, None);
    assert_eq!(s.phrases[0].carry, None);
    assert_eq!(s.check(), Ok(()));
}

#[test]
fn ways_and_links_change_as_far_as_the_song_still_plays() {
    let mut s = band();
    // A copy of a way as the last; a way dropped moves the links fixed on later ones down.
    assert_eq!(edit::add_way(&mut s, 2, 0), Some(1));
    assert_eq!(edit::add_way(&mut s, 2, 1), Some(2));
    assert_eq!(edit::add_way(&mut s, 2, 3), None);
    edit::strokes(&mut s, 2, 2, 8);
    let fixed = |way| Link {
        pick: Pick::Fixed(way),
        ..Link::to(2)
    };
    s.phrases
        .push(chain(&[fixed(0), fixed(1), fixed(2), Link::to(0)]));
    s.sections[0].cells[1] = Cell::to(3);
    s.sections[1].cells[1].plays = Some(fixed(2));
    assert_eq!(s.check(), Ok(()));
    edit::drop_way(&mut s, 2, 1);
    let Body::Chain(links) = &s.phrases[3].ways[0].body else {
        panic!("not a chain")
    };
    assert_eq!(links[..3], [fixed(0), fixed(0), fixed(1)]);
    assert_eq!(s.sections[1].cells[1].plays, Some(fixed(1)));
    assert_eq!(
        notes_of(s.phrases[2].ways[1].line().unwrap())[0].2.stroke,
        8
    );
    assert_eq!(s.check(), Ok(()));
    edit::drop_way(&mut s, 2, 0);
    edit::drop_way(&mut s, 2, 0);
    assert_eq!(s.phrases[2].ways.len(), 1, "one way always stays");
    assert_eq!(s.check(), Ok(()));
    for _ in 0..MAX_WAYS + 3 {
        edit::add_way(&mut s, 1, 0);
    }
    assert_eq!(s.phrases[1].ways.len(), MAX_WAYS);
    // How often a way is chosen: never more than most, and the last chosen stays chosen.
    edit::often(&mut s, 2, 0, 0);
    assert_eq!(s.phrases[2].ways[0].often, 1);
    edit::often(&mut s, 1, 0, 9);
    edit::often(&mut s, 1, 1, 0);
    assert_eq!(
        (s.phrases[1].ways[0].often, s.phrases[1].ways[1].often),
        (3, 0)
    );
    // A chain's links move and go; one always stays, and what it no longer plays is tidied away.
    edit::move_link(&mut s, 3, 0, 3, 0);
    edit::move_link(&mut s, 3, 0, 0, 4);
    let Body::Chain(links) = &s.phrases[3].ways[0].body else {
        panic!("not a chain")
    };
    assert_eq!(links[..], [Link::to(0), fixed(0), fixed(0), fixed(0)]);
    // A link changes as far as it still plays.
    edit::link(&mut s, 3, 0, 0, |l| l.played.times = 3);
    edit::link(&mut s, 3, 0, 1, |l| l.played.times = 0);
    edit::link(&mut s, 3, 0, 2, |l| l.phrase = 3);
    edit::link(&mut s, 3, 0, 3, |l| l.pick = Pick::Fixed(1));
    edit::link(&mut s, 3, 0, 4, |l| l.changed = true);
    let Body::Chain(links) = &s.phrases[3].ways[0].body else {
        panic!("not a chain")
    };
    let thrice = Link {
        played: Played {
            times: 3,
            ..Played::AS_WRITTEN
        },
        ..Link::to(0)
    };
    assert_eq!(links[..], [thrice, fixed(0), fixed(0), fixed(0)]);
    // A link dropped: what nothing plays any more goes with it, and the
    // phrases after it move down. One link always stays.
    s.sections[1].cells[1] = Cell::to(3);
    edit::drop_link(&mut s, 3, 0, 1);
    assert_eq!(s.phrases.len(), 3, "the beat no cell plays is gone");
    for _ in 0..6 {
        let last = s.phrases.len() - 1;
        edit::drop_link(&mut s, last, 0, 1);
    }
    edit::drop_link(&mut s, 1, 0, 0);
    let Body::Chain(links) = &s.phrases[1].ways[0].body else {
        panic!("not a chain")
    };
    assert_eq!(
        (links[..].to_vec(), s.phrases.len()),
        (vec![thrice], 2),
        "the blast it played is gone"
    );
    assert_eq!(s.check(), Ok(()));
    // Layers fit; a row's chord changes unless it is inverted past its seventh.
    let layer = Layer {
        link: Link::to(0),
        fit: Fit::Once,
    };
    let c = Chord::on(2, Quality::Minor);
    let (lay, row) = (2, 3);
    s.phrases.push(phrase(Body::Layers(vec![layer, layer])));
    s.phrases
        .push(phrase(Body::Chords(vec![Change { chord: c, len: 96 }])));
    edit::fit(&mut s, lay, 0, 1, Fit::Longest);
    edit::fit(&mut s, lay, 0, 2, Fit::Longest);
    edit::fit(&mut s, row, 0, 0, Fit::Longest);
    edit::link(&mut s, lay, 0, 1, |l| l.played.shift = 2);
    edit::link(&mut s, row, 0, 0, |l| l.played.shift = 2);
    let Body::Layers(layers) = &s.phrases[lay].ways[0].body else {
        panic!("not layers")
    };
    assert_eq!(
        (layers[0], layers[1].fit, layers[1].link.played.shift),
        (layer, Fit::Longest, 2)
    );
    let chords = |s: &Song| s.phrases[row].ways[0].body.clone();
    edit::change_chord(&mut s, row, 0, 0, Chord { inversion: 4, ..c });
    edit::change_chord(&mut s, row, 0, 1, Chord::on(5, Quality::Major));
    edit::change_chord(&mut s, lay, 0, 0, Chord::on(5, Quality::Major));
    assert_eq!(chords(&s), Body::Chords(vec![Change { chord: c, len: 96 }]));
    let third = Chord { inversion: 3, ..c };
    edit::change_chord(&mut s, row, 0, 0, third);
    assert_eq!(
        chords(&s),
        Body::Chords(vec![Change {
            chord: third,
            len: 96
        }])
    );
    // A phrase grows by another's cell, never by itself or by one that plays it.
    let grow = Grow { cell: 0, most: 3 };
    edit::grow(&mut s, lay, Some(grow));
    let bad = [(lay, 3), (9, 3), (1, 1), (1, 17)];
    for (cell, most) in bad {
        edit::grow(&mut s, lay, Some(Grow { cell, most }));
    }
    edit::grow(&mut s, 0, Some(Grow { cell: lay, most: 2 }));
    assert_eq!((s.phrases[lay].grow, s.phrases[0].grow), (Some(grow), None));
    edit::grow(&mut s, lay, None);
    assert_eq!(s.phrases[lay].grow, None);
}

#[test]
fn a_cell_plays_only_what_a_song_can_play() {
    let mut s = band();
    let twice = Played {
        times: 2,
        stretch: -3,
        ..Played::AS_WRITTEN
    };
    edit::played(&mut s, 0, 0, twice);
    edit::cell_link(&mut s, 0, 0, |l| l.changed = true);
    let link = Link {
        changed: true,
        played: twice,
        ..Link::to(0)
    };
    assert_eq!(s.sections[0].cells[0].plays, Some(link));
    // Played no times, more often than a link plays, or stretched past
    // threefold; a way or a phrase that is not there; longer than any song.
    let was = s.clone();
    let wrong = [
        Link {
            played: Played { times: 0, ..twice },
            ..link
        },
        Link {
            played: Played { times: 65, ..twice },
            ..link
        },
        Link {
            played: Played {
                stretch: 4,
                ..twice
            },
            ..link
        },
        Link {
            played: Played {
                stretch: -4,
                ..twice
            },
            ..link
        },
        Link {
            pick: Pick::Fixed(1),
            ..link
        },
        Link { phrase: 9, ..link },
    ];
    for bad in wrong {
        edit::played(&mut s, 0, 0, bad.played);
        edit::cell_link(&mut s, 0, 0, |l| *l = bad);
        edit::plays(&mut s, 0, 0, Some(bad));
        edit::ends(&mut s, 0, 0, Some(bad));
        edit::point(&mut s, 0, 0, bad);
        assert_eq!(s, was, "{bad:?}");
    }
    // What it can: another phrase, an ending, silence. What nothing plays any more is gone.
    edit::point(&mut s, 1, 1, Link::to(1));
    assert_eq!(
        (s.sections[1].cells[1], s.phrases.len()),
        (Cell::to(1), 3),
        "pointing does not tidy"
    );
    edit::ends(&mut s, 0, 1, Some(Link::to(2)));
    edit::plays(&mut s, 0, 1, None);
    assert_eq!(
        s.sections[0].cells[1],
        Cell {
            plays: None,
            ends: Some(Link::to(2))
        }
    );
    edit::ends(&mut s, 0, 1, None);
    assert_eq!((s.sections[0].cells[1], s.phrases.len()), (Cell::SILENT, 2));
    assert_eq!(s.check(), Ok(()));
}

#[test]
fn an_edit_is_judged_alone_whatever_else_is_wrong_with_the_song() {
    // A song with a section's energy out of range: `check` refuses it, and
    // every edit that has nothing to do with that still does its work.
    let mut s = band();
    s.sections[0].energy = 2.0;
    assert!(s.check().is_err());
    let thrice = Played {
        times: 3,
        ..Played::AS_WRITTEN
    };
    edit::plays(&mut s, 1, 1, Some(Link::to(1)));
    assert_eq!((s.sections[1].cells[1], s.phrases.len()), (Cell::to(1), 2));
    edit::played(&mut s, 0, 0, thrice);
    edit::cell_link(&mut s, 0, 0, |l| l.changed = true);
    edit::ends(&mut s, 0, 1, Some(Link::to(0)));
    edit::point(&mut s, 1, 0, Link::to(1));
    let played = Link {
        changed: true,
        played: thrice,
        ..Link::to(0)
    };
    let ending = Cell {
        plays: Some(Link::to(1)),
        ends: Some(Link::to(0)),
    };
    assert_eq!(
        s.sections[0].cells,
        [
            Cell {
                plays: Some(played),
                ends: None
            },
            ending
        ]
    );
    assert_eq!(s.sections[1].cells, [Cell::to(1), Cell::to(1)]);
    let grow = Grow { cell: 1, most: 3 };
    edit::grow(&mut s, 0, Some(grow));
    assert_eq!(
        s.phrases[0].grow,
        Some(grow),
        "a growth that plays was refused"
    );
    let good = ways(vec![line(vec![strike(24, 0)])]);
    assert_eq!(edit::add_phrase(&mut s, good.clone()), Some(2));
    // And what would not play is refused as in any song.
    let was = s.clone();
    edit::grow(&mut s, 1, Some(Grow { cell: 0, most: 3 }));
    edit::played(&mut s, 0, 0, Played { times: 0, ..thrice });
    edit::cell_link(&mut s, 0, 0, |l| l.played.stretch = 4);
    edit::ends(&mut s, 0, 1, Some(Link::to(9)));
    edit::plays(
        &mut s,
        0,
        1,
        Some(Link {
            pick: Pick::Fixed(1),
            ..Link::to(1)
        }),
    );
    edit::point(
        &mut s,
        1,
        0,
        Link {
            played: Played {
                times: 65,
                ..thrice
            },
            ..Link::to(1)
        },
    );
    let still = Line {
        speed: Speed { num: 0, den: 1 },
        ..line(vec![strike(24, 0)])
    };
    assert_eq!(edit::add_phrase(&mut s, ways(vec![still])), None);
    assert_eq!(s, was);
    // A song whose phrases name themselves has no lengths to compare: a
    // cell is still judged by its link.
    s.phrases[1].grow = Some(Grow { cell: 0, most: 3 });
    edit::played(&mut s, 1, 1, thrice);
    edit::played(&mut s, 1, 0, Played { times: 0, ..thrice });
    assert_eq!(s.sections[1].cells[1].plays.map(|l| l.played), Some(thrice));
    assert_eq!(s.sections[1].cells[0], Cell::to(1));
}

#[test]
fn a_new_phrase_is_lines_that_play_and_nothing_else() {
    let mut s = band();
    let good = ways(vec![
        line(vec![strike(24, 0)]),
        line(vec![rest(24), strike(24, 0)]),
    ]);
    let mut bad = vec![
        chain(&[Link::to(0)]),
        ways(Vec::new()),
        ways(vec![line(Vec::new())]),
        ways(vec![line(vec![rest(0), strike(1, 1)])]),
        ways(vec![Line {
            notes: Vec::new(),
            ..line(vec![rest(4)])
        }]),
        ways(vec![Line {
            speed: Speed { num: 0, den: 3 },
            ..line(vec![rest(4)])
        }]),
    ];
    let field = |f: fn(&mut Phrase)| {
        let mut p = good.clone();
        f(&mut p);
        p
    };
    bad.push(field(|p| p.hold = 0));
    bad.push(field(|p| p.ways[1].often = 4));
    bad.push(field(|p| p.carry = Some(f32::NAN)));
    bad.push(field(|p| p.grow = Some(Grow { cell: 9, most: 2 })));
    bad.push(field(|p| p.grow = Some(Grow { cell: 3, most: 2 })));
    bad.push(field(|p| {
        p.fresh = Some(Fresh {
            base: 0,
            writes: Writes::Walk {
                stream: 0,
                leap: 0,
                span: 0,
            },
            stroke: None,
        })
    }));
    let was = s.clone();
    for p in bad {
        assert_eq!(edit::add_phrase(&mut s, p.clone()), None, "{p:?}");
    }
    assert_eq!(s, was);
    assert_eq!(edit::add_phrase(&mut s, good.clone()), Some(3));
    assert_eq!(s.phrases[3], good);
}

#[test]
fn a_tree_of_phrases_is_grafted_whole_into_another_song() {
    for seed in 0..80 {
        let from = any_song(seed);
        let mut s = any_song(seed + 1000);
        let base = s.phrases.len();
        let r = &mut Rng::new(seed);
        let roots: Vec<usize> = (0..1 + r.below(3))
            .map(|_| r.below(from.phrases.len()))
            .collect();
        let to = edit::graft_all(&mut s, &from, &roots).unwrap();
        assert_eq!(s.check(), Ok(()), "seed {seed}");
        // Each root's copy is the original with its names moved, and so on down.
        let mut seen: Vec<(usize, usize)> = Vec::new();
        let mut todo: Vec<(usize, usize)> = roots.iter().copied().zip(to.iter().copied()).collect();
        while let Some((old, new)) = todo.pop() {
            assert!(new >= base);
            // A phrase two roots share is copied once.
            assert!(
                seen.iter().all(|(o, n)| (*o == old) == (*n == new)),
                "seed {seed}"
            );
            if seen.contains(&(old, new)) {
                continue;
            }
            seen.push((old, new));
            let (a, b) = (&from.phrases[old], &s.phrases[new]);
            let mut plain = b.clone();
            for (wa, wb) in a.ways.iter().zip(&mut plain.ways) {
                todo.extend(
                    wa.links()
                        .map(|l| l.phrase)
                        .zip(wb.links().map(|l| l.phrase)),
                );
                wb.body = wa.body.clone();
            }
            todo.extend(a.grow.map(|g| g.cell).zip(b.grow.map(|g| g.cell)));
            plain.grow = a.grow;
            assert_eq!(&plain, a, "seed {seed}");
        }
        assert_eq!(
            s.phrases.len(),
            base + seen.len(),
            "seed {seed}: nothing else was copied"
        );
        assert_eq!(
            edit::graft(&mut s, &from, roots[0]),
            Some(s.phrases.len() - lines_under(&from, roots[0]))
        );
    }
}

/// How many phrases phrase `p` of `song` and the ones it names are.
fn lines_under(song: &Song, p: usize) -> usize {
    let mut seen = vec![p];
    let mut k = 0;
    while let Some(&p) = seen.get(k) {
        let ph = &song.phrases[p];
        let names = ph
            .ways
            .iter()
            .flat_map(|w| w.links().map(|l| l.phrase))
            .chain(ph.grow.map(|g| g.cell));
        for q in names {
            if !seen.contains(&q) {
                seen.push(q);
            }
        }
        k += 1;
    }
    seen.len()
}

/// A link as loose as a view might hand over: perhaps to a phrase or a way
/// that is not there, played too often or stretched too far.
fn loose_link(r: &mut Rng, song: &Song) -> Link {
    if r.chance(0.6) && !song.phrases.is_empty() {
        return any_link(r, &song.phrases, song.phrases.len());
    }
    let way = r.below(4) as u8;
    Link {
        phrase: r.below(song.phrases.len() + 2),
        pick: among(r, &[Pick::Same, Pick::Fresh, Pick::Fixed(way)]),
        changed: r.chance(0.3),
        played: Played {
            stretch: between(r, -5, 5) as i8,
            times: r.below(80) as u8,
            ..Played::AS_WRITTEN
        },
    }
}

/// An edit's answer nobody asked for.
fn done<T>(_: T) {}

/// One edit of `song`, any of them, with picks in and out of range.
fn edit_once(r: &mut Rng, s: &mut Song, other: &Song) -> u32 {
    let ph = r.below(s.phrases.len() + 1);
    let way = r.below(4);
    let k = r.below(12);
    let part = r.below(s.parts.len() + 1);
    let sec = r.below(s.sections.len() + 1);
    let hit = r.chance(0.7).then(|| Hit {
        stroke: r.below(6) as u8,
        loud: among(r, &LOUDS),
        tone: any_tone(r),
    });
    let number = among(r, &[f32::NAN, f32::INFINITY, -5.0, 0.0, 0.3, 1.0, 9.0]);
    let op = r.below(64) as u32;
    match op {
        0 => edit::set_step(s, ph, way, k, hit),
        1 => edit::move_hit(s, ph, way, k, r.below(12)),
        2 => edit::length(s, ph, way, between(r, -3, 3)),
        3 => edit::spread(s, ph, way, k),
        4 => edit::strokes(s, ph, way, k as u8),
        5 => edit::step_len(s, ph, way, k, among(r, &[0, 1, 24, 96])),
        6 => edit::speed(
            s,
            ph,
            way,
            Speed {
                num: r.below(4) as u16,
                den: r.below(4) as u16,
            },
        ),
        7 => edit::turning(s, ph, way, among(r, &[Turn::Free, Turn::WithSection])),
        8 => edit::note(s, ph, way, k, between(r, -40, 40)),
        9 => edit::add_note(s, ph, way),
        10 => edit::remove_note(s, ph, way, k),
        11 => edit::set_line(s, ph, way, any_line(r)),
        12 => edit::turn(s, ph, way, between(r, -20, 20)),
        13 => edit::put(s, ph, way, r.below(300) as u64, r.below(200) as u64, hit),
        14 => edit::tone(s, ph, way, k, any_tone(r)),
        15 => edit::loudness(s, ph, way, k, among(r, &LOUDS)),
        16 => edit::note_len(s, ph, way, k, r.below(200) as u64),
        17 => edit::move_note(s, ph, way, k, r.below(300) as u64),
        18 => done(edit::only_here(s, sec, part)),
        19 => edit::instrument(s, part, among(r, &Instrument::ALL)),
        20 => edit::mute(s, part),
        21 => edit::alone(s, part),
        22 => edit::steady(s, part),
        23 => edit::level(s, part, number),
        24 => edit::pan(s, part, number),
        25 => edit::room(s, part, number),
        26 => edit::varies(s, part, number),
        27 => edit::octave(s, part, between(r, -9, 9)),
        28 => done(edit::add_part(s, "New", among(r, &Instrument::ALL))),
        29 => done(edit::copy_part(s, part)),
        30 => edit::remove_part(s, part),
        31 => edit::tie(
            s,
            part,
            r.below(s.parts.len() + 1),
            r.chance(0.5).then_some(k as u8),
        ),
        32 => edit::untie(s, part),
        33 => done(edit::tidy(s)),
        34 => edit::point(s, sec, part, loose_link(r, s)),
        35 => edit::move_section(s, sec, r.below(s.sections.len() + 1)),
        36 => edit::remove_section(s, sec),
        37 => done(edit::add_section(
            s,
            among(r, &KINDS),
            number,
            r.below(80) as u8,
        )),
        38 => edit::section_bars(s, sec, r.below(80) as u8),
        39 => edit::section_kind(s, sec, among(r, &KINDS), number),
        40 => edit::chord(s, k, any_chord(r)),
        41 => edit::bpm(s, number * 50.0),
        42 => edit::heavy(s, number),
        43 => edit::key(s, r.below(256) as u8),
        44 => {
            let cents = (0..r.below(14)).map(|i| (i * between(r, 90, 110) as usize) as u16);
            edit::scale(
                s,
                Scale {
                    name: "any".into(),
                    cents: cents.collect(),
                },
            )
        }
        45 => {
            let path: Vec<(usize, usize)> = (0..r.below(3))
                .map(|_| (r.below(3), if r.chance(0.2) { GROWN } else { r.below(4) }))
                .collect();
            let at = edit::own(s, sec, part, &path);
            let top = s
                .sections
                .get(sec)
                .and_then(|x| x.cells.get(part))
                .and_then(|c| c.phrase());
            assert_eq!(at, top.and_then(|top| edit::follow(s, top, &path)));
        }
        46 => {
            let to = loose_link(r, s);
            edit::link(s, ph, way, k, |l| *l = to)
        }
        47 => {
            let to = loose_link(r, s);
            edit::cell_link(s, sec, part, |l| *l = to)
        }
        48 => edit::fit(s, ph, way, k, among(r, &[Fit::Once, Fit::Longest])),
        49 => edit::carry(s, ph, r.chance(0.7).then_some(number)),
        50 => done(edit::add_way(s, ph, way)),
        51 => edit::drop_way(s, ph, way),
        52 => edit::often(s, ph, way, r.below(6) as u8),
        53 => edit::plays(s, sec, part, r.chance(0.8).then(|| loose_link(r, s))),
        54 => edit::ends(s, sec, part, r.chance(0.8).then(|| loose_link(r, s))),
        55 => edit::played(s, sec, part, loose_link(r, s).played),
        56 => {
            let mut p = ways((0..1 + r.below(2)).map(|_| any_line(r)).collect());
            p.fresh = r.chance(0.3).then(|| any_fresh(r));
            p.hold = r.below(4) as u8;
            let _ = edit::add_phrase(s, p);
        }
        57 => {
            let grow = Grow {
                cell: r.below(s.phrases.len() + 1),
                most: r.below(6) as u8,
            };
            edit::grow(s, ph, r.chance(0.8).then_some(grow))
        }
        58 => {
            let keys = (0..r.below(5)).map(|_| between(r, -14, 14) as i8).collect();
            let keys = Travel::Keys {
                every: r.below(3) as u8,
                keys,
            };
            let travel = match r.below(3) {
                0 => Travel::Home,
                1 => Travel::Wander,
                _ => keys,
            };
            edit::travel(s, travel)
        }
        59 => edit::move_link(s, ph, way, k, r.below(5)),
        60 => edit::drop_link(s, ph, way, k),
        61 => done(edit::graft(s, other, r.below(other.phrases.len()))),
        62 => {
            let chord = Chord {
                inversion: r.below(6) as u8,
                ..any_chord(r)
            };
            edit::change_chord(s, ph, way, k, chord)
        }
        // Asked of any cell there is or is not: what it answers is held by
        // `a_cell_gets_phrases_of_its_own_before_it_alone_is_changed`.
        _ => done(edit::shared_tree(s, sec, part)),
    }
    op
}

#[test]
fn every_edit_leaves_a_song_that_holds_together() {
    let mut done = [0u32; 64];
    for seed in 0..60 {
        let mut s = any_song(seed);
        let other = any_song(seed + 500);
        let r = &mut Rng::new(seed ^ 0xED17);
        let mut said = Vec::new();
        for _ in 0..80 {
            let op = edit_once(r, &mut s, &other);
            said.push(op);
            done[op as usize] += 1;
            if let Err(e) = s.check() {
                panic!("seed {seed}: after edits {said:?} the song has {e}");
            }
        }
        // And it still reads, as text and as notes.
        let t = crate::text(&s);
        let back = crate::read(&t).map(|b| crate::text(&b)).unwrap_or_default();
        for (a, b) in t.lines().zip(back.lines()) {
            assert_eq!(a, b, "seed {seed}");
        }
        assert_eq!(crate::read(&t), Ok(s.clone()), "seed {seed}");
        for k in 0..s.sections.len() {
            let _ = unfold(&s, 1, k);
        }
    }
    assert!(done.iter().all(|n| *n > 20), "{done:?}");
}

#[test]
fn a_kind_of_section_has_its_word() {
    let words = KINDS.map(Kind::name);
    assert_eq!(
        words,
        [
            "intro",
            "verse",
            "chorus",
            "bridge",
            "breakdown",
            "build",
            "peak",
            "outro"
        ]
    );
}
