//! What the crate promises, held from its own docs: the song's numbers
//! ([`song`]), its text ([`texts`]), the reading of a round ([`reading`]),
//! the edits ([`edits`]), the themes a phrase writes ([`themes`]), the
//! conductor ([`conducting`]) and the instruments ([`instruments`]).
//!
//! Most tests are properties over songs made by [`any_song`] from a seed:
//! the same songs every run, no clock.

use crate::unfold::playing;
use crate::{
    Body, Bus, Cadence, Cell, Change, Chord, Chords, End, Fit, Fresh, Grow, Hit, Instrument, KINDS,
    Layer, Line, Link, Loud, Manner, Part, Phrase, Pick, Played, Quality, Room, Scale, Section,
    Seventh, Song, Speed, Step, TempoArc, Tie, Tone, Travel, Turn, Way, Writes,
};
use seed::Rng;

mod conducting;
mod edits;
mod instruments;
mod reading;
mod song;
mod texts;
mod themes;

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
const LOUDS: [Loud; 4] = [Loud::Ghost, Loud::Soft, Loud::Plain, Loud::Accent];
const QUALITIES: [Quality; 5] = [
    Quality::Scale,
    Quality::Major,
    Quality::Minor,
    Quality::Diminished,
    Quality::Augmented,
];
const SEVENTHS: [Seventh; 3] = [Seventh::None, Seventh::Natural, Seventh::Major];

fn among<T: Copy>(r: &mut Rng, items: &[T]) -> T {
    *r.pick(items).unwrap()
}

/// A whole number from `lo` to `hi`, both included.
fn between(r: &mut Rng, lo: i32, hi: i32) -> i32 {
    lo + r.below((hi - lo + 1) as usize) as i32
}

fn rest(len: u16) -> Step {
    Step { len, hit: None }
}

/// A plain hit of `stroke` on the note loop.
fn strike(len: u16, stroke: u8) -> Step {
    Step {
        len,
        hit: Some(Hit::new(stroke, Loud::Plain)),
    }
}

/// A plain note on scale step `step`.
fn tone(len: u16, step: i8) -> Step {
    Step {
        len,
        hit: Some(Hit {
            stroke: 0,
            loud: Loud::Plain,
            tone: Tone::Step { step, alter: 0 },
        }),
    }
}

/// A line of `steps` that starts with its section.
fn line(steps: Vec<Step>) -> Line {
    Line {
        turn: Turn::WithSection,
        speed: Speed::SAME,
        notes: vec![0],
        steps,
    }
}

fn phrase(body: Body) -> Phrase {
    Phrase::of(String::new(), body)
}

/// A phrase whose ways are `lines`, each chosen as often.
fn ways(lines: Vec<Line>) -> Phrase {
    let mut p = phrase(Body::Chain(Vec::new()));
    p.ways = lines.into_iter().map(Way::of).collect();
    p
}

fn chain(links: &[Link]) -> Phrase {
    phrase(Body::Chain(links.to_vec()))
}

/// One part playing `link` through one section of `bars` bars of four beats.
fn solo(instrument: Instrument, phrases: Vec<Phrase>, link: Link, bars: u8) -> Song {
    let mut s = Song::blank(7);
    s.parts.push(Part::new("solo", instrument, Manner::Melody));
    s.phrases = phrases;
    s.sections[0].bars = bars;
    s.sections[0].cells = vec![Cell {
        plays: Some(link),
        ends: None,
    }];
    s
}

/// The line part `part` plays in section `k` of `round`.
fn played_line(song: &Song, round: u64, k: usize, part: usize) -> Line {
    playing(song, round, k, part).unwrap().2
}

/// A line's notes: (the tick each starts at, its ticks, its hit).
fn notes_of(l: &Line) -> Vec<(u64, u16, Hit)> {
    let mut at = 0;
    let mut out = Vec::new();
    for s in &l.steps {
        if let Some(h) = s.hit {
            out.push((at, s.len, h));
        }
        at += u64::from(s.len);
    }
    out
}

/// A line's notes as (tick, ticks, scale step): for lines of [`tone`]s.
fn tones_of(l: &Line) -> Vec<(u64, u16, i8)> {
    notes_of(l)
        .into_iter()
        .map(|(at, len, h)| match h.tone {
            Tone::Step { step, .. } => (at, len, step),
            t => panic!("not a scale step: {t:?}"),
        })
        .collect()
}

fn any_tone(r: &mut Rng) -> Tone {
    match r.below(6) {
        0 => Tone::Step {
            step: between(r, -7, 9) as i8,
            alter: between(r, -1, 1) as i8,
        },
        1 => Tone::Chord {
            n: between(r, 1, 9) as i8,
            alter: between(r, -1, 1) as i8,
        },
        2 => Tone::Full {
            octave: between(r, -1, 1) as i8,
            power: r.chance(0.5),
        },
        3 => Tone::Shift(between(r, -5, 5) as i8),
        _ => Tone::Loop,
    }
}

fn any_chord(r: &mut Rng) -> Chord {
    Chord {
        root: between(r, -3, 9) as i8,
        alter: between(r, -1, 1) as i8,
        quality: among(r, &QUALITIES),
        seventh: among(r, &SEVENTHS),
        inversion: r.below(4) as u8,
        sus: r.chance(0.2),
    }
}

/// A line of one to ten steps, every step with a length.
fn any_line(r: &mut Rng) -> Line {
    let steps = (0..1 + r.below(10))
        .map(|_| Step {
            len: among(r, &[6u16, 12, 24, 24, 48, 96]),
            hit: r.chance(0.6).then(|| Hit {
                stroke: r.below(4) as u8,
                loud: among(r, &LOUDS),
                tone: any_tone(r),
            }),
        })
        .collect();
    let (num, den) = among(r, &[(1, 1), (1, 1), (2, 1), (1, 2), (3, 2), (145, 144)]);
    Line {
        steps,
        turn: among(r, &[Turn::Free, Turn::WithSection]),
        speed: Speed { num, den },
        notes: (0..1 + r.below(5))
            .map(|_| between(r, -7, 9) as i8)
            .collect(),
    }
}

fn any_fresh(r: &mut Rng) -> Fresh {
    let stream = r.below(5000) as u64;
    Fresh {
        base: r.below(5000) as u64,
        writes: match r.below(4) {
            0 => Writes::Chug { stream },
            1 => Writes::Arp { stream },
            2 => Writes::Walk {
                stream,
                leap: between(r, 1, 12) as i8,
                span: between(r, 0, 48) as i8,
            },
            _ => Writes::Repeat {
                rep: 1 + r.below(3) as u8,
                of: Box::new(Writes::Arp { stream }),
            },
        },
        stroke: r.chance(0.3).then(|| r.below(4) as u8),
    }
}

/// A link to one of the first `limit` of `phrases`, played in any way a
/// song allows.
fn any_link(r: &mut Rng, phrases: &[Phrase], limit: usize) -> Link {
    let phrase = r.below(limit);
    let pick = match r.below(4) {
        0 => Pick::Fresh,
        1 => Pick::Fixed(r.below(phrases[phrase].ways.len()) as u8),
        _ => Pick::Same,
    };
    let played = if r.chance(0.4) {
        Played {
            stretch: between(r, -2, 1) as i8,
            shift: between(r, -3, 3) as i8,
            upside: r.chance(0.3),
            backwards: r.chance(0.3),
            tremolo: r.chance(0.3),
            times: 1 + r.below(3) as u8,
        }
    } else {
        Played::AS_WRITTEN
    };
    Link {
        phrase,
        pick,
        changed: r.chance(0.2),
        played,
    }
}

/// A whole song from `seed`, using everything a song can hold: lines of
/// several ways, themes a phrase writes, carried and growing phrases, rows
/// of chords, chains and layers, endings, ties and licks.
fn any_song(seed: u64) -> Song {
    let r = &mut Rng::new(seed);
    let mut s = Song::blank(seed);
    let names = ["", "Chugs", "Drop beat", "Blast (Verse)"];
    s.genre = among(r, &["", "Thall", "Death doom"]).to_string();
    s.writer = among(r, &["", "rules"]).to_string();
    s.bpm = r.range(20.0, 399.0);
    s.tempo_arc = match r.below(3) {
        0 => TempoArc::Steady,
        1 => TempoArc::Accel {
            to: r.range(0.25, 3.9),
            bars: 1 + r.below(16) as u16,
        },
        _ => TempoArc::Breath {
            depth: r.unit() * 0.5,
            bars: 1 + r.below(16) as u16,
        },
    };
    s.home = between(r, 12, 108) as u8;
    s.scale = match r.below(3) {
        0 => Scale {
            name: "slendro".into(),
            cents: vec![0, 240, 480, 720, 960],
        },
        1 => Scale {
            name: "just raga".into(),
            cents: vec![0, 112, 386, 498, 702, 814, 1088],
        },
        _ => s.scale,
    };
    s.travel = match r.below(3) {
        0 => Travel::Home,
        1 => Travel::Wander,
        _ => Travel::Keys {
            every: 1 + r.below(3) as u8,
            keys: (0..1 + r.below(4))
                .map(|_| between(r, -12, 12) as i8)
                .collect(),
        },
    };
    s.bus = Bus {
        room: Room {
            size: r.range(0.1, 2.0),
            decay: r.range(0.1, 4.0),
            tone: r.range(500.0, 9000.0),
            predelay: r.unit() * 0.1,
            wet: r.unit(),
        },
        echo: r.below(200) as u16,
        drive: r.unit(),
        heavy: r.range(0.3, 2.4),
        tape: r.unit(),
        gain: r.range(0.5, 2.0),
    };
    s.bar = among(r, &[288u16, 384, 480]);
    s.cadence = Cadence {
        bars: 1 + r.below(8) as u8,
        end: among(r, &[End::Tihai, End::Fill, End::Break]),
    };
    s.chords = Chords {
        list: (0..1 + r.below(4)).map(|_| any_chord(r)).collect(),
        bars: 1 + r.below(3) as u8,
    };
    for _ in 0..1 + r.below(5) {
        let mut p = Part::new(
            among(r, &["Kit", "Lead guitar", "", "Bass 2"]),
            among(r, &Instrument::ALL),
            among(r, &MANNERS),
        );
        p.level = r.range(0.0, 2.0);
        p.pan = r.bipolar();
        p.room = r.unit();
        p.echo = r.unit();
        p.octave = between(r, -3, 4) as i8;
        p.tune = r.range(0.5, 2.0);
        p.swing = r.unit();
        p.varies = r.unit();
        p.joins = r.unit();
        p.follows = r.chance(0.3);
        p.mute = r.chance(0.2);
        p.alone = r.chance(0.2);
        p.steady = r.chance(0.2);
        p.mono = r.chance(0.2);
        p.satb = r.chance(0.2);
        s.parts.push(p);
    }
    // Lines first, then rows of chords, then chains and layers of those: a
    // phrase names only phrases before it, so none names itself.
    for i in 0..3 + r.below(4) {
        let mut p = phrase(Body::Chain(Vec::new()));
        p.name = among(r, &names).to_string();
        p.ways = (0..1 + r.below(3))
            .map(|_| Way {
                often: r.below(4) as u8,
                body: Body::Line(any_line(r)),
            })
            .collect();
        p.hold = 1 + r.below(3) as u8;
        p.fresh = r.chance(0.25).then(|| any_fresh(r));
        p.carry = r.chance(0.2).then(|| r.unit());
        if i > 0 && r.chance(0.2) {
            p.grow = Some(Grow {
                cell: r.below(i),
                most: 2 + r.below(4) as u8,
            });
        }
        s.phrases.push(p);
    }
    let rows_at = s.phrases.len();
    let rows = 1 + r.below(2);
    for _ in 0..rows {
        let mut p = phrase(Body::Chain(Vec::new()));
        p.ways = (0..1 + r.below(2))
            .map(|_| Way {
                often: 1 + r.below(3) as u8,
                body: Body::Chords(
                    (0..1 + r.below(4))
                        .map(|_| Change {
                            chord: any_chord(r),
                            len: among(r, &[0u16, 96, 192, 384]),
                        })
                        .collect(),
                ),
            })
            .collect();
        s.phrases.push(p);
    }
    let simple = s.phrases.len();
    for _ in 0..r.below(4) {
        let n = 1 + r.below(4);
        let body = if r.chance(0.5) {
            Body::Chain((0..n).map(|_| any_link(r, &s.phrases, simple)).collect())
        } else {
            Body::Layers(
                (0..n)
                    .map(|_| Layer {
                        link: any_link(r, &s.phrases, simple),
                        fit: among(r, &[Fit::Once, Fit::Longest]),
                    })
                    .collect(),
            )
        };
        let mut p = phrase(body);
        p.name = among(r, &names).to_string();
        p.carry = r.chance(0.2).then(|| r.unit());
        if r.chance(0.2) {
            p.grow = Some(Grow {
                cell: r.below(simple),
                most: 2 + r.below(4) as u8,
            });
        }
        s.phrases.push(p);
    }
    if s.phrases.len() > simple && r.chance(0.3) {
        let deep = Link::to(simple + r.below(s.phrases.len() - simple));
        s.phrases.push(chain(&[deep]));
    }
    let (parts, all) = (s.parts.len(), s.phrases.len());
    let sections = (0..1 + r.below(4))
        .map(|_| Section {
            kind: among(r, &KINDS),
            bars: 1 + r.below(3) as u8,
            energy: r.unit(),
            cells: (0..parts)
                .map(|_| {
                    if r.chance(0.15) {
                        return Cell::SILENT;
                    }
                    Cell {
                        plays: Some(any_link(r, &s.phrases, all)),
                        ends: r.chance(0.2).then(|| any_link(r, &s.phrases, all)),
                    }
                })
                .collect(),
            chords: r.chance(0.4).then(|| Link {
                pick: among(r, &[Pick::Same, Pick::Fresh]),
                ..Link::to(rows_at + r.below(rows))
            }),
        })
        .collect();
    s.sections = sections;
    if parts > 1 && r.chance(0.3) {
        s.parts[1].tie = Some(Tie {
            part: 0,
            stroke: r.chance(0.5).then(|| r.below(4) as u8),
        });
    }
    if r.chance(0.3) {
        s.parts[0].licks = Some(r.below(all));
    }
    s
}

#[test]
fn the_songs_the_tests_are_made_of_hold_together() {
    for seed in 0..300 {
        assert_eq!(any_song(seed).check(), Ok(()), "seed {seed}");
    }
}
