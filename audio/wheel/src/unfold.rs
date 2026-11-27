//! The reading of a song: what each part plays in a section of a round,
//! where its hand is, and the timed notes that come out. The band plays
//! from the same reading, so what is written here is what is heard (before
//! the band varies it, turn by turn).
//!
//! A cell whose phrase is a plain line (a wheel) is that line, turning on
//! its own. Any other cell is read into one played line as long as its
//! section: its phrase's chains and layers walked, every choice the song
//! leaves open made, its transforms applied, again and again to the
//! section's end, and its ending in the last bars. Every choice is a hash
//! of the seed, the round and the place, on whole numbers only, so the same
//! song always plays the same:
//!
//! - a [`Pick::Same`] link takes its phrase's way of the round
//!   ([`Phrase::way`]), and the choices inside it are the same wherever it
//!   sounds in that round; a [`Pick::Fresh`] one draws again at each
//!   occurrence, by how often each way is chosen;
//! - a changed link makes one of the choices inside it again (the same one
//!   wherever the changed phrase sounds in the round);
//! - a carried phrase makes its choices the same every round, and wears:
//!   each round, by its chance, one of them is made again and stays so;
//! - a growing phrase gains its cells round by round.
//!
//! Reading allocates nothing into a [`Scratch`] and a [`Line::room`] with
//! room for [`MAX_PLAYED`] steps (the band reads on the music thread).

use crate::{
    Body, Cell, Chord, Fit, Hit, Layer, Line, Link, Loud, MAX_DEPTH, Phrase, Pick, Played, Quality,
    Song, Speed, Step, Tone, Turn,
};
use seed::mix;

/// The most steps of a played line (rests between notes included).
pub const MAX_PLAYED: usize = 4096;
/// The most notes a cell's reading holds.
const MAX_EVENTS: usize = 4096;
/// The most chord changes in a section.
const MAX_TIMELINE: usize = 128;
/// The most phrases one reading visits: however deeply layers of layers
/// nest, a reading ends in a moment.
const MAX_VISITS: u32 = 1 << 16;
/// The most choices a carried or changed phrase makes again at once.
const AGAIN: usize = 17;

// Phrases this thread's readings have visited, those past `MAX_VISITS`
// included: how the tests measure a reading's work, where a clock would
// measure the machine.
#[cfg(test)]
thread_local! {
    pub(crate) static VISITED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}
/// The most visits one reading can count: [`MAX_VISITS`], one over, and
/// then what every phrase on the way back up still asks for (each of its
/// links, every time it is played, read twice where its choices are counted
/// first).
#[cfg(test)]
pub(crate) const MOST_VISITED: u64 =
    MAX_VISITS as u64 + 1 + (MAX_DEPTH * crate::MAX_LINKS * u8::MAX as usize * 2) as u64;

/// One note of a reading: ticks from the section's start, and how long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub at: u32,
    pub len: u32,
    pub hit: Hit,
}

/// What a reading writes into, made once.
#[derive(Clone, Debug)]
pub struct Scratch {
    evs: Vec<Event>,
    /// A theme a phrase writes for itself, written in place.
    theme: Line,
    /// The section's chords: (tick from its start, chord).
    chords: Vec<(u32, Chord)>,
}

impl Default for Scratch {
    fn default() -> Self {
        Scratch::new()
    }
}

impl Scratch {
    pub fn new() -> Scratch {
        Scratch {
            evs: Vec::with_capacity(MAX_EVENTS),
            theme: Line::room(),
            chords: Vec::with_capacity(MAX_TIMELINE),
        }
    }

    /// The section's chords as last read by [`chords_into`].
    pub fn timeline(&self) -> &[(u32, Chord)] {
        &self.chords
    }

    /// The notes read, as a played line `total` ticks long: rests between
    /// them, notes sounding together as steps of no length before the
    /// last of them, each note cut where the next begins.
    fn steps(&mut self, total: u32, out: &mut Line) {
        self.evs.sort_unstable_by_key(|e| e.at);
        out.steps.clear();
        out.notes.clear();
        out.notes.push(0);
        out.turn = Turn::WithSection;
        out.speed = Speed::SAME;
        let room = out.steps.capacity().clamp(1, MAX_PLAYED);
        let rest = |out: &mut Line, mut ticks: u32| {
            while ticks > 0 && out.steps.len() < room {
                let len = ticks.min(u32::from(u16::MAX));
                out.steps.push(Step {
                    len: len as u16,
                    hit: None,
                });
                ticks -= len;
            }
        };
        let mut cursor = 0u32;
        for (i, e) in self.evs.iter().enumerate() {
            if e.at >= total || out.steps.len() + 2 > room {
                break;
            }
            rest(out, e.at.saturating_sub(cursor));
            let next = self.evs.get(i + 1).map_or(total, |n| n.at.min(total));
            let len = e
                .len
                .min(next.saturating_sub(e.at))
                .min(u32::from(u16::MAX));
            out.steps.push(Step {
                len: len as u16,
                hit: Some(e.hit),
            });
            cursor = e.at.saturating_add(len);
        }
        rest(out, total.saturating_sub(cursor));
        if out.steps.is_empty() {
            out.steps.push(Step { len: 1, hit: None });
        }
    }
}

/// Where a reading's choices are made.
#[derive(Clone, Copy)]
struct Place {
    /// The phrase a choice belongs to: the same frame, the same choices.
    frame: u64,
    /// Where in that frame.
    at: u64,
}

impl Place {
    fn on(self, n: u64) -> Place {
        Place {
            frame: self.frame,
            at: mix(self.at, n),
        }
    }
}

/// A reading in progress.
struct Flat<'a> {
    song: &'a Song,
    round: u64,
    s: &'a mut Scratch,
    /// Ticks in the section ([`Change`](crate::Change)s of no length last to it).
    total: u32,
    depth: usize,
    /// Choices met in the scope of a change or a carried phrase.
    count: u32,
    /// The choices made again in that scope: (which, salt); the last wins.
    again: [(u32, u64); AGAIN],
    agains: usize,
    /// The way the cell's own phrase first took.
    first: Option<usize>,
    /// The part reading plays the scale: a note of a line's note loop is
    /// given its scale step (a drum's stays its own stroke).
    pitched: bool,
    /// Phrases visited so far ([`MAX_VISITS`]).
    visits: u32,
}

/// A hash as a share, 0..1.
fn unit(h: u64) -> f64 {
    (h >> 11) as f64 / (1u64 << 53) as f64
}

impl Flat<'_> {
    fn full(&self) -> bool {
        self.s.evs.len() >= MAX_EVENTS
    }

    /// The frame of phrase `id`'s own choices: per round, or (carried)
    /// the same every round.
    fn own(&self, id: usize, carried: bool) -> u64 {
        let seed = self.song.seed;
        if carried {
            mix(seed ^ 0xCA77, id as u64)
        } else {
            mix(mix(seed ^ 0x5A3E, self.round), id as u64)
        }
    }

    /// The way link `l` takes at `place`, and where the choices inside it
    /// are made.
    fn choose(&mut self, l: &Link, p: &Phrase, place: Place) -> (usize, Place) {
        let own = self.own(l.phrase, p.carry.is_some());
        let inside = Place { frame: own, at: 0 };
        let (way, inside) = match l.pick {
            Pick::Fixed(w) => (usize::from(w), inside),
            Pick::Same if p.carry.is_some() => (p.draw(own), inside),
            Pick::Same => (p.way(self.song.seed, self.round), inside),
            Pick::Fresh => (p.draw(mix(place.frame, place.at)), place),
        };
        let way = if p.ways.len() > 1 && p.fresh.is_none() && !matches!(l.pick, Pick::Fixed(_)) {
            let point = self.count;
            self.count += 1;
            let salt = self
                .again
                .iter()
                .take(self.agains)
                .rev()
                .find(|(at, _)| *at == point)
                .map(|(_, salt)| *salt);
            salt.map_or(way, |salt| p.other(way, mix(own ^ 0x7661, salt)))
        } else {
            way
        };
        if self.depth == 0 && self.first.is_none() {
            self.first = Some(way);
        }
        (way, inside)
    }

    /// Link `l` from tick `t`, `times` times; where it ends.
    fn link(&mut self, l: Link, place: Place, t: u32) -> u32 {
        let song = self.song;
        let Some(p) = song.phrases.get(l.phrase) else {
            return t;
        };
        self.visits = self.visits.saturating_add(1);
        #[cfg(test)]
        VISITED.with(|v| v.set(v.get() + 1));
        if self.depth >= MAX_DEPTH || self.full() || self.visits > MAX_VISITS {
            return t;
        }
        let mut at = t;
        for rep in 0..l.played.times.max(1) {
            let place = place.on(u64::from(rep));
            let start = self.s.evs.len();
            let end = if l.changed || p.carry.is_some() {
                self.scoped(&l, p, place, at)
            } else {
                self.expand(&l, p, place, at)
            };
            at = self.played(l.played, start, at, end);
        }
        at
    }

    fn expand(&mut self, l: &Link, p: &Phrase, place: Place, t: u32) -> u32 {
        let (way, inside) = self.choose(l, p, place);
        self.body(p, way, inside, t)
    }

    /// A changed link or a carried phrase: its choices are counted first,
    /// then read again with the ones chosen to be made again.
    fn scoped(&mut self, l: &Link, p: &Phrase, place: Place, t: u32) -> u32 {
        let saved = (self.count, self.again, self.agains, self.first);
        self.count = 0;
        self.agains = 0;
        let start = self.s.evs.len();
        let chords = self.s.chords.len();
        let _ = self.expand(l, p, place, t);
        self.s.evs.truncate(start);
        self.s.chords.truncate(chords);
        let points = self.count;
        self.first = saved.3;
        if points > 0 {
            let root = p.ways.len() > 1 && p.fresh.is_none() && !matches!(l.pick, Pick::Fixed(_));
            if let Some(wears) = p.carry {
                let key = mix(self.song.seed, 0x6B65_6570 ^ l.phrase as u64);
                for i in 1..=self.round {
                    if unit(mix(key, i)) < f64::from(wears) {
                        let at = (mix(key, i ^ 0xD81F) % u64::from(points)) as u32;
                        // One entry a choice, the newest wear winning; past
                        // sixteen choices worn, the longest unworn goes back.
                        let n = self.agains;
                        if let Some(k) = self.again.iter().take(n).position(|e| e.0 == at) {
                            self.again.copy_within(k + 1..n, k);
                            self.agains -= 1;
                        } else if n == AGAIN - 1 {
                            self.again.rotate_left(1);
                            self.agains -= 1;
                        }
                        if let Some(slot) = self.again.get_mut(self.agains) {
                            *slot = (at, i);
                            self.agains += 1;
                        }
                    }
                }
            }
            if l.changed {
                // Rather a choice inside it than its own, as grammar's
                // changed repeats do.
                let h = mix(mix(self.song.seed ^ 0x7661, self.round), l.phrase as u64);
                let at = if root && points > 1 {
                    1 + (h % u64::from(points - 1)) as u32
                } else {
                    (h % u64::from(points)) as u32
                };
                if let Some(slot) = self.again.get_mut(self.agains) {
                    *slot = (at, 1 + h % 97);
                    self.agains += 1;
                }
            }
        }
        self.count = 0;
        let end = self.expand(l, p, place, t);
        (self.count, self.again, self.agains) = (saved.0, saved.1, saved.2);
        end
    }

    /// Way `way` of `p` from `t`, then its grown cells; where it ends.
    fn body(&mut self, p: &Phrase, way: usize, inside: Place, t: u32) -> u32 {
        let song = self.song;
        self.depth += 1;
        let mut at = match p.ways.get(way).map(|w| &w.body) {
            Some(Body::Line(line)) => emit(line, t, self.pitched, &mut self.s.evs),
            Some(Body::Chain(links)) => {
                let mut at = t;
                for (i, l) in links.iter().enumerate() {
                    at = self.link(*l, inside.on(i as u64 + 1), at);
                }
                at
            }
            Some(Body::Layers(layers)) => self.layers(layers, inside, t),
            Some(Body::Chords(row)) => {
                let mut at = t;
                for c in row {
                    if self.s.chords.len() < MAX_TIMELINE {
                        self.s.chords.push((at, c.chord));
                    }
                    at = if c.len == 0 {
                        self.total.max(at.saturating_add(1))
                    } else {
                        at.saturating_add(u32::from(c.len))
                    };
                }
                at
            }
            None => {
                let s = &mut *self.s;
                if p.line_into(song.seed, way, &mut s.theme) {
                    emit(&s.theme, t, self.pitched, &mut s.evs)
                } else {
                    t
                }
            }
        };
        if let Some(g) = p.grow {
            let carried = song.phrases.get(g.cell).is_some_and(|c| c.carry.is_some());
            let frame = if carried {
                mix(song.seed ^ 0x6E0, g.cell as u64)
            } else {
                inside.frame
            };
            let cell = Link {
                pick: Pick::Fresh,
                ..Link::to(g.cell)
            };
            for c in 0..g.cells(self.round) {
                let place = Place {
                    frame,
                    at: mix(inside.at ^ 0x6E0, c),
                };
                at = self.link(cell, place, at);
            }
        }
        self.depth -= 1;
        at
    }

    /// Layers from `t`: each read once; the ones that fit the longest again
    /// and again, as they were read, until the longest of the others ends.
    fn layers(&mut self, layers: &[Layer], inside: Place, t: u32) -> u32 {
        let mut longest = t;
        let mut loops = [(0usize, 0usize, 0u32); crate::MAX_LINKS];
        let mut n = 0;
        for (i, layer) in layers.iter().enumerate() {
            let a = self.s.evs.len();
            let end = self.link(layer.link, inside.on(0x1A + i as u64), t);
            match layer.fit {
                Fit::Once => longest = longest.max(end),
                Fit::Longest => {
                    if let Some(slot) = loops.get_mut(n) {
                        *slot = (a, self.s.evs.len(), end.saturating_sub(t));
                        n += 1;
                    }
                }
            }
        }
        if longest == t {
            longest = t.saturating_add(loops.iter().take(n).map(|l| l.2).max().unwrap_or(0));
        }
        for &(a, b, len) in loops.iter().take(n) {
            // Nothing to repeat, or no time to repeat it in.
            if len == 0 || a == b {
                continue;
            }
            let mut k = 1;
            while u64::from(t) + u64::from(len) * u64::from(k) < u64::from(longest) && !self.full()
            {
                // A turn that adds nothing is the last: later ones start later.
                let mut added = false;
                for i in a..b {
                    let Some(e) = self.s.evs.get(i).copied() else {
                        break;
                    };
                    let at = e.at.saturating_add(len.saturating_mul(k));
                    if at < longest && !self.full() {
                        self.s.evs.push(Event {
                            at,
                            len: e.len.min(longest - at),
                            ..e
                        });
                        added = true;
                    }
                }
                if !added {
                    break;
                }
                k += 1;
            }
        }
        longest
    }

    /// The transforms of `played` on the notes read since `start`, which
    /// ran from `t0` to `end`; where they now end.
    fn played(&mut self, pl: Played, start: usize, t0: u32, end: u32) -> u32 {
        let mut end = end;
        let evs = self.s.evs.get_mut(start..).unwrap_or_default();
        if pl.stretch != 0 {
            let by = u32::from(pl.stretch.unsigned_abs());
            // A song stretches by at most 3; read anyway, by any amount.
            let st = |x: u32| {
                if pl.stretch > 0 {
                    x.saturating_mul(1u32.checked_shl(by).unwrap_or(u32::MAX))
                } else {
                    x.checked_shr(by).unwrap_or(0)
                }
            };
            for e in evs.iter_mut() {
                e.at = t0.saturating_add(st(e.at.saturating_sub(t0)));
                e.len = st(e.len).max(1);
            }
            end = t0.saturating_add(st(end.saturating_sub(t0)));
        }
        if pl.shift != 0 {
            for e in evs.iter_mut() {
                e.hit.tone = shifted(e.hit.tone, pl.shift);
            }
        }
        if pl.upside {
            let pivot = evs.iter().find_map(|e| match e.hit.tone {
                Tone::Step { step, .. } => Some(step),
                _ => None,
            });
            if let Some(p) = pivot {
                for e in evs.iter_mut() {
                    if let Tone::Step { step, alter } = e.hit.tone {
                        let step = (2 * i16::from(p) - i16::from(step)).clamp(-127, 127) as i8;
                        e.hit.tone = Tone::Step { step, alter };
                    }
                }
            }
        }
        if pl.backwards {
            for e in evs.iter_mut() {
                e.at = t0.saturating_add(end.saturating_sub(e.at.saturating_add(e.len)));
            }
        }
        if pl.tremolo {
            let n = self.s.evs.len();
            for i in start..n {
                let Some(e) = self.s.evs.get(i).copied() else {
                    break;
                };
                if e.len <= 24 {
                    continue;
                }
                // As many sixteenths as it lasts, rounded; the first as loud as
                // the note, the ones between the beats a step softer.
                let picks = (e.len.saturating_add(12) / 24).clamp(1, 64);
                if let Some(first) = self.s.evs.get_mut(i) {
                    first.len = 24;
                }
                for j in 1..picks {
                    if self.full() {
                        break;
                    }
                    let loud = if j % 4 == 0 {
                        e.hit.loud
                    } else {
                        e.hit.loud.softer()
                    };
                    self.s.evs.push(Event {
                        at: e.at.saturating_add(24 * j),
                        len: 24,
                        hit: Hit { loud, ..e.hit },
                    });
                }
            }
        }
        end
    }
}

/// `tone` moved `by` steps up: a scale step by steps, a tone of the chord
/// by tones (from the seventh to the next root, as grammar moves them), a
/// drum by semitones (a drum hit on no tone yet becomes one tuned up); a
/// whole chord stays.
fn shifted(tone: Tone, by: i8) -> Tone {
    match tone {
        Tone::Step { step, alter } => Tone::Step {
            step: step.saturating_add(by),
            alter,
        },
        Tone::Chord { n, alter } => {
            let mut m = i16::from(n) + 2 * i16::from(by);
            if (m - 1).rem_euclid(7) == 6 {
                m += if by > 0 { 1 } else { -2 };
            }
            Tone::Chord {
                n: m.clamp(-120, 120) as i8,
                alter,
            }
        }
        Tone::Shift(s) => Tone::Shift(s.saturating_add(by)),
        // A drum (only an unpitched part keeps the note loop's tone here).
        Tone::Loop => Tone::Shift(by),
        t => t,
    }
}

/// Line `line`'s notes from tick `t` (on a pitched part, each hit on the
/// note loop given the note it takes there); where it ends.
fn emit(line: &Line, t: u32, pitched: bool, evs: &mut Vec<Event>) -> u32 {
    let (num, den) = (
        u64::from(line.speed.num.max(1)),
        u64::from(line.speed.den.max(1)),
    );
    let notes = line.notes.len().max(1);
    let mut at = 0u64;
    let mut k = 0usize;
    for s in &line.steps {
        let len = (u64::from(s.len) * den / num).max(1);
        if let Some(h) = s.hit {
            let tone = match h.tone {
                Tone::Loop if pitched => Tone::Step {
                    step: line.notes.get(k % notes).copied().unwrap_or(0),
                    alter: 0,
                },
                tone => tone,
            };
            k += 1;
            if evs.len() < MAX_EVENTS {
                evs.push(Event {
                    at: t.saturating_add(at.min(u64::from(u32::MAX)) as u32),
                    len: len as u32,
                    hit: Hit { tone, ..h },
                });
            }
        }
        at += len;
    }
    t.saturating_add(at.min(u64::from(u32::MAX)) as u32)
}

/// What part `part` plays in section `k` of `round`, written into `out`
/// (a played line, or the plain line it plays): (its phrase, the way that
/// phrase took first). A tied part plays its source's.
pub fn line_into(
    song: &Song,
    round: u64,
    k: usize,
    part: usize,
    scratch: &mut Scratch,
    out: &mut Line,
) -> Option<(usize, usize)> {
    let from = song.parts.get(part)?.tie.map_or(part, |t| t.part);
    let section = song.sections.get(k)?;
    let cell: &Cell = section.cells.get(from)?;
    let link = cell.plays?;
    let p = song.phrases.get(link.phrase)?;
    // A plain line plays as it is, turning on its own (a wheel).
    if cell.ends.is_none() && link.plain() && p.grow.is_none() && p.carry.is_none() {
        let way = match link.pick {
            Pick::Fixed(w) => usize::from(w),
            _ => p.way(song.seed, round),
        };
        if p.line_into(song.seed, way, out) {
            return Some((link.phrase, way));
        }
    }
    let total = u32::from(section.bars) * u32::from(song.bar);
    let mut f = Flat::new(song, round, scratch, total);
    f.pitched = song.parts.get(part).is_some_and(|p| p.instrument.pitched());
    let place = Place {
        frame: mix(mix(song.seed ^ 0xCE11, round), mix(k as u64, from as u64)),
        at: 0,
    };
    f.s.evs.clear();
    // The ending first, from 0, to know how long it is.
    let fill = cell
        .ends
        .map_or(0, |e| f.link(e, place.on(0xF111), 0))
        .min(total);
    let ending = f.s.evs.len();
    f.first = None;
    let body = total.saturating_sub(fill);
    let mut at = 0;
    let mut rep = 0;
    while at < body && !f.full() {
        let end = f.link(link, place.on(rep), at);
        if end <= at {
            break;
        }
        (at, rep) = (end, rep + 1);
    }
    let way = f.first.unwrap_or(0);
    // The ending moves to the last bars; what plays before it stops there.
    let mut kept = 0;
    for i in 0..f.s.evs.len() {
        let Some(mut e) = f.s.evs.get(i).copied() else {
            break;
        };
        let keep = if i < ending {
            e.at = e.at.saturating_add(body);
            e.at < total
        } else if e.at < body {
            e.len = e.len.min(body - e.at);
            true
        } else {
            false
        };
        if keep && let Some(slot) = f.s.evs.get_mut(kept) {
            *slot = e;
            kept += 1;
        }
    }
    f.s.evs.truncate(kept);
    scratch.steps(total, out);
    Some((link.phrase, way))
}

impl<'a> Flat<'a> {
    fn new(song: &'a Song, round: u64, s: &'a mut Scratch, total: u32) -> Flat<'a> {
        Flat {
            song,
            round,
            s,
            total,
            depth: 0,
            count: 0,
            again: [(0, 0); AGAIN],
            agains: 0,
            first: None,
            pitched: true,
            visits: 0,
        }
    }
}

/// Ticks one reading of link `l` lasts in `round` (its times included),
/// as a cell would read it from a section's start.
pub fn reach(song: &Song, round: u64, l: Link) -> u32 {
    let mut scratch = Scratch::new();
    // A chord lasting to the section's end lasts nothing of its own here.
    let mut f = Flat::new(song, round, &mut scratch, 0);
    let place = Place {
        frame: mix(song.seed ^ 0x2EAC, round),
        at: 0,
    };
    f.link(l, place, 0)
}

/// Reads section `k`'s own row of chords in `round` into the scratch's
/// timeline (see [`Scratch::timeline`]), again and again to the section's
/// end. Its phrase and the way it first took, if the section has one (else
/// the song's chord loop plays).
pub fn chords_into(
    song: &Song,
    round: u64,
    k: usize,
    scratch: &mut Scratch,
) -> Option<(usize, usize)> {
    scratch.chords.clear();
    let section = song.sections.get(k)?;
    let link = section.chords?;
    let total = u32::from(section.bars) * u32::from(song.bar);
    let mut f = Flat::new(song, round, scratch, total);
    let place = Place {
        frame: mix(mix(song.seed ^ 0xC40D, round), k as u64),
        at: 0,
    };
    let mut at = 0;
    let mut rep = 0;
    while at < total && f.s.chords.len() < MAX_TIMELINE {
        let end = f.link(link, place.on(rep), at);
        if end <= at {
            break;
        }
        (at, rep) = (end, rep + 1);
    }
    let way = f.first.unwrap_or(0);
    scratch.chords.retain(|(at, _)| *at < total);
    Some((link.phrase, way))
}

/// The chord sounding `tick` ticks into section `k` of `round`, which
/// starts at song tick `start`: the section's own row, or the song's loop.
pub fn chord_at(
    song: &Song,
    round: u64,
    k: usize,
    start: u64,
    tick: u64,
    scratch: &mut Scratch,
) -> Chord {
    if chords_into(song, round, k, scratch).is_some() {
        return timeline_chord(scratch.timeline(), tick);
    }
    song.chord((start + tick) / u64::from(song.bar.max(1)))
}

/// The chord of `timeline` sounding at `tick`.
pub fn timeline_chord(timeline: &[(u32, Chord)], tick: u64) -> Chord {
    timeline
        .iter()
        .take_while(|(at, _)| u64::from(*at) <= tick)
        .last()
        .or(timeline.first())
        .map_or(Chord::on(0, Quality::Scale), |(_, c)| *c)
}

/// What part `part` plays in section `k` of `round`: (phrase, way, line).
pub fn playing(song: &Song, round: u64, k: usize, part: usize) -> Option<(usize, usize, Line)> {
    let mut out = Line::room();
    let (phrase, way) = line_into(song, round, k, part, &mut Scratch::new(), &mut out)?;
    Some((phrase, way, out))
}

/// Where a line's hand is: the step it reaches next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hand {
    /// Turns it has made since its origin.
    pub turn: u64,
    pub step: usize,
    /// The line's own ticks from its origin to the start of that step.
    pub at: u64,
}

impl Hand {
    /// The first step of `line` that starts at or after `since` ticks of
    /// the song from the line's origin. Whole numbers only: a line tick
    /// `b` starts at song tick `b x den / num`.
    pub fn at(line: &Line, since: u64) -> Hand {
        let (num, den) = (
            u64::from(line.speed.num.max(1)),
            u64::from(line.speed.den.max(1)),
        );
        let len = line.ticks();
        let first = (since * num).div_ceil(den);
        let turn = first / len;
        let into = first % len;
        let mut start = 0;
        for (k, s) in line.steps.iter().enumerate() {
            if start >= into {
                return Hand {
                    turn,
                    step: k,
                    at: turn * len + start,
                };
            }
            start += u64::from(s.len);
        }
        Hand {
            turn: turn + 1,
            step: 0,
            at: (turn + 1) * len,
        }
    }

    /// The song tick its step starts at, from the line's `origin`.
    pub fn tick(&self, line: &Line, origin: u64) -> f64 {
        origin as f64
            + self.at as f64 * f64::from(line.speed.den) / f64::from(line.speed.num.max(1))
    }

    /// Moves to the next step.
    pub fn next(&mut self, line: &Line) {
        self.at += line.steps.get(self.step).map_or(1, |s| u64::from(s.len));
        self.step += 1;
        if self.step >= line.steps.len() {
            self.step = 0;
            self.turn += 1;
        }
    }

    /// Its place in the note loop: written hits before it since the origin.
    pub fn place(&self, line: &Line) -> u64 {
        let before = line
            .steps
            .iter()
            .take(self.step)
            .filter(|s| s.hit.is_some())
            .count();
        self.turn * line.hits() as u64 + before as u64
    }
}

/// Where a line playing in a section that starts at `start` counts from.
pub fn origin(line: &Line, start: u64) -> u64 {
    match line.turn {
        Turn::Free => 0,
        Turn::WithSection => start,
    }
}

/// One note as written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub part: usize,
    /// Ticks from the section's start.
    pub at: f64,
    /// Ticks its step lasts.
    pub len: f64,
    pub stroke: u8,
    pub loud: Loud,
    /// What pitch it sounds; a note of the note loop is given as its step.
    pub tone: Tone,
    /// The scale step it sounds, from the key note (pitched instruments,
    /// a scale step or a note of the loop; else 0).
    pub degree: i32,
    pub chord: Chord,
    /// Semitones the key has moved this round.
    pub key: i32,
}

/// Section `k` of `round`, played straight through from the song's start,
/// as timed notes in part order.
pub fn unfold(song: &Song, round: u64, k: usize) -> Vec<Note> {
    let mut out = Vec::new();
    let Some(section) = song.sections.get(k) else {
        return out;
    };
    let mut scratch = Scratch::new();
    let start = song.section_start(round, k);
    let end = start + u64::from(section.bars) * u64::from(song.bar);
    let key = song.key(round);
    let own = chords_into(song, round, k, &mut scratch).is_some();
    let timeline = scratch.chords.clone();
    for (i, part) in song.parts.iter().enumerate() {
        let mut line = Line::room();
        if line_into(song, round, k, i, &mut scratch, &mut line).is_none() {
            continue;
        }
        let from = origin(&line, start);
        let mut hand = Hand::at(&line, start - from);
        for _ in 0..100_000 {
            let t = hand.tick(&line, from);
            if t >= end as f64 {
                break;
            }
            if let Some(hit) = line.steps.get(hand.step).and_then(|s| s.hit) {
                let chord = if own {
                    timeline_chord(&timeline, t as u64 - start)
                } else {
                    song.chord(t as u64 / u64::from(song.bar.max(1)))
                };
                let len = line.steps.get(hand.step).map_or(0, |s| s.len);
                let tone = match hit.tone {
                    Tone::Loop if part.instrument.pitched() => Tone::Step {
                        step: line
                            .notes
                            .get((hand.place(&line) % line.notes.len().max(1) as u64) as usize)
                            .copied()
                            .unwrap_or(0),
                        alter: 0,
                    },
                    tone => tone,
                };
                out.push(Note {
                    part: i,
                    at: t - start as f64,
                    len: f64::from(len) * f64::from(line.speed.den)
                        / f64::from(line.speed.num.max(1)),
                    stroke: part.tie.and_then(|t| t.stroke).unwrap_or(hit.stroke),
                    loud: hit.loud,
                    tone,
                    degree: match tone {
                        Tone::Step { step, .. } if part.instrument.pitched() => {
                            song.degree(part, &[step], 0, chord)
                        }
                        _ => 0,
                    },
                    chord,
                    key,
                });
            }
            hand.next(&line);
        }
    }
    out
}
