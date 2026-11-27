//! A song as text, the one save format: every field of the song, one
//! thing a line, numbers as Rust writes them (so they read back exactly).
//! Undo, saves and versions all keep this text. No rule text: a song is
//! what its writer wrote, not how.
//!
//! ```text
//! song 1
//! genre Thall
//! bpm 80
//! part Kit Groove 0.9 0 0.2 0 0 1 0 0.35 0.3 0 0 0 0 - - | snare
//! phrase 1 | Chugs
//! way free 1/1 | 24 24:1:a 24 | 0
//! way 2 chain | 0 1,f 1,f,c 2,*2
//! section Verse 8 0.5 chords 3,f | 0 1>4 -
//! ```
//!
//! A part's numbers: level, pan, room, echo, octave, tune, swing, varies,
//! joins, then follows, mute, alone and steady as 0 or 1, then its tie
//! (`-`, a part, or part:stroke), its licks (`-` or a phrase), and `mono`
//! and `satb` if it is so. A phrase says after its hold how it writes its
//! own themes (`fresh 3000 - walk 1004 2 7`: the first theme's number, the
//! stroke every hit takes or `-`, then the writer: `chug S`, `arp S`,
//! `walk S leap span`, `repeat N` and another writer), `carry W` if it is
//! carried and wears by W a round, `grow CELL MOST` if it grows; its name
//! follows the bar.
//!
//! A way is how often it is chosen (1 if not given), then a line (`free` or
//! `section`, its speed, its steps and its note loop), a `chain` of links,
//! `layers` (a link ending `~` lasts until the longest of the others ends),
//! or `chords` (ticks:chord). A step is its ticks, or ticks:stroke:loudness
//! (g, s, p, a) and perhaps :tone (`d5` the scale's 6th step, `d5^-1` a
//! semitone under it, `c3` the chord's third, `f0` the chord, `p0` its power
//! chord, `t5` a drum five semitones up; none: the note loop's next note).
//! A link is its phrase and then, each after a comma: `f` chosen afresh,
//! `wN` always way N, `c` changed, `sN` N steps up, `u` upside down, `b`
//! backwards, `xN` stretched N times twofold, `t` tremolo, `*N` N times. A
//! chord is its root step, `^N` semitones off it, its quality (s from the
//! scale, M, m, d, a), `7` or `j` for a seventh or a major seventh, `iN`
//! inverted, `u` with a fourth for its third. A section's cells are links,
//! `-` for silence, `>` before what its last bars play instead.

use crate::{
    Body, Bus, Cadence, Cell, Change, Chord, Chords, End, Fit, Fresh, Grow, Hit, Instrument, KINDS,
    Kind, Layer, Line, Link, Loud, Manner, Part, Phrase, Pick, Quality, Room, Scale, Section,
    Seventh, Song, Speed, Step, TempoArc, Tie, Tone, Travel, Turn, Way, Writes,
};
use std::fmt::Write as _;

const MANNERS: [Manner; 8] = [
    Manner::Time,
    Manner::Marks,
    Manner::Groove,
    Manner::Lead,
    Manner::Colour,
    Manner::Melody,
    Manner::Bass,
    Manner::Drone,
];

/// A chord as its word.
fn chord_word(c: &Chord) -> String {
    let mut s = c.root.to_string();
    if c.alter != 0 {
        let _ = write!(s, "^{}", c.alter);
    }
    s.push(match c.quality {
        Quality::Scale => 's',
        Quality::Major => 'M',
        Quality::Minor => 'm',
        Quality::Diminished => 'd',
        Quality::Augmented => 'a',
    });
    match c.seventh {
        Seventh::None => {}
        Seventh::Natural => s.push('7'),
        Seventh::Major => s.push('j'),
    }
    if c.inversion > 0 {
        let _ = write!(s, "i{}", c.inversion);
    }
    if c.sus {
        s.push('u');
    }
    s
}

/// A chord from its word.
fn read_chord(word: &str) -> Result<Chord, String> {
    let bad = || format!("chord {word:?}");
    let chars: Vec<char> = word.chars().collect();
    let at = |i: usize| chars.get(i).copied();
    let number = |i: &mut usize| -> Result<i32, String> {
        let start = *i;
        if at(*i) == Some('-') {
            *i += 1;
        }
        while at(*i).is_some_and(|c| c.is_ascii_digit()) {
            *i += 1;
        }
        chars
            .get(start..*i)
            .map(|c| c.iter().collect::<String>())
            .and_then(|s| s.parse().ok())
            .ok_or_else(bad)
    };
    let mut i = 0;
    let root = number(&mut i)?;
    let mut alter = 0;
    if at(i) == Some('^') {
        i += 1;
        alter = number(&mut i)?;
    }
    let quality = match at(i) {
        Some('s') => Quality::Scale,
        Some('M') => Quality::Major,
        Some('m') => Quality::Minor,
        Some('d') => Quality::Diminished,
        Some('a') => Quality::Augmented,
        _ => return Err(bad()),
    };
    i += 1;
    let seventh = match at(i) {
        Some('7') => Seventh::Natural,
        Some('j') => Seventh::Major,
        _ => Seventh::None,
    };
    if seventh != Seventh::None {
        i += 1;
    }
    let mut inversion = 0;
    if at(i) == Some('i') {
        i += 1;
        inversion = number(&mut i)?;
    }
    let sus = at(i) == Some('u');
    if sus {
        i += 1;
    }
    if i != chars.len() {
        return Err(bad());
    }
    let small = |v: i32| i8::try_from(v).map_err(|_| bad());
    Ok(Chord {
        root: small(root)?,
        alter: small(alter)?,
        quality,
        seventh,
        inversion: u8::try_from(inversion).map_err(|_| bad())?,
        sus,
    })
}

/// A link as its word.
fn link_word(l: &Link) -> String {
    let mut s = l.phrase.to_string();
    match l.pick {
        Pick::Same => {}
        Pick::Fresh => s.push_str(",f"),
        Pick::Fixed(w) => {
            let _ = write!(s, ",w{w}");
        }
    }
    let p = l.played;
    if l.changed {
        s.push_str(",c");
    }
    if p.shift != 0 {
        let _ = write!(s, ",s{}", p.shift);
    }
    if p.upside {
        s.push_str(",u");
    }
    if p.backwards {
        s.push_str(",b");
    }
    if p.stretch != 0 {
        let _ = write!(s, ",x{}", p.stretch);
    }
    if p.tremolo {
        s.push_str(",t");
    }
    if p.times != 1 {
        let _ = write!(s, ",*{}", p.times);
    }
    s
}

/// A link from its word.
fn read_link(word: &str) -> Result<Link, String> {
    let bad = || format!("link {word:?}");
    let mut parts = word.split(',');
    let phrase = parts.next().and_then(|p| p.parse().ok()).ok_or_else(bad)?;
    let mut l = Link::to(phrase);
    for m in parts {
        let (head, rest) = m.split_at_checked(1).ok_or_else(bad)?;
        let num = || rest.parse::<i8>().map_err(|_| bad());
        match head {
            "f" if rest.is_empty() => l.pick = Pick::Fresh,
            "w" => l.pick = Pick::Fixed(rest.parse().map_err(|_| bad())?),
            "c" if rest.is_empty() => l.changed = true,
            "s" => l.played.shift = num()?,
            "u" if rest.is_empty() => l.played.upside = true,
            "b" if rest.is_empty() => l.played.backwards = true,
            "x" => l.played.stretch = num()?,
            "t" if rest.is_empty() => l.played.tremolo = true,
            "*" => l.played.times = rest.parse().map_err(|_| bad())?,
            _ => return Err(bad()),
        }
    }
    Ok(l)
}

/// A cell as its word.
fn cell_word(c: &Cell) -> String {
    match (c.plays, c.ends) {
        (None, None) => "-".into(),
        (Some(p), None) => link_word(&p),
        (p, Some(e)) => format!(
            "{}>{}",
            p.map_or("-".into(), |p| link_word(&p)),
            link_word(&e)
        ),
    }
}

/// A cell from its word.
fn read_cell(word: &str) -> Result<Cell, String> {
    let (plays, ends) = word.split_once('>').unwrap_or((word, ""));
    Ok(Cell {
        plays: match plays {
            "-" => None,
            p => Some(read_link(p)?),
        },
        ends: match ends {
            "" => None,
            e => Some(read_link(e)?),
        },
    })
}

/// A hit's tone as its word, none for the note loop's.
fn tone_word(t: Tone) -> Option<String> {
    let alter = |a: i8| {
        if a == 0 {
            String::new()
        } else {
            format!("^{a}")
        }
    };
    Some(match t {
        Tone::Loop => return None,
        Tone::Step { step, alter: a } => format!("d{step}{}", alter(a)),
        Tone::Chord { n, alter: a } => format!("c{n}{}", alter(a)),
        Tone::Full {
            octave,
            power: false,
        } => format!("f{octave}"),
        Tone::Full {
            octave,
            power: true,
        } => format!("p{octave}"),
        Tone::Shift(s) => format!("t{s}"),
    })
}

/// A hit's tone from its word.
fn read_tone(word: &str) -> Result<Tone, String> {
    let bad = || format!("tone {word:?}");
    let (head, rest) = word.split_at_checked(1).ok_or_else(bad)?;
    let (n, alter) = rest.split_once('^').unwrap_or((rest, "0"));
    let n: i8 = n.parse().map_err(|_| bad())?;
    let alter: i8 = alter.parse().map_err(|_| bad())?;
    Ok(match head {
        "d" => Tone::Step { step: n, alter },
        "c" => Tone::Chord { n, alter },
        "f" if alter == 0 => Tone::Full {
            octave: n,
            power: false,
        },
        "p" if alter == 0 => Tone::Full {
            octave: n,
            power: true,
        },
        "t" if alter == 0 => Tone::Shift(n),
        _ => return Err(bad()),
    })
}

/// The song as text.
pub fn text(song: &Song) -> String {
    let mut out = String::from("song 1\n");
    let _ = writeln!(out, "genre {}", song.genre);
    if !song.writer.is_empty() {
        let _ = writeln!(out, "writer {}", song.writer);
    }
    let _ = writeln!(out, "seed {}", song.seed);
    let _ = writeln!(out, "bpm {}", song.bpm);
    let _ = match song.tempo_arc {
        TempoArc::Steady => writeln!(out, "tempo steady"),
        TempoArc::Accel { to, bars } => writeln!(out, "tempo accel {to} {bars}"),
        TempoArc::Breath { depth, bars } => writeln!(out, "tempo breath {depth} {bars}"),
    };
    let _ = writeln!(out, "key {}", song.home);
    let cents: Vec<String> = song.scale.cents.iter().map(u16::to_string).collect();
    let _ = writeln!(out, "scale {} | {}", cents.join(" "), song.scale.name);
    let _ = match &song.travel {
        Travel::Home => writeln!(out, "travel home"),
        Travel::Wander => writeln!(out, "travel wander"),
        Travel::Keys { every, keys } => {
            let keys: Vec<String> = keys.iter().map(i8::to_string).collect();
            writeln!(out, "travel keys {every} | {}", keys.join(" "))
        }
    };
    let r = song.bus.room;
    let _ = writeln!(
        out,
        "room {} {} {} {} {}",
        r.size, r.decay, r.tone, r.predelay, r.wet
    );
    let b = song.bus;
    let _ = writeln!(out, "mix {} {} {} {}", b.echo, b.drive, b.tape, b.gain);
    let _ = writeln!(out, "heavy {}", b.heavy);
    let _ = writeln!(out, "bar {}", song.bar);
    let end = match song.cadence.end {
        End::Tihai => "tihai",
        End::Fill => "fill",
        End::Break => "break",
    };
    let _ = writeln!(out, "cadence {} {end}", song.cadence.bars);
    let _ = write!(out, "chords {}", song.chords.bars);
    for c in &song.chords.list {
        let _ = write!(out, " {}", chord_word(c));
    }
    out.push('\n');
    for p in &song.parts {
        let tie = match p.tie {
            None => "-".to_string(),
            Some(Tie { part, stroke: None }) => part.to_string(),
            Some(Tie {
                part,
                stroke: Some(s),
            }) => format!("{part}:{s}"),
        };
        let licks = p.licks.map_or("-".to_string(), |l| l.to_string());
        let _ = write!(
            out,
            "part {:?} {:?} {} {} {} {} {} {} {} {} {} {} {} {} {} {tie} {licks}",
            p.instrument,
            p.manner,
            p.level,
            p.pan,
            p.room,
            p.echo,
            p.octave,
            p.tune,
            p.swing,
            p.varies,
            p.joins,
            u8::from(p.follows),
            u8::from(p.mute),
            u8::from(p.alone),
            u8::from(p.steady),
        );
        if p.mono {
            out.push_str(" mono");
        }
        if p.satb {
            out.push_str(" satb");
        }
        let _ = writeln!(out, " | {}", p.name);
    }
    for ph in &song.phrases {
        let _ = write!(out, "phrase {}", ph.hold);
        if let Some(f) = &ph.fresh {
            let _ = write!(out, " fresh {} ", f.base);
            let _ = match f.stroke {
                None => write!(out, "-"),
                Some(s) => write!(out, "{s}"),
            };
            write_writes(&mut out, &f.writes);
        }
        if let Some(c) = ph.carry {
            let _ = write!(out, " carry {c}");
        }
        if let Some(g) = ph.grow {
            let _ = write!(out, " grow {} {}", g.cell, g.most);
        }
        let _ = writeln!(out, " | {}", ph.name);
        for w in &ph.ways {
            let _ = write!(out, "way {} ", w.often);
            write_body(&mut out, &w.body);
            out.push('\n');
        }
    }
    for s in &song.sections {
        let _ = write!(out, "section {:?} {} {}", s.kind, s.bars, s.energy);
        if let Some(c) = &s.chords {
            let _ = write!(out, " chords {}", link_word(c));
        }
        out.push_str(" |");
        for c in &s.cells {
            let _ = write!(out, " {}", cell_word(c));
        }
        out.push('\n');
    }
    out
}

/// A way's body as its words.
fn write_body(out: &mut String, body: &Body) {
    match body {
        Body::Line(l) => {
            let turn = match l.turn {
                Turn::Free => "free",
                Turn::WithSection => "section",
            };
            let _ = write!(out, "{turn} {}/{} |", l.speed.num, l.speed.den);
            for s in &l.steps {
                let _ = write!(out, " {}", s.len);
                if let Some(h) = s.hit {
                    let loud = match h.loud {
                        Loud::Ghost => 'g',
                        Loud::Soft => 's',
                        Loud::Plain => 'p',
                        Loud::Accent => 'a',
                    };
                    let _ = write!(out, ":{}:{loud}", h.stroke);
                    if let Some(t) = tone_word(h.tone) {
                        let _ = write!(out, ":{t}");
                    }
                }
            }
            out.push_str(" |");
            for n in &l.notes {
                let _ = write!(out, " {n}");
            }
        }
        Body::Chain(links) => {
            out.push_str("chain |");
            for l in links {
                let _ = write!(out, " {}", link_word(l));
            }
        }
        Body::Layers(layers) => {
            out.push_str("layers |");
            for l in layers {
                let fit = match l.fit {
                    Fit::Once => "",
                    Fit::Longest => "~",
                };
                let _ = write!(out, " {}{fit}", link_word(&l.link));
            }
        }
        Body::Chords(row) => {
            out.push_str("chords |");
            for c in row {
                let _ = write!(out, " {}:{}", c.len, chord_word(&c.chord));
            }
        }
    }
}

/// A way's body from its kind word and what follows the bar.
fn read_body(w: &mut Words, tail: &str) -> Result<Body, String> {
    Ok(match w.word()? {
        t @ ("free" | "section") => {
            let turn = if t == "free" {
                Turn::Free
            } else {
                Turn::WithSection
            };
            let speed = w.word()?;
            let (num, den) = speed
                .split_once('/')
                .and_then(|(n, d)| Some((n.parse().ok()?, d.parse().ok()?)))
                .ok_or_else(|| format!("speed {speed:?}"))?;
            let (steps, notes) = tail.split_once('|').unwrap_or((tail, ""));
            let steps = steps
                .split_whitespace()
                .map(step)
                .collect::<Result<Vec<_>, _>>()?;
            let notes = notes
                .split_whitespace()
                .map(|n| n.parse().map_err(|_| format!("note {n:?}")))
                .collect::<Result<Vec<i8>, _>>()?;
            Body::Line(Line {
                steps,
                turn,
                speed: Speed { num, den },
                notes,
            })
        }
        "chain" => Body::Chain(
            tail.split_whitespace()
                .map(read_link)
                .collect::<Result<_, _>>()?,
        ),
        "layers" => Body::Layers(
            tail.split_whitespace()
                .map(|l| {
                    let (l, fit) = match l.strip_suffix('~') {
                        Some(l) => (l, Fit::Longest),
                        None => (l, Fit::Once),
                    };
                    Ok(Layer {
                        link: read_link(l)?,
                        fit,
                    })
                })
                .collect::<Result<_, String>>()?,
        ),
        "chords" => Body::Chords(
            tail.split_whitespace()
                .map(|c| {
                    let (len, chord) = c.split_once(':').ok_or(format!("chord {c:?}"))?;
                    Ok(Change {
                        len: len.parse().map_err(|_| format!("chord {c:?}"))?,
                        chord: read_chord(chord)?,
                    })
                })
                .collect::<Result<_, String>>()?,
        ),
        x => return Err(format!("way {x:?}")),
    })
}

/// One line's words after its keyword, and where it is for errors.
struct Words<'a> {
    line: &'a str,
    words: std::iter::Peekable<std::str::SplitWhitespace<'a>>,
}

impl<'a> Words<'a> {
    fn word(&mut self) -> Result<&'a str, String> {
        self.words
            .next()
            .ok_or_else(|| format!("{:?} is too short", self.line))
    }

    fn num<T: std::str::FromStr>(&mut self) -> Result<T, String> {
        let w = self.word()?;
        w.parse().map_err(|_| format!("{w:?} in {:?}", self.line))
    }

    fn flag(&mut self) -> Result<bool, String> {
        match self.word()? {
            "0" => Ok(false),
            "1" => Ok(true),
            w => Err(format!("{w:?} in {:?}", self.line)),
        }
    }

    /// The next word is `w`: taken.
    fn eat(&mut self, w: &str) -> bool {
        let here = self.words.peek() == Some(&w);
        if here {
            self.words.next();
        }
        here
    }

    fn done(&mut self) -> Result<(), String> {
        match self.words.next() {
            None => Ok(()),
            Some(w) => Err(format!("{w:?} left over in {:?}", self.line)),
        }
    }
}

/// The value of `all` whose name (as `{:?}` writes it) is `word`.
fn named<T: std::fmt::Debug + Copy>(all: &[T], word: &str) -> Result<T, String> {
    all.iter()
        .copied()
        .find(|t| format!("{t:?}") == word)
        .ok_or_else(|| format!("no {word:?}"))
}

/// A song from its text; anything that is not a whole, sound song is an
/// error naming the line.
pub fn read(text: &str) -> Result<Song, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    if lines.next() != Some("song 1") {
        return Err("not a song".into());
    }
    let mut song = Song::blank(0);
    song.sections.clear();
    for line in lines {
        let (head, tail) = line.split_once('|').unwrap_or((line, ""));
        let mut w = Words {
            line,
            words: head.split_whitespace().peekable(),
        };
        let rest = |key: &str| line.strip_prefix(key).map_or("", str::trim).to_string();
        match w.word()? {
            "genre" => song.genre = rest("genre"),
            "writer" => song.writer = w.word()?.to_string(),
            "seed" => song.seed = w.num()?,
            "bpm" => song.bpm = w.num()?,
            "tempo" => {
                song.tempo_arc = match w.word()? {
                    "steady" => TempoArc::Steady,
                    "accel" => TempoArc::Accel {
                        to: w.num()?,
                        bars: w.num()?,
                    },
                    "breath" => TempoArc::Breath {
                        depth: w.num()?,
                        bars: w.num()?,
                    },
                    x => return Err(format!("tempo {x:?}")),
                }
            }
            "key" => song.home = w.num()?,
            "scale" => {
                let mut cents = Vec::new();
                for c in w.words.by_ref() {
                    cents.push(c.parse().map_err(|_| format!("{c:?} in {line:?}"))?);
                }
                song.scale = Scale {
                    name: tail.trim().to_string(),
                    cents,
                };
            }
            "travel" => {
                song.travel = match w.word()? {
                    "home" => Travel::Home,
                    "wander" => Travel::Wander,
                    "keys" => Travel::Keys {
                        every: w.num()?,
                        keys: tail
                            .split_whitespace()
                            .map(|k| k.parse().map_err(|_| format!("key {k:?}")))
                            .collect::<Result<_, _>>()?,
                    },
                    x => return Err(format!("travel {x:?}")),
                }
            }
            "room" => {
                song.bus.room = Room {
                    size: w.num()?,
                    decay: w.num()?,
                    tone: w.num()?,
                    predelay: w.num()?,
                    wet: w.num()?,
                }
            }
            "mix" => {
                song.bus = Bus {
                    room: song.bus.room,
                    echo: w.num()?,
                    drive: w.num()?,
                    heavy: song.bus.heavy,
                    tape: w.num()?,
                    gain: w.num()?,
                }
            }
            "heavy" => song.bus.heavy = w.num()?,
            "bar" => song.bar = w.num()?,
            "cadence" => {
                let bars = w.num()?;
                let end = match w.word()? {
                    "tihai" => End::Tihai,
                    "fill" => End::Fill,
                    "break" => End::Break,
                    x => return Err(format!("cadence {x:?}")),
                };
                song.cadence = Cadence { bars, end };
            }
            "chords" => {
                let bars = w.num()?;
                let list = w.words.by_ref().map(read_chord).collect::<Result<_, _>>()?;
                song.chords = Chords { list, bars };
            }
            "part" => {
                let instrument = named(&Instrument::ALL, w.word()?)?;
                let manner = named(&MANNERS, w.word()?)?;
                let mut p = Part::new(tail.trim(), instrument, manner);
                p.level = w.num()?;
                p.pan = w.num()?;
                p.room = w.num()?;
                p.echo = w.num()?;
                p.octave = w.num()?;
                p.tune = w.num()?;
                p.swing = w.num()?;
                p.varies = w.num()?;
                p.joins = w.num()?;
                p.follows = w.flag()?;
                p.mute = w.flag()?;
                p.alone = w.flag()?;
                p.steady = w.flag()?;
                p.tie = match w.word()? {
                    "-" => None,
                    t => {
                        let (part, stroke) = t.split_once(':').unwrap_or((t, ""));
                        let bad = || format!("tie {t:?}");
                        Some(Tie {
                            part: part.parse().map_err(|_| bad())?,
                            stroke: match stroke {
                                "" => None,
                                s => Some(s.parse().map_err(|_| bad())?),
                            },
                        })
                    }
                };
                p.licks = match w.word()? {
                    "-" => None,
                    l => Some(l.parse().map_err(|_| format!("licks {l:?}"))?),
                };
                p.mono = w.eat("mono");
                p.satb = w.eat("satb");
                song.parts.push(p);
            }
            "phrase" => {
                let hold = w.num()?;
                let fresh = if w.eat("fresh") {
                    Some(Fresh {
                        base: w.num()?,
                        stroke: match w.word()? {
                            "-" => None,
                            s => Some(s.parse().map_err(|_| format!("stroke {s:?} in {line:?}"))?),
                        },
                        writes: read_writes(&mut w, 0)?,
                    })
                } else {
                    None
                };
                let carry = if w.eat("carry") { Some(w.num()?) } else { None };
                let grow = if w.eat("grow") {
                    Some(Grow {
                        cell: w.num()?,
                        most: w.num()?,
                    })
                } else {
                    None
                };
                song.phrases.push(Phrase {
                    name: tail.trim().to_string(),
                    ways: Vec::new(),
                    hold,
                    fresh,
                    carry,
                    grow,
                });
            }
            "way" => {
                let often = match w.words.peek().map(|x| x.parse::<u8>()) {
                    Some(Ok(o)) => {
                        w.words.next();
                        o
                    }
                    _ => 1,
                };
                let body = read_body(&mut w, tail)?;
                song.phrases
                    .last_mut()
                    .ok_or("a way before any phrase")?
                    .ways
                    .push(Way { often, body });
            }
            "section" => {
                let kind: Kind = named(&KINDS, w.word()?)?;
                let bars = w.num()?;
                let energy = w.num()?;
                let chords = if w.eat("chords") {
                    Some(read_link(w.word()?)?)
                } else {
                    None
                };
                let cells = tail
                    .split_whitespace()
                    .map(read_cell)
                    .collect::<Result<Vec<_>, _>>()?;
                song.sections.push(Section {
                    kind,
                    bars,
                    energy,
                    cells,
                    chords,
                });
            }
            x => return Err(format!("{x:?}: not part of a song")),
        }
        if !line.starts_with("genre") {
            w.done()?;
        }
    }
    song.check()?;
    Ok(song)
}

/// A theme writer, as its words.
fn write_writes(out: &mut String, w: &Writes) {
    let _ = match w {
        Writes::Chug { stream } => write!(out, " chug {stream}"),
        Writes::Arp { stream } => write!(out, " arp {stream}"),
        Writes::Walk { stream, leap, span } => write!(out, " walk {stream} {leap} {span}"),
        Writes::Repeat { rep, of } => {
            let _ = write!(out, " repeat {rep}");
            write_writes(out, of);
            Ok(())
        }
    };
}

/// A theme writer from its words, at most [`crate::fresh::MAX_DEPTH`] repeats deep.
fn read_writes(w: &mut Words, depth: usize) -> Result<Writes, String> {
    Ok(match w.word()? {
        "chug" => Writes::Chug { stream: w.num()? },
        "arp" => Writes::Arp { stream: w.num()? },
        "walk" => Writes::Walk {
            stream: w.num()?,
            leap: w.num()?,
            span: w.num()?,
        },
        "repeat" if depth < crate::fresh::MAX_DEPTH => Writes::Repeat {
            rep: w.num()?,
            of: Box::new(read_writes(w, depth + 1)?),
        },
        x => return Err(format!("{x:?} in {:?}", w.line)),
    })
}

/// A step: `len`, or `len:stroke:loud[:tone]` with loud `g`, `s`, `p` or `a`.
fn step(word: &str) -> Result<Step, String> {
    let bad = || format!("step {word:?}");
    let mut parts = word.split(':');
    let len = parts.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
    let hit = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (None, None, None, None) => None,
        (Some(stroke), Some(loud), tone, None) => Some(Hit {
            stroke: stroke.parse().map_err(|_| bad())?,
            loud: match loud {
                "g" => Loud::Ghost,
                "s" => Loud::Soft,
                "p" => Loud::Plain,
                "a" => Loud::Accent,
                _ => return Err(bad()),
            },
            tone: tone.map_or(Ok(Tone::Loop), read_tone)?,
        }),
        _ => return Err(bad()),
    };
    Ok(Step { len, hit })
}
