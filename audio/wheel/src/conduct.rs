//! The conductor: what a part plays this turn, drawn from what is written.
//! Time and marks never change, grooves get ghost notes, colours come and
//! go and drift a step now and then, leads improvise from their licks and
//! cadence on a section's last bar. Nothing here changes the song: the
//! variation lives for one turn, and a colour's drift in the band.

use crate::{End, Hit, Line, Loud, Manner, Part, Step, Way, main_stroke};
use seed::Rng;

/// What the conductor knows at the start of a part's turn.
#[derive(Clone, Copy)]
pub struct Turn<'a> {
    pub part: &'a Part,
    pub line: &'a Line,
    /// The part's licks, each a way of its licks phrase.
    pub licks: &'a [Way],
    pub energy: f32,
    /// It is the section's last bar.
    pub cadence: bool,
    pub end: End,
}

/// Writes into `now` what the part plays this turn. `turned` is how many
/// steps the band has turned a colour part's pattern; `rng` is this turn's dice.
pub fn vary(now: &mut Vec<Step>, t: Turn, turned: &mut i32, mut rng: Rng) {
    let written = &t.line.steps;
    let fill_in = |now: &mut Vec<Step>, turned: i32| {
        now.clear();
        now.extend_from_slice(written);
        let n = now.len().max(1) as i32;
        now.rotate_right(turned.rem_euclid(n) as usize);
    };
    fill_in(now, *turned);
    if t.part.steady {
        return;
    }
    let n = now.len();
    let vary = t.part.varies;
    let energy = t.energy;
    match t.part.manner {
        Manner::Time | Manner::Marks | Manner::Drone => {}
        Manner::Groove | Manner::Bass | Manner::Melody => {
            if rng.chance(vary * (0.3 + energy * 0.5)) {
                // A ghost note or two in the rests.
                let main = main_stroke(written);
                for _ in 0..1 + rng.below(2) {
                    if let Some(s) = now.get_mut(rng.below(n))
                        && s.hit.is_none()
                    {
                        s.hit = Some(Hit::new(main, Loud::Ghost));
                    }
                }
            }
            if rng.chance(vary * 0.35 * (1.0 - energy))
                && let Some(s) = now.get_mut(rng.below(n))
                && s.hit.is_none_or(|h| h.loud != Loud::Accent)
            {
                s.hit = None;
            }
        }
        Manner::Colour => {
            if rng.chance(vary * 0.12) {
                *turned += if rng.chance(0.5) { 1 } else { -1 };
                fill_in(now, *turned);
            }
            if energy < 0.5 {
                for s in now.iter_mut() {
                    if s.hit.is_some_and(|h| h.loud == Loud::Ghost) && rng.chance(0.6) {
                        s.hit = None;
                    }
                }
            }
        }
        Manner::Lead => {
            let chance = vary * (0.25 + energy * 0.75);
            // Licks over parts of the turn, keeping the first step (the
            // one) and the written step lengths.
            let seg = t.licks.first().map_or(8, |l| steps(l).len().max(4));
            let mut at = 0;
            while at < n {
                if rng.chance(chance)
                    && let Some(lick) = rng.pick(t.licks)
                {
                    let lick = steps(lick);
                    for k in 0..fitted(lick, seg) {
                        let j = at + k;
                        if j == 0 || j >= n {
                            continue;
                        }
                        if let Some(dst) = now.get_mut(j) {
                            dst.hit = cell(lick, k).hit;
                        }
                    }
                }
                at += seg;
            }
            if t.cadence {
                match t.end {
                    End::Tihai => tihai(now, t, &mut rng),
                    End::Fill | End::Break => fill(now, t, &mut rng, t.end == End::Break),
                }
            }
        }
    }
}

/// A lick's steps (none if it is not a line).
fn steps(lick: &Way) -> &[Step] {
    lick.line().map_or(&[], |l| &l.steps)
}

/// A lick repeated to at least `len` steps (but no more than a line's
/// most): its length.
fn fitted(lick: &[Step], len: usize) -> usize {
    lick.len().max(len.min(crate::MAX_STEPS))
}

/// Step `k` of a lick repeated end to end.
fn cell(lick: &[Step], k: usize) -> Step {
    lick.get(k % lick.len().max(1))
        .copied()
        .unwrap_or(Step { len: 1, hit: None })
}

/// A lick three times with equal gaps, its last stroke landing on the
/// next turn's first step (the sam).
fn tihai(now: &mut [Step], t: Turn, rng: &mut Rng) {
    let n = now.len();
    if n < 12 {
        return;
    }
    let Some(lick) = rng.pick(t.licks) else {
        return;
    };
    let src = steps(lick);
    let p = (5 + rng.below(5)).min(n / 4);
    let g = rng.below(3);
    let total = 3 * p + 2 * g;
    if total >= n {
        return;
    }
    // The landing step is index n (the next turn's 0): write the rest.
    let start = n + 1 - total;
    let strong = t.part.instrument.stroke_of('a').unwrap_or(0);
    for s in now.iter_mut().skip(start) {
        s.hit = None;
    }
    for rep in 0..3 {
        for j in 0..p {
            let at = start + rep * (p + g) + j;
            let last = j + 1 == p;
            let loud = if last || j == 0 {
                Loud::Accent
            } else {
                Loud::Plain
            };
            if let Some(s) = now.get_mut(at) {
                let stroke = if last {
                    Some(strong)
                } else {
                    cell(src, j).hit.map(|h| h.stroke)
                };
                s.hit = stroke.map(|stroke| Hit::new(stroke, loud));
            }
        }
    }
}

/// A fill over the last quarter (or half, for a break): dense licks
/// rising to the turn.
fn fill(now: &mut [Step], t: Turn, rng: &mut Rng, build: bool) {
    let n = now.len();
    let from = if build { n / 2 } else { n - n / 4 };
    let Some(lick) = t
        .licks
        .iter()
        .max_by_key(|l| l.line().map_or(0, Line::hits) + rng.below(3))
    else {
        return;
    };
    let lick = steps(lick);
    let main = main_stroke(now);
    for k in from..n {
        let src = cell(lick, k - from);
        let rise = (k - from) as f32 / (n - from).max(1) as f32;
        let loud = if rise > 0.7 {
            Loud::Accent
        } else if rise > 0.3 {
            Loud::Plain
        } else {
            Loud::Ghost
        };
        let stroke = if build {
            Some(main)
        } else {
            src.hit
                .map(|h| h.stroke)
                .or(Some(main))
                .filter(|_| rng.chance(0.85))
        };
        if let Some(s) = now.get_mut(k) {
            s.hit = stroke.map(|stroke| Hit::new(stroke, loud));
        }
    }
}
