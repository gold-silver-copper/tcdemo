//! Themes a phrase writes for itself, one for every `hold` rounds after the
//! ways written down, so a section's theme never comes back (wheels' rule:
//! the theme of round r is its kind's number plus r / 2). Theme `t` of a
//! phrase is drawn from (song seed, the writer's stream, `base + t`), so the
//! same song always plays the same themes. The writers are wheels' own:
//! a thall riff of chug clusters, an arpeggio, a walk; a part that follows
//! another repeats that part's notes.

use crate::{Hit, Instrument, Line, Loud, MAX_NOTES, Step, TICKS, WHEEL_STEPS};
use seed::Rng;

/// How a phrase writes a theme of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Fresh {
    /// Theme `t` is number `base + t` of the writer's dice.
    pub base: u64,
    pub writes: Writes,
    /// Every hit as this stroke, if given (a part untied from a riff).
    pub stroke: Option<u8>,
}

/// What a fresh theme changes, and how.
#[derive(Clone, Debug, PartialEq)]
pub enum Writes {
    /// A new riff of chug clusters and its notes (thall), from dice `stream`.
    Chug { stream: u64 },
    /// New notes on the written steps: chord tones.
    Arp { stream: u64 },
    /// New notes on the written steps: steps of at most `leap` degrees within `span`.
    Walk { stream: u64, leap: i8, span: i8 },
    /// The notes another writer writes for the same theme, each `rep` times.
    Repeat { rep: u8, of: Box<Writes> },
}

/// How deep a [`Writes::Repeat`] may nest.
pub const MAX_DEPTH: usize = 4;
/// The widest step of a walk, in degrees.
pub const MAX_LEAP: i8 = 12;
/// The widest a walk goes above home (and half that below).
pub const MAX_SPAN: i8 = 48;

/// Ticks in a pulse, a chug's step.
const PULSE: u16 = (TICKS / 4) as u16;

impl Fresh {
    /// Writes theme `t` of a song grown from `seed` into `out`, as a change
    /// of `written` (the phrase's first way): new notes, and for a chug new
    /// steps too. In place: into a [`Line::room`] it allocates nothing.
    pub fn write(&self, written: &Line, seed: u64, t: u64, out: &mut Line) {
        let theme = self.base.wrapping_add(t);
        if !self
            .writes
            .write(seed, theme, &mut out.steps, &mut out.notes)
        {
            out.steps.clone_from(&written.steps);
        }
        out.turn = written.turn;
        out.speed = written.speed;
        if let Some(stroke) = self.stroke {
            for h in out.steps.iter_mut().filter_map(|s| s.hit.as_mut()) {
                h.stroke = stroke;
            }
        }
    }
}

impl Writes {
    /// Writes number `theme` of this writer in place: its notes over
    /// `notes`, and for a chug its steps over `steps`. Whether `steps` are
    /// the theme's: when not, the written steps stand (a repeat of a chug
    /// leaves the chug's steps there).
    pub fn write(&self, seed: u64, theme: u64, steps: &mut Vec<Step>, notes: &mut Vec<i8>) -> bool {
        match self {
            Writes::Chug { stream } => {
                chug_theme(&mut Rng::stream(seed, *stream, theme), steps, notes);
                true
            }
            Writes::Arp { stream } => {
                arp(&mut Rng::stream(seed, *stream, theme), notes);
                false
            }
            Writes::Walk { stream, leap, span } => {
                walk(&mut Rng::stream(seed, *stream, theme), *leap, *span, notes);
                false
            }
            Writes::Repeat { rep, of } => {
                of.write(seed, theme, steps, notes);
                repeat(notes, usize::from((*rep).max(1)));
                false
            }
        }
    }

    /// Whether it writes themes that play: a walk's leap and span in
    /// bounds, a repeat at least once and not too deep.
    pub fn check(&self) -> Result<(), String> {
        self.check_at(0)
    }

    fn check_at(&self, depth: usize) -> Result<(), String> {
        match self {
            Writes::Chug { .. } | Writes::Arp { .. } => Ok(()),
            Writes::Walk { leap, span, .. } => {
                if (1..=MAX_LEAP).contains(leap) && (0..=MAX_SPAN).contains(span) {
                    Ok(())
                } else {
                    Err(format!("a walk of leap {leap} and span {span}"))
                }
            }
            Writes::Repeat { rep, of } => {
                if *rep == 0 || depth >= MAX_DEPTH {
                    return Err(format!("a repeat {rep} times, {depth} deep"));
                }
                of.check_at(depth + 1)
            }
        }
    }
}

fn pick<T: Copy>(rng: &mut Rng, items: &[T], fallback: T) -> T {
    rng.pick(items).copied().unwrap_or(fallback)
}

/// `notes`, each `rep` times over, cut at [`MAX_NOTES`], in place.
fn repeat(notes: &mut Vec<i8>, rep: usize) {
    let len = notes.len().saturating_mul(rep).min(MAX_NOTES);
    notes.resize(len.max(notes.len()), 0);
    // From the end: place `i` takes place `i / rep`, which is not yet written over.
    for i in (0..len).rev() {
        let d = notes.get(i / rep).copied().unwrap_or(0);
        if let Some(slot) = notes.get_mut(i) {
            *slot = d;
        }
    }
    notes.truncate(len);
}

/// A thall riff over `steps`: clusters of chugs and rests over `len`
/// steps, sometimes ending on a ringing chord or a pinch squeal.
pub fn chug_riff(r: &mut Rng, len: usize, steps: &mut Vec<Step>) {
    let clusters = ["cc.", "c.", "ccc.", "c..", "cc..", "c.c.", ".."];
    let len = len.clamp(4, WHEEL_STEPS);
    let riff = Instrument::Riff;
    steps.clear();
    steps.push(Step {
        len: PULSE,
        hit: Some(Hit::new(riff.stroke_of('c').unwrap_or(0), Loud::Accent)),
    });
    while steps.len() < len {
        let cluster = pick(r, &clusters, "c.");
        for c in cluster.chars() {
            if steps.len() < len {
                steps.push(Step {
                    len: PULSE,
                    hit: (c != '.').then_some(Hit::new(0, Loud::Plain)),
                });
            }
        }
    }
    if r.chance(0.4) {
        // A ringing chord (or a pinch squeal) to end on: the atmosphere between the chugs.
        let ring = if r.chance(0.4) { 'p' } else { 'o' };
        let at = len - 3;
        for (k, s) in steps.iter_mut().enumerate().skip(at) {
            s.hit = (k == at).then(|| Hit::new(riff.stroke_of(ring).unwrap_or(1), Loud::Plain));
        }
    }
}

/// A new thall riff and its notes for a section's theme, over `steps` and `notes`.
pub fn chug_theme(r: &mut Rng, steps: &mut Vec<Step>, notes: &mut Vec<i8>) {
    let len = pick(r, &[11usize, 13, 15, 17, 19, 23], 13);
    chug_riff(r, len, steps);
    let ring: &[i8] = pick(
        r,
        &[
            &[0i8, 0, 0, 1][..],
            &[0, 0, 4, 0, 1][..],
            &[0, 0, 0][..],
            &[0, 1, 0, 0, 6][..],
            &[0, 0, 3, 0][..],
        ],
        &[0][..],
    );
    notes.clear();
    notes.extend_from_slice(ring);
}

/// Chord tones (0, 2, 4 and octaves), three to seven of them, over `notes`.
pub fn arp(rng: &mut Rng, notes: &mut Vec<i8>) {
    let tones = [0i8, 2, 4, 7, 9, 11, 4, 2];
    let len = 3 + rng.below(5);
    notes.clear();
    notes.extend((0..len).map(|_| tones.get(rng.below(tones.len())).copied().unwrap_or(0)));
}

/// A walk of steps of at most `leap` degrees within `span`, leaning home
/// at the end so the loop closes, over `notes`.
pub fn walk(rng: &mut Rng, leap: i8, span: i8, notes: &mut Vec<i8>) {
    let len = [5usize, 7, 8, 9, 11, 12]
        .get(rng.below(6))
        .copied()
        .unwrap_or(8);
    let leap = i32::from(leap.max(1));
    let (low, high) = (-i32::from(span) / 2, i32::from(span));
    let mut d = 0i32;
    notes.clear();
    for i in 0..len {
        notes.push(d.clamp(-128, 127) as i8);
        let step = rng.below(leap as usize * 2 + 1) as i32 - leap;
        d = (d + step).max(low).min(high);
        if i + 3 >= len {
            d -= d.signum();
        }
    }
}
