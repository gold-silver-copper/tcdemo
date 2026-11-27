//! Changes to a song, one function per gesture. Each leaves a song that
//! plays ([`Song::check`] holds): out-of-range picks are ignored and values
//! are kept within their limits.

use crate::{
    Body, Cell, Chord, Hit, Instrument, Kind, Line, Loud, MAX_BARS, MAX_NOTES, MAX_PARTS,
    MAX_SECTIONS, MAX_STEPS, MAX_WAYS, Manner, Part, Phrase, Scale, Song, Speed, Step, Tie, Turn,
    Way,
};

/// Calls `f` on every place the song names a phrase: cells, endings,
/// sections' chords, links in phrases, grown cells, leads' licks.
pub fn each_name(song: &mut Song, mut f: impl FnMut(&mut usize)) {
    for s in &mut song.sections {
        for c in &mut s.cells {
            for l in c.plays.iter_mut().chain(c.ends.iter_mut()) {
                f(&mut l.phrase);
            }
        }
        if let Some(l) = s.chords.as_mut() {
            f(&mut l.phrase);
        }
    }
    for p in &mut song.phrases {
        if let Some(g) = p.grow.as_mut() {
            f(&mut g.cell);
        }
        for w in &mut p.ways {
            match &mut w.body {
                Body::Chain(links) => links.iter_mut().for_each(|l| f(&mut l.phrase)),
                Body::Layers(layers) => layers.iter_mut().for_each(|l| f(&mut l.link.phrase)),
                Body::Line(_) | Body::Chords(_) => {}
            }
        }
    }
    for p in &mut song.parts {
        if let Some(l) = p.licks.as_mut() {
            f(l);
        }
    }
}

/// How many places name phrase `ph`.
pub fn names(song: &Song, ph: usize) -> usize {
    let mut copy = song.clone();
    let mut n = 0;
    each_name(&mut copy, |p| n += usize::from(*p == ph));
    n
}

/// Whether way `way` of a phrase can be changed: it is written down, or
/// it is a theme the phrase writes for itself among the first [`MAX_WAYS`],
/// which an edit writes down. A later theme cannot be: a view refuses the
/// edit and says why, never drops it unsaid.
pub fn changeable(song: &Song, phrase: usize, way: usize) -> bool {
    song.phrases
        .get(phrase)
        .is_some_and(|p| way < p.ways.len() || (p.fresh.is_some() && way < MAX_WAYS))
}

/// Way `way` of a phrase, to change: a theme the phrase writes for itself
/// is written down first (with the ones before it), so the edit stays.
/// Nothing, if it is not [`changeable`].
fn line(song: &mut Song, phrase: usize, way: usize) -> Option<&mut Line> {
    let seed = song.seed;
    if !changeable(song, phrase, way) {
        return None;
    }
    let p = song.phrases.get_mut(phrase)?;
    if way >= p.ways.len() {
        for n in p.ways.len()..=way {
            let line = p.line(seed, n)?.into_owned();
            p.ways.push(Way::of(line));
        }
    }
    p.ways.get_mut(way)?.line_mut()
}

/// Step `k` of a phrase's way strikes `hit`, or rests.
pub fn set_step(song: &mut Song, phrase: usize, way: usize, k: usize, hit: Option<Hit>) {
    if let Some(s) = line(song, phrase, way).and_then(|l| l.steps.get_mut(k)) {
        s.hit = hit;
    }
}

/// The hit on step `from` moves to step `to` (which it replaces).
pub fn move_hit(song: &mut Song, phrase: usize, way: usize, from: usize, to: usize) {
    if let Some(l) = line(song, phrase, way)
        && to < l.steps.len()
        && let Some(hit) = l.steps.get_mut(from).and_then(|s| s.hit.take())
        && let Some(s) = l.steps.get_mut(to)
    {
        s.hit = Some(hit);
    }
}

/// A step more (as long as the last, resting) or fewer: the line's cycle
/// grows or shrinks.
pub fn length(song: &mut Song, phrase: usize, way: usize, by: i32) {
    let Some(l) = line(song, phrase, way) else {
        return;
    };
    for _ in 0..by.unsigned_abs().min(MAX_STEPS as u32) {
        if by > 0 && l.steps.len() < MAX_STEPS {
            let len = l.steps.last().map_or(24, |s| s.len);
            l.steps.push(Step { len, hit: None });
        } else if by < 0 && l.steps.len() > 1 {
            l.steps.pop();
        }
    }
}

/// `hits` hits spread as evenly as they go over the same steps (their
/// lengths kept), each with the stroke and loudness of the nearest old hit
/// (the line's most common stroke when it had none).
pub fn spread(song: &mut Song, phrase: usize, way: usize, hits: usize) {
    let Some(l) = line(song, phrase, way) else {
        return;
    };
    let n = l.steps.len();
    let k = hits.min(n);
    let old: Vec<(usize, Hit)> = l
        .steps
        .iter()
        .enumerate()
        .filter_map(|(i, s)| Some((i, s.hit?)))
        .collect();
    let stroke = l.main_stroke();
    for (i, s) in l.steps.iter_mut().enumerate() {
        let on = (i * k) % n.max(1) < k;
        let near = old
            .iter()
            .min_by_key(|(j, _)| {
                let d = i.abs_diff(*j);
                d.min(n - d)
            })
            .map(|(_, h)| *h);
        s.hit = on.then_some(near.unwrap_or(Hit::new(
            stroke,
            if i == 0 { Loud::Accent } else { Loud::Plain },
        )));
    }
}

/// Every hit of a phrase's way strikes `stroke` ("make this wheel the kick").
pub fn strokes(song: &mut Song, phrase: usize, way: usize, stroke: u8) {
    if let Some(l) = line(song, phrase, way) {
        for h in l.steps.iter_mut().filter_map(|s| s.hit.as_mut()) {
            h.stroke = stroke;
        }
    }
}

/// Step `k` lasts `len` ticks (at least 1).
pub fn step_len(song: &mut Song, phrase: usize, way: usize, k: usize, len: u16) {
    if let Some(s) = line(song, phrase, way).and_then(|l| l.steps.get_mut(k)) {
        s.len = len.max(1);
    }
}

/// How fast the line turns against the song's clock.
pub fn speed(song: &mut Song, phrase: usize, way: usize, speed: Speed) {
    if let Some(l) = line(song, phrase, way)
        && speed.num > 0
        && speed.den > 0
    {
        l.speed = speed;
    }
}

/// Whether the line turns freely on the song's clock or starts with its section.
pub fn turning(song: &mut Song, phrase: usize, way: usize, turn: Turn) {
    if let Some(l) = line(song, phrase, way) {
        l.turn = turn;
    }
}

/// Place `i` of the note loop sounds scale step `degree` (kept within three
/// octaves of the key note).
pub fn note(song: &mut Song, phrase: usize, way: usize, i: usize, degree: i32) {
    let top = 3 * song.scale.steps();
    if let Some(d) = line(song, phrase, way).and_then(|l| l.notes.get_mut(i)) {
        *d = degree.clamp(-top, top) as i8;
    }
}

/// A note more at the end of the loop, the same as the last.
pub fn add_note(song: &mut Song, phrase: usize, way: usize) {
    if let Some(l) = line(song, phrase, way)
        && l.notes.len() < MAX_NOTES
    {
        let last = l.notes.last().copied().unwrap_or(0);
        l.notes.push(last);
    }
}

/// Place `i` leaves the note loop (one note always stays).
pub fn remove_note(song: &mut Song, phrase: usize, way: usize, i: usize) {
    if let Some(l) = line(song, phrase, way)
        && l.notes.len() > 1
        && i < l.notes.len()
    {
        l.notes.remove(i);
    }
}

/// The way becomes `new` (a take, a variation), if it is a line that plays.
pub fn set_line(song: &mut Song, phrase: usize, way: usize, new: Line) {
    let fits = (1..=MAX_STEPS).contains(&new.steps.len())
        && new.steps.iter().all(|s| s.len > 0)
        && (1..=MAX_NOTES).contains(&new.notes.len())
        && new.speed.num > 0
        && new.speed.den > 0;
    if let Some(l) = line(song, phrase, way)
        && fits
    {
        *l = new;
    }
}

/// Section `k`'s kind as a word with a capital: "Verse".
fn section_word(song: &Song, k: usize) -> String {
    let word = song.sections.get(k).map_or("", |s| s.kind.name());
    let mut c = word.chars();
    c.next()
        .map(|f| f.to_ascii_uppercase())
        .into_iter()
        .chain(c)
        .collect()
}

/// Section `k`'s part `part` gets a phrase of its own, if another section,
/// part or lead's licks shares the one it plays: edits "only here" change
/// this section alone. The phrase it plays now, if any.
pub fn only_here(song: &mut Song, k: usize, part: usize) -> Option<usize> {
    let ph = song.sections.get(k)?.cells.get(part)?.phrase()?;
    if names(song, ph) <= 1 {
        return Some(ph);
    }
    let mut copy = song.phrases.get(ph)?.clone();
    if !copy.name.is_empty() {
        copy.name = format!("{} ({})", copy.name, section_word(song, k));
    }
    song.phrases.push(copy);
    let new = song.phrases.len() - 1;
    if let Some(l) = song
        .sections
        .get_mut(k)
        .and_then(|s| s.cells.get_mut(part))
        .and_then(|c| c.plays.as_mut())
    {
        l.phrase = new;
    }
    Some(new)
}

/// The pattern turns `by` steps later (earlier if negative); the hand doesn't.
pub fn turn(song: &mut Song, phrase: usize, way: usize, by: i32) {
    if let Some(l) = line(song, phrase, way) {
        let n = l.steps.len().max(1) as i32;
        l.steps.rotate_right(by.rem_euclid(n) as usize);
    }
}

pub fn instrument(song: &mut Song, part: usize, instrument: Instrument) {
    if let Some(p) = song.parts.get_mut(part) {
        p.instrument = instrument;
    }
}

pub fn mute(song: &mut Song, part: usize) {
    if let Some(p) = song.parts.get_mut(part) {
        p.mute = !p.mute;
    }
}

pub fn alone(song: &mut Song, part: usize) {
    if let Some(p) = song.parts.get_mut(part) {
        p.alone = !p.alone;
    }
}

/// Played as written at every energy, or varied again.
pub fn steady(song: &mut Song, part: usize) {
    if let Some(p) = song.parts.get_mut(part) {
        p.steady = !p.steady;
    }
}

/// How loud the part is, 0 to 2.
pub fn level(song: &mut Song, part: usize, level: f32) {
    if let Some(p) = song.parts.get_mut(part)
        && level.is_finite()
    {
        p.level = level.clamp(0.0, 2.0);
    }
}

/// Where the part sits, -1 left to 1 right.
pub fn pan(song: &mut Song, part: usize, pan: f32) {
    if let Some(p) = song.parts.get_mut(part)
        && pan.is_finite()
    {
        p.pan = pan.clamp(-1.0, 1.0);
    }
}

/// How much of the room the part sends, 0..1.
pub fn room(song: &mut Song, part: usize, room: f32) {
    if let Some(p) = song.parts.get_mut(part)
        && room.is_finite()
    {
        p.room = room.clamp(0.0, 1.0);
    }
}

/// How freely the band varies the part as it plays, 0..1.
pub fn varies(song: &mut Song, part: usize, varies: f32) {
    if let Some(p) = song.parts.get_mut(part)
        && varies.is_finite()
    {
        p.varies = varies.clamp(0.0, 1.0);
    }
}

/// Octaves above the key note, -3 to 4.
pub fn octave(song: &mut Song, part: usize, octave: i32) {
    if let Some(p) = song.parts.get_mut(part) {
        p.octave = octave.clamp(-3, 4) as i8;
    }
}

/// A new part playing `instrument`: one hit on the one of sixteen steps,
/// turning freely, in every section. Its index, if there was room.
pub fn add_part(song: &mut Song, name: &str, instrument: Instrument) -> Option<usize> {
    if song.parts.len() >= MAX_PARTS {
        return None;
    }
    let manner = if instrument.pitched() {
        Manner::Melody
    } else {
        Manner::Groove
    };
    let steps = (0..16)
        .map(|k| Step {
            len: 24,
            hit: (k == 0).then_some(Hit::new(0, Loud::Accent)),
        })
        .collect();
    song.phrases.push(Phrase::one(Line {
        steps,
        turn: Turn::Free,
        speed: Speed::SAME,
        notes: vec![0],
    }));
    let phrase = song.phrases.len() - 1;
    song.parts.push(Part::new(name, instrument, manner));
    for s in &mut song.sections {
        s.cells.push(Cell::to(phrase));
    }
    Some(song.parts.len() - 1)
}

/// A copy of part `part` beside it, with copies of its phrases (so editing
/// one leaves the other). Its index, if there was room.
pub fn copy_part(song: &mut Song, part: usize) -> Option<usize> {
    if song.parts.len() >= MAX_PARTS {
        return None;
    }
    let mut p = song.parts.get(part)?.clone();
    // A name the song's text reads back as it is: no space before the 2 of a part with no name.
    p.name = format!("{} 2", p.name).trim_start().to_string();
    p.alone = false;
    let copies = copy_phrases(song, part, None);
    song.parts.push(p);
    for (s, cell) in song.sections.iter_mut().zip(copies) {
        s.cells.push(cell);
    }
    Some(song.parts.len() - 1)
}

/// Part `part`'s cells, with copies of the phrases they play (each copied
/// once, every hit of a line as `stroke` if given): what each section's
/// new cell plays.
fn copy_phrases(song: &mut Song, part: usize, stroke: Option<u8>) -> Vec<Cell> {
    let mut made: Vec<(usize, usize)> = Vec::new();
    let mut out = Vec::new();
    for k in 0..song.sections.len() {
        let mut cell = song
            .sections
            .get(k)
            .and_then(|s| s.cells.get(part))
            .copied()
            .unwrap_or(Cell::SILENT);
        let from = cell.phrase();
        let to = from.and_then(|f| {
            if let Some((_, t)) = made.iter().find(|(old, _)| *old == f) {
                return Some(*t);
            }
            let mut copy = song.phrases.get(f)?.clone();
            if let Some(stroke) = stroke {
                if let Some(f) = copy.fresh.as_mut() {
                    f.stroke = Some(stroke);
                }
                for l in copy.ways.iter_mut().filter_map(Way::line_mut) {
                    for h in l.steps.iter_mut().filter_map(|s| s.hit.as_mut()) {
                        h.stroke = stroke;
                    }
                }
            }
            song.phrases.push(copy);
            made.push((f, song.phrases.len() - 1));
            Some(song.phrases.len() - 1)
        });
        if let (Some(l), Some(to)) = (cell.plays.as_mut(), to) {
            l.phrase = to;
        }
        out.push(cell);
    }
    out
}

/// Part `part` goes: the parts tied to it keep what it played, and
/// phrases nobody plays any more go with it.
pub fn remove_part(song: &mut Song, part: usize) {
    if part >= song.parts.len() {
        return;
    }
    for i in 0..song.parts.len() {
        if song
            .parts
            .get(i)
            .and_then(|p| p.tie)
            .is_some_and(|t| t.part == part)
        {
            untie(song, i);
        }
    }
    song.parts.remove(part);
    for s in &mut song.sections {
        if part < s.cells.len() {
            s.cells.remove(part);
        }
    }
    for p in &mut song.parts {
        if let Some(t) = p.tie.as_mut()
            && t.part > part
        {
            t.part -= 1;
        }
    }
    tidy(song);
}

/// Part `part` plays what part `to` plays, with every hit as `stroke` if
/// given. Nothing happens if either is tied to another or is followed.
pub fn tie(song: &mut Song, part: usize, to: usize, stroke: Option<u8>) {
    let followed = |i: usize| {
        song.parts
            .iter()
            .any(|p| p.tie.is_some_and(|t| t.part == i))
    };
    let free = |i: usize| song.parts.get(i).is_some_and(|p| p.tie.is_none());
    if part == to || !free(part) || !free(to) || followed(part) {
        return;
    }
    if let Some(p) = song.parts.get_mut(part) {
        p.tie = Some(Tie { part: to, stroke });
    }
    for s in &mut song.sections {
        if let Some(c) = s.cells.get_mut(part) {
            *c = Cell::SILENT;
        }
    }
    tidy(song);
}

/// A tied part becomes its own: copies of what it followed, its stroke kept.
pub fn untie(song: &mut Song, part: usize) {
    let Some(t) = song.parts.get(part).and_then(|p| p.tie) else {
        return;
    };
    let copies = copy_phrases(song, t.part, t.stroke);
    for (s, cell) in song.sections.iter_mut().zip(copies) {
        if let Some(c) = s.cells.get_mut(part) {
            *c = cell;
        }
    }
    if let Some(p) = song.parts.get_mut(part) {
        p.tie = None;
    }
}

/// Drops phrases nothing plays (no cell, ending or section's chords, no
/// part's licks, and no phrase that is played), and renumbers the rest:
/// each old phrase's new number, none for one dropped.
pub fn tidy(song: &mut Song) -> Vec<Option<usize>> {
    let n = song.phrases.len();
    let mut used = vec![false; n];
    let mut todo: Vec<usize> = Vec::new();
    {
        let mut roots = song.clone();
        roots.phrases.clear();
        each_name(&mut roots, |p| todo.push(*p));
    }
    while let Some(p) = todo.pop() {
        if used.get(p) != Some(&false) {
            continue;
        }
        if let Some(u) = used.get_mut(p) {
            *u = true;
        }
        if let Some(ph) = song.phrases.get(p) {
            todo.extend(ph.ways.iter().flat_map(|w| w.links().map(|l| l.phrase)));
            todo.extend(ph.grow.map(|g| g.cell));
        }
    }
    let mut to = Vec::with_capacity(n);
    let mut kept = 0;
    for u in &used {
        to.push(kept);
        kept += usize::from(*u);
    }
    let mut i = 0;
    song.phrases.retain(|_| {
        i += 1;
        used.get(i - 1).copied().unwrap_or(false)
    });
    each_name(song, |p| *p = to.get(*p).copied().unwrap_or(0));
    used.iter().zip(&to).map(|(u, t)| u.then_some(*t)).collect()
}

/// Section `k`'s part `part` plays `link`, leaving phrases nothing plays
/// any more where they are (no renumbering): for a change of several
/// cells that tidies once at its end ([`tidy`]).
pub fn point(song: &mut Song, k: usize, part: usize, link: crate::Link) {
    cell(song, k, part, |c| c.plays = Some(link));
}

/// Section `k`'s part `part`'s cell changes by `f`, if there is one and
/// the song plays the cell as changed ([`Song::takes`]: a link to a phrase
/// or a way that is not there, played no times or too often, stretched too
/// far or longer than a song lasts is refused, and the cell stays as it
/// was). Only the cell is judged: something else wrong with the song does
/// not refuse a cell that plays. Whether it changed.
fn cell(song: &mut Song, k: usize, part: usize, f: impl FnOnce(&mut Cell)) -> bool {
    let Some(mut c) = song
        .sections
        .get(k)
        .and_then(|s| s.cells.get(part))
        .copied()
    else {
        return false;
    };
    f(&mut c);
    if !song.takes(&c) {
        return false;
    }
    if let Some(slot) = song.sections.get_mut(k).and_then(|s| s.cells.get_mut(part)) {
        *slot = c;
    }
    true
}

/// Section `from` moves to place `to`.
pub fn move_section(song: &mut Song, from: usize, to: usize) {
    if from < song.sections.len() && to < song.sections.len() {
        let s = song.sections.remove(from);
        song.sections.insert(to, s);
    }
}

/// Section `k` goes (one always stays).
pub fn remove_section(song: &mut Song, k: usize) {
    if song.sections.len() > 1 && k < song.sections.len() {
        song.sections.remove(k);
        tidy(song);
    }
}

/// A `kind` section of `bars` at the end, at `energy`, playing what another
/// section of that kind plays, else what the last section plays. Its
/// index, if there was room.
pub fn add_section(song: &mut Song, kind: Kind, energy: f32, bars: u8) -> Option<usize> {
    if song.sections.len() >= MAX_SECTIONS {
        return None;
    }
    let like = song
        .sections
        .iter()
        .find(|s| s.kind == kind)
        .or(song.sections.last())?;
    let cells = like.cells.clone();
    let chords = like.chords;
    song.sections.push(crate::Section {
        kind,
        bars: bars.clamp(1, MAX_BARS),
        energy: if energy.is_finite() {
            energy.clamp(0.0, 1.0)
        } else {
            0.5
        },
        cells,
        chords,
    });
    Some(song.sections.len() - 1)
}

pub fn section_bars(song: &mut Song, k: usize, bars: u8) {
    if let Some(s) = song.sections.get_mut(k) {
        s.bars = bars.clamp(1, MAX_BARS);
    }
}

/// Section `k` becomes a `kind` section at `energy`, playing what another
/// section of that kind plays if there is one.
pub fn section_kind(song: &mut Song, k: usize, kind: Kind, energy: f32) {
    let like = song
        .sections
        .iter()
        .enumerate()
        .find(|(j, s)| *j != k && s.kind == kind)
        .map(|(_, s)| s.cells.clone());
    if let Some(s) = song.sections.get_mut(k) {
        s.kind = kind;
        if energy.is_finite() {
            s.energy = energy.clamp(0.0, 1.0);
        }
        if let Some(cells) = like {
            s.cells = cells;
        }
    }
}

/// Chord `k` of the chord loop becomes `c`.
pub fn chord(song: &mut Song, k: usize, c: Chord) {
    if let Some(slot) = song.chords.list.get_mut(k) {
        *slot = c;
    }
}

pub fn bpm(song: &mut Song, bpm: f32) {
    if bpm.is_finite() {
        song.bpm = bpm.clamp(20.0, 400.0);
    }
}

/// How hard grammar's guitar amps are driven, within [`crate::HEAVY`].
pub fn heavy(song: &mut Song, heavy: f32) {
    if heavy.is_finite() {
        song.bus.heavy = heavy.clamp(*crate::HEAVY.start(), *crate::HEAVY.end());
    }
}

/// The key note, as a MIDI note number.
pub fn key(song: &mut Song, home: u8) {
    song.home = home.clamp(12, 108);
}

/// The scale, if it is one: 1 to 12 steps from 0, each under an octave.
pub fn scale(song: &mut Song, scale: Scale) {
    let fits = !scale.cents.is_empty()
        && scale.cents.len() <= 12
        && scale.cents.first() == Some(&0)
        && scale.cents.iter().all(|c| *c < 1200);
    if fits {
        song.scale = scale;
    }
}

/// A step of a path that leads from a phrase to the cell it grows by,
/// in place of a link's number.
pub const GROWN: usize = usize::MAX;

/// The phrase step `(way, link)` of a path leads to from phrase `at`: link
/// `link` of way `way`, or ([`GROWN`]) the cell it grows by.
fn step_to(song: &Song, at: usize, (way, link): (usize, usize)) -> Option<usize> {
    let p = song.phrases.get(at)?;
    if link == GROWN {
        return p.grow.map(|g| g.cell);
    }
    Some(p.ways.get(way)?.links().nth(link)?.phrase)
}

/// Section `k`'s part `part` owns every phrase on its way down `path`
/// (from the phrase its cell plays: a way and a link of it, or the cell it
/// grows by, step by step): each one that anything else also plays is
/// copied first, so an edit of the last changes this cell alone. The last
/// phrase, if the path leads to one.
pub fn own(song: &mut Song, k: usize, part: usize, path: &[(usize, usize)]) -> Option<usize> {
    let mut at = only_here(song, k, part)?;
    for &(way, link) in path {
        let next = step_to(song, at, (way, link))?;
        let mine = if names(song, next) > 1 {
            let mut copy = song.phrases.get(next)?.clone();
            if !copy.name.is_empty() {
                copy.name = format!("{} ({})", copy.name, section_word(song, k));
            }
            song.phrases.push(copy);
            song.phrases.len() - 1
        } else {
            next
        };
        let p = song.phrases.get_mut(at)?;
        if link == GROWN {
            p.grow.as_mut()?.cell = mine;
        } else {
            link_mut(p.ways.get_mut(way)?, link)?.phrase = mine;
        }
        at = mine;
    }
    Some(at)
}

/// The phrase `path` leads to from phrase `from`, as [`own`] reads it.
pub fn follow(song: &Song, from: usize, path: &[(usize, usize)]) -> Option<usize> {
    let mut at = from;
    for &step in path {
        at = step_to(song, at, step)?;
    }
    Some(at)
}

/// Link `i` of way `way` of phrase `phrase` changes by `f` (how it picks,
/// how it plays), if it stays a link that plays.
pub fn link(
    song: &mut Song,
    phrase: usize,
    way: usize,
    i: usize,
    f: impl FnOnce(&mut crate::Link),
) {
    let Some(w) = song
        .phrases
        .get_mut(phrase)
        .and_then(|p| p.ways.get_mut(way))
    else {
        return;
    };
    if let Some(l) = link_mut(w, i) {
        let was = *l;
        f(l);
        if song.check().is_err()
            && let Some(l) = song
                .phrases
                .get_mut(phrase)
                .and_then(|p| p.ways.get_mut(way))
                .and_then(|w| link_mut(w, i))
        {
            *l = was;
        }
    }
}

/// Section `k`'s part `part`'s link changes by `f`, if it stays a link
/// that plays.
pub fn cell_link(song: &mut Song, k: usize, part: usize, f: impl FnOnce(&mut crate::Link)) {
    cell(song, k, part, |c| {
        if let Some(l) = c.plays.as_mut() {
            f(l);
        }
    });
}

/// Layer `i` of way `way` of phrase `phrase` lasts `fit`.
pub fn fit(song: &mut Song, phrase: usize, way: usize, i: usize, fit: crate::Fit) {
    if let Some(Body::Layers(layers)) = song
        .phrases
        .get_mut(phrase)
        .and_then(|p| p.ways.get_mut(way))
        .map(|w| &mut w.body)
        && let Some(l) = layers.get_mut(i)
    {
        l.fit = fit;
    }
}

/// Whether a phrase is carried from round to round, and how fast it wears
/// (0..1).
pub fn carry(song: &mut Song, phrase: usize, carry: Option<f32>) {
    if let Some(p) = song.phrases.get_mut(phrase)
        && carry.is_none_or(|c| c.is_finite() && (0.0..=1.0).contains(&c))
    {
        p.carry = carry;
    }
}

/// Link `i` of a way (a chain's, or a layer's).
fn link_mut(w: &mut Way, i: usize) -> Option<&mut crate::Link> {
    match &mut w.body {
        Body::Chain(links) => links.get_mut(i),
        Body::Layers(layers) => layers.get_mut(i).map(|l| &mut l.link),
        Body::Line(_) | Body::Chords(_) => None,
    }
}

/// Splits the step under tick `t` of `l` there: a note's head keeps its
/// hit, what it gave up becomes rest. The step that now starts at `t`.
fn split(l: &mut Line, t: u64) -> usize {
    let mut start = 0u64;
    for k in 0..l.steps.len() {
        let len = l.steps.get(k).map_or(0, |s| u64::from(s.len));
        if t == start {
            return k;
        }
        if t < start + len {
            let head = (t - start) as u16;
            if let Some(s) = l.steps.get_mut(k) {
                s.len = head;
            }
            l.steps.insert(
                k + 1,
                Step {
                    len: (start + len - t) as u16,
                    hit: None,
                },
            );
            return k + 1;
        }
        start += len;
    }
    l.steps.len()
}

/// Neighbouring rests become one.
fn join_rests(l: &mut Line) {
    let mut k = 1;
    while k < l.steps.len() {
        let (a, b) = (l.steps.get(k - 1).copied(), l.steps.get(k).copied());
        if let (Some(a), Some(b)) = (a, b)
            && a.hit.is_none()
            && b.hit.is_none()
            && u32::from(a.len) + u32::from(b.len) <= u32::from(u16::MAX)
        {
            if let Some(s) = l.steps.get_mut(k - 1) {
                s.len += b.len;
            }
            l.steps.remove(k);
        } else {
            k += 1;
        }
    }
}

/// `hit` (or a rest) from tick `at` for `len` ticks of the way's line, in
/// place of whatever was there; what a longer note gives up becomes rest.
/// The line keeps its length.
pub fn put(song: &mut Song, phrase: usize, way: usize, at: u64, len: u64, hit: Option<Hit>) {
    let Some(l) = line(song, phrase, way) else {
        return;
    };
    let total = l.ticks();
    if at >= total || len == 0 {
        return;
    }
    let end = (at + len).min(total);
    if l.steps.len() + 2 > MAX_STEPS {
        return;
    }
    split(l, end);
    let first = split(l, at);
    // The steps from `first` to `end` give way to the one put there.
    let (mut k, mut t) = (first, at);
    while k < l.steps.len() && t < end {
        t += l.steps.get(k).map_or(0, |s| u64::from(s.len));
        k += 1;
    }
    l.steps.drain(first..k);
    l.steps.insert(
        first,
        Step {
            len: (end - at).min(u64::from(u16::MAX)) as u16,
            hit,
        },
    );
    join_rests(l);
}

/// Step `k`'s note sounds `tone`.
pub fn tone(song: &mut Song, phrase: usize, way: usize, k: usize, tone: crate::Tone) {
    if let Some(h) = line(song, phrase, way)
        .and_then(|l| l.steps.get_mut(k))
        .and_then(|s| s.hit.as_mut())
    {
        h.tone = tone;
    }
}

/// Step `k`'s note is played `loud`.
pub fn loudness(song: &mut Song, phrase: usize, way: usize, k: usize, loud: Loud) {
    if let Some(h) = line(song, phrase, way)
        .and_then(|l| l.steps.get_mut(k))
        .and_then(|s| s.hit.as_mut())
    {
        h.loud = loud;
    }
}

/// Step `k`'s note lasts `len` ticks: longer into the rest after it,
/// shorter giving rest back; the line keeps its length.
pub fn note_len(song: &mut Song, phrase: usize, way: usize, k: usize, len: u64) {
    let Some(l) = line(song, phrase, way) else {
        return;
    };
    let Some(s) = l.steps.get(k).copied() else {
        return;
    };
    // A rest has no note to lengthen (and would take the notes after it).
    if s.hit.is_none() {
        return;
    }
    let at = l.start_of(k);
    put(song, phrase, way, at, len.max(1), s.hit);
}

/// The note on step `k` moves to tick `to` of the line (as long as it was,
/// or to the line's end).
pub fn move_note(song: &mut Song, phrase: usize, way: usize, k: usize, to: u64) {
    let Some(l) = line(song, phrase, way) else {
        return;
    };
    let Some(s) = l.steps.get(k).copied() else {
        return;
    };
    let at = l.start_of(k);
    // Past the line's end there is nowhere to put it: it stays.
    if s.hit.is_none() || to == at || to >= l.ticks() {
        return;
    }
    put(song, phrase, way, at, u64::from(s.len), None);
    put(song, phrase, way, to, u64::from(s.len), s.hit);
}

/// A copy of way `from` as the phrase's last way, chosen as often as it.
/// Not for a phrase that writes its own themes (its ways are themes by
/// their place, see [`Phrase::ways`]).
pub fn add_way(song: &mut Song, phrase: usize, from: usize) -> Option<usize> {
    let p = song.phrases.get_mut(phrase)?;
    if p.fresh.is_some() || p.ways.len() >= MAX_WAYS {
        return None;
    }
    let copy = p.ways.get(from)?.clone();
    p.ways.push(copy);
    Some(p.ways.len() - 1)
}

/// Way `way` goes (one always stays). Not for a phrase that writes its
/// own themes.
pub fn drop_way(song: &mut Song, phrase: usize, way: usize) {
    if let Some(p) = song.phrases.get_mut(phrase)
        && p.fresh.is_none()
        && p.ways.len() > 1
        && way < p.ways.len()
    {
        p.ways.remove(way);
        each_link(song, |l| {
            if l.phrase == phrase
                && let crate::Pick::Fixed(w) = l.pick
                && usize::from(w) >= way
            {
                l.pick = crate::Pick::Fixed(w.saturating_sub(1));
            }
        });
    }
}

/// Calls `f` on every link of the song: cells, endings, sections' chords,
/// chains and layers.
pub fn each_link(song: &mut Song, mut f: impl FnMut(&mut crate::Link)) {
    for s in &mut song.sections {
        for c in &mut s.cells {
            for l in c.plays.iter_mut().chain(c.ends.iter_mut()) {
                f(l);
            }
        }
        if let Some(l) = s.chords.as_mut() {
            f(l);
        }
    }
    for p in &mut song.phrases {
        for w in &mut p.ways {
            match &mut w.body {
                Body::Chain(links) => links.iter_mut().for_each(&mut f),
                Body::Layers(layers) => layers.iter_mut().for_each(|l| f(&mut l.link)),
                Body::Line(_) | Body::Chords(_) => {}
            }
        }
    }
}

/// How often way `way` is chosen, 0 (never) to [`crate::OFTEN`]; the
/// last way chosen at all stays chosen.
pub fn often(song: &mut Song, phrase: usize, way: usize, often: u8) {
    let Some(p) = song.phrases.get_mut(phrase) else {
        return;
    };
    let others = p
        .ways
        .iter()
        .enumerate()
        .any(|(i, w)| i != way && w.often > 0);
    if let Some(w) = p.ways.get_mut(way) {
        w.often = if others {
            often.min(crate::OFTEN)
        } else {
            often.clamp(1, crate::OFTEN)
        };
    }
}

/// What section `k`'s part `part` plays (none: silent).
pub fn plays(song: &mut Song, k: usize, part: usize, link: Option<crate::Link>) {
    if cell(song, k, part, |c| c.plays = link) {
        tidy(song);
    }
}

/// How section `k`'s part `part` plays what it plays.
pub fn played(song: &mut Song, k: usize, part: usize, played: crate::Played) {
    cell_link(song, k, part, |l| l.played = played);
}

/// What section `k`'s part `part` ends with (none: it plays to the end).
pub fn ends(song: &mut Song, k: usize, part: usize, ending: Option<crate::Link>) {
    if cell(song, k, part, |c| c.ends = ending) {
        tidy(song);
    }
}

/// A new phrase in the song (written for a cell), if it is lines the song
/// can hold: every step with a length, every count within its limits. Its
/// index. Only the phrase is judged: it is refused when [`Song::check`]
/// finds something wrong that it did not find before.
pub fn add_phrase(song: &mut Song, phrase: Phrase) -> Option<usize> {
    let lines = phrase
        .ways
        .iter()
        .all(|w| w.line().is_some_and(|l| l.steps.iter().all(|s| s.len > 0)));
    if !lines {
        return None;
    }
    let before = song.check();
    song.phrases.push(phrase);
    let after = song.check();
    if after.is_err() && after != before {
        song.phrases.pop();
        return None;
    }
    Some(song.phrases.len() - 1)
}

/// Whether a phrase grows by a cell a round.
pub fn grow(song: &mut Song, phrase: usize, grow: Option<crate::Grow>) {
    let fits = grow.is_none_or(|g| {
        g.cell < song.phrases.len() && (2..=crate::MAX_GROW).contains(&g.most) && g.cell != phrase
    });
    if let Some(p) = song.phrases.get_mut(phrase)
        && fits
    {
        let old = std::mem::replace(&mut p.grow, grow);
        // Refused only when the cell would make the phrase name itself.
        if song.acyclic().is_err()
            && let Some(p) = song.phrases.get_mut(phrase)
        {
            p.grow = old;
        }
    }
}

/// The keys the rounds travel through.
pub fn travel(song: &mut Song, travel: crate::Travel) {
    let fits = match &travel {
        crate::Travel::Keys { every, keys } => {
            *every > 0
                && (1..=crate::MAX_KEYS).contains(&keys.len())
                && keys.iter().all(|k| (-12..=12).contains(k))
        }
        _ => true,
    };
    if fits {
        song.travel = travel;
    }
}

/// Link `from` of a chain moves to place `to`.
pub fn move_link(song: &mut Song, phrase: usize, way: usize, from: usize, to: usize) {
    if let Some(Body::Chain(links)) = song
        .phrases
        .get_mut(phrase)
        .and_then(|p| p.ways.get_mut(way))
        .map(|w| &mut w.body)
        && from < links.len()
        && to < links.len()
    {
        let l = links.remove(from);
        links.insert(to, l);
    }
}

/// Link `i` of a chain goes (one always stays).
pub fn drop_link(song: &mut Song, phrase: usize, way: usize, i: usize) {
    if let Some(Body::Chain(links)) = song
        .phrases
        .get_mut(phrase)
        .and_then(|p| p.ways.get_mut(way))
        .map(|w| &mut w.body)
        && links.len() > 1
        && i < links.len()
    {
        links.remove(i);
        tidy(song);
    }
}

/// Phrase `phrase` of song `from`, and every phrase it names, copied into
/// `song` as phrases of their own (a phrase another song's writer wrote,
/// or a copy of a whole tree to change alone). The copy's index.
pub fn graft(song: &mut Song, from: &Song, phrase: usize) -> Option<usize> {
    graft_all(song, from, &[phrase])?.first().copied()
}

/// Phrases `roots` of song `from`, and every phrase they name, copied into
/// `song` in one pass: a phrase two of them share is copied once, and the
/// copies name each other as the originals did. The copies' indices, root
/// by root.
pub fn graft_all(song: &mut Song, from: &Song, roots: &[usize]) -> Option<Vec<usize>> {
    let mut order: Vec<usize> = Vec::new();
    let mut todo = roots.to_vec();
    while let Some(p) = todo.pop() {
        if order.contains(&p) {
            continue;
        }
        let ph = from.phrases.get(p)?;
        order.push(p);
        todo.extend(ph.ways.iter().flat_map(|w| w.links().map(|l| l.phrase)));
        todo.extend(ph.grow.map(|g| g.cell));
    }
    let base = song.phrases.len();
    let to = |p: usize| order.iter().position(|q| *q == p).map(|i| base + i);
    let mut copies = Vec::with_capacity(order.len());
    for &p in &order {
        let mut c = from.phrases.get(p)?.clone();
        if let Some(g) = c.grow.as_mut() {
            g.cell = to(g.cell)?;
        }
        for w in &mut c.ways {
            match &mut w.body {
                Body::Chain(links) => {
                    for l in links {
                        l.phrase = to(l.phrase)?;
                    }
                }
                Body::Layers(layers) => {
                    for l in layers {
                        l.link.phrase = to(l.link.phrase)?;
                    }
                }
                Body::Line(_) | Body::Chords(_) => {}
            }
        }
        copies.push(c);
    }
    song.phrases.extend(copies);
    roots.iter().map(|r| to(*r)).collect()
}

/// Every line among phrase `phrase` and the phrases it names, as
/// (phrase, way): what a variation of the whole tree changes.
pub fn lines_of(song: &Song, phrase: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut seen = Vec::new();
    let mut todo = vec![phrase];
    while let Some(p) = todo.pop() {
        if seen.contains(&p) {
            continue;
        }
        seen.push(p);
        let Some(ph) = song.phrases.get(p) else {
            continue;
        };
        for (w, way) in ph.ways.iter().enumerate() {
            if way.line().is_some() {
                out.push((p, w));
            }
            todo.extend(way.links().map(|l| l.phrase));
        }
        todo.extend(ph.grow.map(|g| g.cell));
    }
    out
}

/// Change `index` of a row of chords (a way of a phrase) becomes `c`.
pub fn change_chord(song: &mut Song, phrase: usize, way: usize, index: usize, c: Chord) {
    if let Some(Body::Chords(row)) = song
        .phrases
        .get_mut(phrase)
        .and_then(|p| p.ways.get_mut(way))
        .map(|w| &mut w.body)
        && let Some(ch) = row.get_mut(index)
        && c.inversion <= 3
    {
        ch.chord = c;
    }
}

/// Whether anything outside section `k`'s part `part`'s own tree (its
/// cell's phrase and every phrase that names) plays a phrase of it: then
/// changing the tree in place would change more than this cell.
pub fn shared_tree(song: &Song, k: usize, part: usize) -> bool {
    let Some(top) = song
        .sections
        .get(k)
        .and_then(|s| s.cells.get(part))
        .and_then(|c| c.phrase())
    else {
        return false;
    };
    let mut tree = Vec::new();
    let mut todo = vec![top];
    while let Some(p) = todo.pop() {
        if tree.contains(&p) {
            continue;
        }
        tree.push(p);
        if let Some(ph) = song.phrases.get(p) {
            todo.extend(ph.ways.iter().flat_map(|w| w.links().map(|l| l.phrase)));
            todo.extend(ph.grow.map(|g| g.cell));
        }
    }
    let cells = song.sections.iter().enumerate().any(|(j, s)| {
        s.cells.iter().enumerate().any(|(i, c)| {
            (j, i) != (k, part)
                && c.plays
                    .iter()
                    .chain(c.ends.iter())
                    .any(|l| tree.contains(&l.phrase))
        }) || s.chords.is_some_and(|l| tree.contains(&l.phrase))
    });
    let phrases = song.phrases.iter().enumerate().any(|(i, ph)| {
        !tree.contains(&i)
            && (ph
                .ways
                .iter()
                .any(|w| w.links().any(|l| tree.contains(&l.phrase)))
                || ph.grow.is_some_and(|g| tree.contains(&g.cell)))
    });
    let licks = song
        .parts
        .iter()
        .any(|p| p.licks.is_some_and(|l| tree.contains(&l)));
    cells || phrases || licks
}
