//! The conductor: a turn is the written line, varied as its part's manner
//! allows and no further, and the song is never changed.

use super::{MANNERS, among, any_line, between, line, rest, strike};
use crate::conduct::{Turn, vary};
use crate::{End, Hit, Instrument, Loud, Manner, Part, Step, Way, main_stroke};
use seed::Rng;

/// What `turn` plays with the dice of `seed`, and how far the pattern has turned.
fn varied(turn: Turn, turned: i32, seed: u64) -> (Vec<Step>, i32) {
    let (mut now, mut at) = (vec![rest(1); 3], turned);
    vary(&mut now, turn, &mut at, Rng::new(seed));
    (now, at)
}

/// `steps` turned `by` steps later.
fn rotated(steps: &[Step], by: i32) -> Vec<Step> {
    let mut out = steps.to_vec();
    let n = out.len().max(1) as i32;
    out.rotate_right(by.rem_euclid(n) as usize);
    out
}

#[test]
fn a_turn_is_the_written_line_varied_as_its_manner_allows() {
    let mut changed = [0; 8];
    for seed in 0..3000u64 {
        let r = &mut Rng::new(seed);
        let written = any_line(r);
        let mut part = Part::new("p", among(r, &Instrument::ALL), among(r, &MANNERS));
        part.varies = r.unit();
        part.steady = r.chance(0.1);
        let licks: Vec<Way> = (0..r.below(4)).map(|_| Way::of(any_line(r))).collect();
        let turn = Turn {
            part: &part,
            line: &written,
            licks: &licks,
            energy: r.unit(),
            cadence: r.chance(0.3),
            end: among(r, &[End::Tihai, End::Fill, End::Break]),
        };
        let before = between(r, -5, 5);
        let (now, turned) = varied(turn, before, seed);
        let what = format!("seed {seed}, {:?}", part.manner);
        assert_eq!(
            varied(turn, before, seed),
            (now.clone(), turned),
            "{what}: the same dice"
        );
        // The steps keep their lengths, wherever the pattern has turned to.
        let base = rotated(&written.steps, turned);
        let lens = |steps: &[Step]| steps.iter().map(|s| s.len).collect::<Vec<u16>>();
        assert_eq!(lens(&now), lens(&base), "{what}");
        let moved = turned - before;
        let differ: Vec<usize> = (0..now.len()).filter(|k| now[*k] != base[*k]).collect();
        changed[MANNERS.iter().position(|m| *m == part.manner).unwrap()] += differ.len();
        if part.steady {
            assert!(
                differ.is_empty() && moved == 0,
                "{what}: a steady part was varied"
            );
            continue;
        }
        match part.manner {
            Manner::Time | Manner::Marks | Manner::Drone => {
                assert!(differ.is_empty() && moved == 0, "{what}: never varied");
            }
            Manner::Groove | Manner::Bass | Manner::Melody => {
                // A ghost note or two in the rests, a hit that is no accent dropped.
                assert!(differ.len() <= 3 && moved == 0, "{what}");
                let ghost = Some(Hit::new(main_stroke(&written.steps), Loud::Ghost));
                for k in differ {
                    let (was, is) = (base[k].hit, now[k].hit);
                    let added = was.is_none() && is == ghost;
                    let dropped = is.is_none() && was.is_some_and(|h| h.loud != Loud::Accent);
                    assert!(added || dropped, "{what}: step {k} was {was:?}, is {is:?}");
                }
            }
            Manner::Colour => {
                // It drifts a step at most, and only its ghosts go, when the energy is low.
                assert!(moved.abs() <= 1, "{what}");
                for k in differ {
                    let ghost = base[k].hit.is_some_and(|h| h.loud == Loud::Ghost);
                    assert!(now[k].hit.is_none() && ghost && turn.energy < 0.5, "{what}");
                }
            }
            Manner::Lead => {
                assert_eq!(moved, 0);
                if licks.is_empty() {
                    assert!(differ.is_empty(), "{what}: a lead with no licks improvised");
                }
                if !turn.cadence {
                    assert!(!differ.contains(&0), "{what}: the one was played over");
                }
            }
        }
    }
    // Every manner that may vary did, some turn; the others never.
    for (m, n) in MANNERS.iter().zip(changed) {
        let fixed = matches!(m, Manner::Time | Manner::Marks | Manner::Drone);
        assert_eq!(n > 0, !fixed, "{m:?}");
    }
}

/// A lead's turns on a section's last bar ending as `end` says, over
/// `steps` sixteenths with two hits written: (the written steps, what it
/// plays for each of twenty throws of the dice).
fn cadences(end: End, steps: usize) -> (Vec<Step>, Vec<Vec<Step>>) {
    let mut part = Part::new("lead", Instrument::Kit, Manner::Lead);
    part.varies = 0.0;
    let mut written = line(vec![rest(24); steps]);
    written.steps[0] = strike(24, 3);
    written.steps[1] = strike(24, 3);
    let licks = [Way::of(line(vec![strike(24, 1), rest(24), strike(24, 2)]))];
    let turn = Turn {
        part: &part,
        line: &written,
        licks: &licks,
        energy: 1.0,
        cadence: true,
        end,
    };
    let played = (0..20).map(|seed| varied(turn, 0, seed).0).collect();
    (written.steps, played)
}

#[test]
fn a_lead_ends_a_section_as_the_song_says() {
    // A break: the second half is the main stroke on every step, rising to accents.
    let (written, played) = cadences(End::Break, 16);
    for now in &played {
        assert_eq!(now[..8], written[..8]);
        let fill: Vec<Hit> = now[8..].iter().map(|s| s.hit.unwrap()).collect();
        assert!(fill.iter().all(|h| h.stroke == 3));
        assert_eq!((fill[0].loud, fill[7].loud), (Loud::Ghost, Loud::Accent));
    }
    // A fill: the last quarter, from the lick (the main stroke in its rests).
    let (written, played) = cadences(End::Fill, 16);
    for now in &played {
        assert_eq!(now[..12], written[..12]);
        for (k, s) in now[12..].iter().enumerate() {
            assert!(s.hit.is_none_or(|h| h.stroke == [1, 3, 2, 1][k]), "{now:?}");
        }
    }
    assert!(
        played
            .iter()
            .all(|now| now[12..].iter().any(|s| s.hit.is_some()))
    );
    // A tihai: the lick's first four steps three times with equal gaps, each
    // ending on the strong stroke, the third on the next turn's one.
    let (written, played) = cadences(End::Tihai, 16);
    let tihai = |gap: usize| {
        let mut want = written.clone();
        let start = 16 + 1 - (3 * 4 + 2 * gap);
        want[start..].fill(rest(24));
        let phrase = [
            Some(Hit::new(1, Loud::Accent)),
            None,
            Some(Hit::new(2, Loud::Plain)),
            Some(Hit::new(0, Loud::Accent)),
        ];
        for rep in 0..3 {
            for (j, hit) in phrase.iter().enumerate() {
                if let Some(s) = want.get_mut(start + rep * (4 + gap) + j) {
                    s.hit = *hit;
                }
            }
        }
        want
    };
    let mut heard = 0;
    for now in &played {
        // With gaps too wide for the turn there is none.
        assert!(
            [tihai(0), tihai(1), written.clone()].contains(now),
            "{now:?}"
        );
        heard += usize::from(*now != written);
    }
    assert!(heard > 0);
    // Too short a turn for one: as written.
    let (written, played) = cadences(End::Tihai, 11);
    assert!(played.iter().all(|now| *now == written));
}

#[test]
fn a_turn_of_no_steps_is_no_steps() {
    for manner in MANNERS {
        let mut part = Part::new("p", Instrument::Kit, manner);
        part.varies = 1.0;
        let empty = line(Vec::new());
        let licks = [Way::of(line(Vec::new()))];
        for end in [End::Tihai, End::Fill, End::Break] {
            let turn = Turn {
                part: &part,
                line: &empty,
                licks: &licks,
                energy: 1.0,
                cadence: true,
                end,
            };
            assert_eq!(varied(turn, 3, 1).0, []);
        }
    }
}
