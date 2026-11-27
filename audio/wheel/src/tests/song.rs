//! The song's own numbers: lines, ways, scales and chords, keys, and what
//! [`Song::check`] refuses.

use super::{any_line, any_song, chain, line, phrase, rest, strike, tone, ways};
use crate::{
    Body, Cell, Change, Chord, Fresh, Grow, Layer, Line, Link, Loud, MAX_DEPTH, Part, Phrase, Pick,
    Quality, Scale, Seventh, Song, Speed, TICKS, TempoArc, Tie, Travel, Writes, main_stroke,
    swing_late,
};
use seed::Rng;

#[test]
fn a_line_counts_its_ticks_hits_and_strokes() {
    let l = line(vec![strike(24, 2), rest(12), strike(48, 9), strike(6, 2)]);
    assert_eq!(l.ticks(), 90);
    assert_eq!(
        [l.start_of(0), l.start_of(2), l.start_of(4), l.start_of(99)],
        [0, 36, 90, 90]
    );
    assert_eq!(l.hits(), 3);
    assert_eq!((l.main_stroke(), l.most_struck()), (2, 2));
    // A turn is never no time at all, and a line of rests has no stroke.
    let none = line(Vec::new());
    assert_eq!((none.ticks(), none.hits()), (1, 0));
    assert_eq!((none.main_stroke(), none.most_struck()), (7, 0));
    // The last of equals; the conductor's count leaves out strokes past 7,
    // the kit's count takes every one.
    assert_eq!(main_stroke(&[strike(1, 1), strike(1, 5)]), 5);
    let kit = line(vec![
        strike(1, 3),
        strike(1, 40),
        strike(1, 40),
        strike(1, 200),
    ]);
    assert_eq!((kit.main_stroke(), kit.most_struck()), (3, 40));
    // Into a line with room, a copy keeps the room it was given.
    let mut room = Line::room();
    let (steps, notes) = (room.steps.as_ptr(), room.notes.as_ptr());
    room.clone_from(&l);
    assert_eq!(room, l);
    assert_eq!((room.steps.as_ptr(), room.notes.as_ptr()), (steps, notes));
}

#[test]
fn softer_goes_down_to_a_ghost_and_stays() {
    let down = [
        Loud::Accent,
        Loud::Plain,
        Loud::Soft,
        Loud::Ghost,
        Loud::Ghost,
    ];
    for pair in down.windows(2) {
        assert_eq!(pair[0].softer(), pair[1]);
    }
}

#[test]
fn a_phrase_grows_a_cell_a_round_and_loses_them_again() {
    for most in 0..=20u8 {
        let g = Grow { cell: 0, most };
        let top = u64::from(most.max(2)) - 1;
        assert_eq!(g.cells(0), 0);
        let cells: Vec<u64> = (0..100).map(|r| g.cells(r)).collect();
        assert_eq!(cells.iter().max(), Some(&top));
        for pair in cells.windows(2) {
            assert_eq!(pair[0].abs_diff(pair[1]), 1, "most {most}: {cells:?}");
        }
        assert_eq!(g.cells(2 * top), 0);
    }
}

/// A phrase of lines, way `k` chosen `often[k]`.
fn chosen(often: &[u8]) -> Phrase {
    let mut p = ways(
        (0..often.len())
            .map(|k| line(vec![strike(24, k as u8)]))
            .collect(),
    );
    for (w, o) in p.ways.iter_mut().zip(often) {
        w.often = *o;
    }
    p
}

#[test]
fn a_way_is_drawn_by_how_often_it_is_chosen() {
    let p = chosen(&[2, 0, 3, 1]);
    // Over one whole turn of the hash each way comes up as often as it is chosen.
    let mut drawn = [0u8; 4];
    for h in 0..6 {
        drawn[p.draw(h)] += 1;
    }
    assert_eq!(drawn, [2, 0, 3, 1]);
    // Another way is never the same one, never one that is never chosen,
    // and again by how often.
    for way in 0..4 {
        let total: u64 = (0..4).filter(|k| *k != way).map(|k| [2, 0, 3, 1][k]).sum();
        let mut drawn = [0u64; 4];
        for h in 0..total {
            drawn[p.other(way, h)] += 1;
        }
        for k in 0..4 {
            let want = if k == way { 0 } else { [2, 0, 3, 1][k] };
            assert_eq!(drawn[k], want, "from way {way}");
        }
    }
    // With every way as often: the ones after it, in order.
    let even = chosen(&[1, 1, 1, 1, 1]);
    for way in 0..5 {
        for h in 0..40u64 {
            assert_eq!(even.other(way, h), (way + 1 + (h % 4) as usize) % 5);
        }
    }
    // Nothing else to choose: the way stays, and a draw of nothing is the first.
    assert_eq!(chosen(&[1, 0, 0]).other(0, 5), 0);
    assert_eq!(chosen(&[0, 0]).draw(9), 0);
    assert_eq!(chosen(&[3]).other(0, 1), 0);
}

#[test]
fn the_way_of_a_round_holds_then_moves_to_another() {
    for seed in 0..40u64 {
        let r = &mut Rng::new(seed);
        let mut p = chosen(&[
            0,
            1 + r.below(3) as u8,
            r.below(4) as u8,
            1,
            r.below(4) as u8,
        ]);
        p.hold = 1 + r.below(4) as u8;
        let hold = u64::from(p.hold);
        // Round 0 plays the first way that is chosen at all.
        assert_eq!(p.way(seed, 0), 1);
        let mut moved = 0;
        for round in 0..60 {
            let way = p.way(seed, round);
            assert!(p.ways[way].often > 0, "a way never chosen plays");
            let next = p.way(seed, round + 1);
            if (round + 1) % hold == 0 {
                assert_ne!(
                    way, next,
                    "seed {seed} round {round}: the way did not move on"
                );
                moved += 1;
            } else {
                assert_eq!(way, next, "seed {seed} round {round}: the way was not held");
            }
        }
        assert!(moved > 0);
    }
    // One way: always it. A phrase that writes its own themes: a new one
    // every `hold` rounds, never coming back.
    assert_eq!(chosen(&[1]).way(3, 1000), 0);
    let mut fresh = chosen(&[1]);
    fresh.hold = 3;
    fresh.fresh = Some(Fresh {
        base: 0,
        writes: Writes::Arp { stream: 1 },
        stroke: None,
    });
    assert_eq!(
        [0, 2, 3, 300].map(|round| fresh.way(9, round)),
        [0, 0, 1, 100]
    );
    assert!(phrase(Body::Chords(Vec::new())).chords() && !chosen(&[1]).chords());
}

#[test]
fn a_scale_step_is_an_octave_above_the_same_step_below() {
    for seed in 0..60 {
        let scale = any_song(seed).scale;
        let n = scale.steps();
        assert_eq!(n as usize, scale.cents.len());
        for d in -3 * n..3 * n {
            assert_eq!(scale.cents_of(d + n), scale.cents_of(d) + 1200);
            assert!(scale.cents_of(d) < scale.cents_of(d + 1), "the scale rises");
        }
        assert_eq!(scale.cents_of(0), 0);
        assert_eq!(scale.feeling(0), scale.feeling(n as i8));
    }
    // A scale of no steps (never a song's) still answers.
    let none = Scale {
        name: String::new(),
        cents: Vec::new(),
    };
    assert_eq!((none.steps(), none.cents_of(-2)), (1, -2400));
    let minor = Song::blank(0).scale;
    let words = [0, 1, 2, 3, 4, 5, 6].map(|d| minor.feeling(d));
    assert_eq!(
        words,
        ["home", "lift", "dream", "away", "tense", "longing", "edge"]
    );
    let chromatic = Scale {
        name: String::new(),
        cents: (0..12).map(|k| k * 100).collect(),
    };
    assert_eq!(chromatic.feeling(-1), "colour");
}

#[test]
fn a_chords_tones_stay_within_an_octave_of_a_root_in_the_first() {
    for seed in 0..400 {
        let r = &mut Rng::new(seed);
        let scale = any_song(seed).scale;
        let c = super::any_chord(r);
        let (tones, n, bass) = scale.tones(c);
        let [root, third, fifth, seventh] = tones;
        assert_eq!(n, if c.seventh == Seventh::None { 3 } else { 4 });
        assert_eq!(bass, usize::from(c.inversion).min(n - 1));
        assert!(root < third && third < fifth, "{c:?}: {tones:?}");
        assert!(fifth - root < 1200, "{c:?}: {tones:?}");
        if n == 4 {
            assert!(fifth < seventh, "{c:?}: {tones:?}");
        } else {
            assert_eq!(seventh, root);
        }
        if c.sus {
            assert_eq!(third - root, 500);
        }
        // A chord built by its quality (a borrowed chord always is).
        if c.quality != Quality::Scale || c.alter != 0 {
            assert!((0..1200).contains(&root), "{c:?}: {tones:?}");
            assert!(seventh - root < 1200, "{c:?}: {tones:?}");
            let want = match c.quality {
                Quality::Major => (400, 700),
                Quality::Minor | Quality::Scale => (300, 700),
                Quality::Diminished => (300, 600),
                Quality::Augmented => (400, 800),
            };
            assert_eq!(fifth - root, want.1);
            assert!(c.sus || third - root == want.0);
        }
        // A tone of the chord by number: 1, 3, 5 and 7 its tones, the
        // others steps above its root, 8 and up an octave higher.
        let at = |k: i32| Scale::chord_tone(&tones, n, k);
        assert_eq!([at(1), at(3), at(5)], [root, third, fifth]);
        assert_eq!(at(7), if n == 4 { seventh } else { root + 1000 });
        assert_eq!([at(2), at(4), at(6)], [root + 200, root + 500, root + 900]);
        for k in 1..8 {
            assert_eq!(at(k + 7), at(k) + 1200);
        }
        assert_eq!(at(-4), root, "a tone before the first is the first");
        // The chord as a guitar plays it: root, fifth, and an octave up
        // root, third, fifth, root.
        let six = scale.chord(c, 1);
        let base = six[0];
        assert_eq!([six[2], six[5]], [base + 1200, base + 2400]);
        assert_eq!(six[4] - six[1], 1200);
        assert!(six.windows(2).all(|w| w[0] < w[1]), "{c:?}: {six:?}");
    }
}

#[test]
fn chords_are_named_from_the_key_note() {
    // A minor: A is MIDI 45.
    let s = Song::blank(0);
    let on = |root: i8| Chord::on(root, Quality::Scale);
    let short = |c: Chord| s.chord_name(c, 0);
    assert_eq!(
        [0, 1, 2, 3, 4, 5, 6].map(|d| short(on(d))),
        ["Am", "Bdim", "C", "Dm", "Em", "F", "G"]
    );
    let seventh = Chord {
        seventh: Seventh::Natural,
        ..on(0)
    };
    assert_eq!(short(seventh), "Am7");
    assert_eq!(s.chord_long(seventh, 0), "A minor seventh");
    assert_eq!(s.chord_long(on(2), 0), "C major");
    assert_eq!(s.chord_long(on(1), 0), "B diminished");
    let sus = Chord { sus: true, ..on(0) };
    assert_eq!(short(sus), "Asus");
    assert_eq!(s.chord_long(sus, 0), "A sus");
    let aug = Chord::on(0, Quality::Augmented);
    assert_eq!(short(aug), "Aaug");
    assert_eq!(s.chord_long(aug, 0), "A augmented");
    // A borrowed chord, and the key moved up a tone.
    let flat = Chord {
        alter: -1,
        ..Chord::on(1, Quality::Major)
    };
    assert_eq!(short(flat), "A#");
    assert_eq!(s.chord_name(on(0), 2), "Bm");
    // A scale with no plain third names the root alone.
    let mut slendro = Song::blank(0);
    slendro.scale.cents = vec![0, 240, 480, 720, 960];
    assert_eq!(slendro.chord_long(on(0), 0), "A");
    assert_eq!(
        [
            s.note_name(0, 0),
            s.note_name(-10, 149),
            s.note_name(0, -100)
        ],
        ["A", "C", "G#"]
    );
}

#[test]
fn the_song_knows_where_its_sections_start_and_how_long_a_round_is() {
    for seed in 0..60 {
        let s = any_song(seed);
        let bars: u64 = s.sections.iter().map(|x| u64::from(x.bars)).sum();
        assert_eq!(s.round_bars(), bars);
        let mut at = 0;
        for round in 0..3 {
            for (k, x) in s.sections.iter().enumerate() {
                assert_eq!(s.section_start(round, k), at, "seed {seed}");
                at += u64::from(x.bars) * u64::from(s.bar);
            }
        }
        // A round's seconds: its ticks at the tick rate.
        let secs = bars as f64 * f64::from(s.bar) / (f64::from(s.bpm) / 60.0 * f64::from(TICKS));
        assert!((f64::from(s.seconds()) - secs).abs() < 1e-3 * secs);
    }
    assert_eq!(Song::blank(0).tick_rate(), 192.0);
    assert_eq!(Song::blank(0).seconds(), 8.0);
}

#[test]
fn the_key_travels_as_the_song_says() {
    let mut s = Song::blank(11);
    assert!((0..50).all(|r| s.key(r) == 0), "home is home");
    s.travel = Travel::Keys {
        every: 2,
        keys: vec![0, 5, -3],
    };
    let keys: Vec<i32> = (0..8).map(|r| s.key(r)).collect();
    assert_eq!(keys, [0, 0, 5, 5, -3, -3, 0, 0]);
    // A wandering song starts at home, moves by one of its steps a round
    // (or goes home), never past a fourth below or a fifth above, and goes
    // the same way every time.
    let mut left_home = false;
    for seed in 0..30 {
        s.seed = seed;
        s.travel = Travel::Wander;
        assert_eq!(s.key(0), 0);
        for round in 0..40 {
            let (a, b) = (s.key(round), s.key(round + 1));
            assert!((-5..=7).contains(&b), "seed {seed} round {round}: key {b}");
            assert!(
                b == 0 || [2, 5, -2, 3, -5, 0].contains(&(b - a)),
                "{a} to {b}"
            );
            left_home |= b != 0;
        }
    }
    assert!(left_home);
}

#[test]
fn the_chord_loop_turns_on_the_songs_bars() {
    let mut s = Song::blank(0);
    let list: Vec<Chord> = (0..3).map(|d| Chord::on(d, Quality::Scale)).collect();
    s.chords.list = list.clone();
    s.chords.bars = 2;
    let roots: Vec<i8> = (0..8).map(|bar| s.chord(bar).root).collect();
    assert_eq!(roots, [0, 0, 1, 1, 2, 2, 0, 0]);
    // A part's note: its place in the loop, from the chord's root if it
    // follows the chords, octaves up by the scale's steps.
    let mut p = Part::new("p", crate::Instrument::Bass, crate::Manner::Bass);
    assert_eq!(s.degree(&p, &[0, 3, 5], 4, list[2]), 3);
    p.follows = true;
    p.octave = -1;
    assert_eq!(s.degree(&p, &[0, 3, 5], 5, list[2]), 5 + 2 - 7);
    assert_eq!(s.degree(&p, &[], 5, list[1]), 1 - 7);
}

#[test]
fn swing_moves_the_off_beat_and_keeps_the_beat() {
    let beat = f64::from(TICKS);
    for swing in [0.0f32, -1.0] {
        assert_eq!(swing_late(swing, 48.0), 0.0);
    }
    for k in 1..=10 {
        let swing = k as f32 / 10.0;
        // The beat stays; the off-beat eighth is late by that share of an eighth.
        assert!(swing_late(swing, 0.0).abs() < 1e-9);
        assert!(swing_late(swing, 5.0 * beat).abs() < 1e-9);
        assert!((swing_late(swing, 48.0) - f64::from(swing) * 48.0).abs() < 1e-6);
        assert!((swing_late(swing, -48.0) - f64::from(swing) * 48.0).abs() < 1e-6);
        // Notes stay in order and inside their beat.
        let mut last = -1.0;
        for t in 0..=96 {
            let late = swing_late(swing, f64::from(t));
            assert!(late >= -1e-9, "a note comes early");
            let now = f64::from(t) + late;
            assert!(now >= last && now <= beat + 1e-9, "swing {swing} tick {t}");
            last = now;
        }
    }
}

/// A small song that holds together and uses a little of everything.
fn sound() -> Song {
    let mut s = Song::blank(5);
    s.parts
        .push(Part::new("a", crate::Instrument::Bass, crate::Manner::Bass));
    s.parts.push(Part::new(
        "b",
        crate::Instrument::Kit,
        crate::Manner::Groove,
    ));
    s.phrases = vec![
        ways(vec![
            line(vec![tone(48, 0), rest(48)]),
            line(vec![tone(96, 2)]),
        ]),
        chain(&[Link::to(0), Link::to(0)]),
        phrase(Body::Chords(vec![Change {
            chord: Chord::on(3, Quality::Scale),
            len: 0,
        }])),
        phrase(Body::Layers(vec![Layer {
            link: Link::to(0),
            fit: crate::Fit::Longest,
        }])),
    ];
    s.sections[0].cells = vec![Cell::to(1), Cell::to(3)];
    s.sections[0].chords = Some(Link::to(2));
    s.parts[0].licks = Some(0);
    s
}

fn line_of(s: &mut Song) -> &mut Line {
    s.phrases[0].ways[0].line_mut().unwrap()
}

fn links_of(s: &mut Song) -> &mut Vec<Link> {
    match &mut s.phrases[1].ways[0].body {
        Body::Chain(links) => links,
        _ => panic!("phrase 1 is a chain"),
    }
}

/// A line that lasts `ticks` a step for `steps` steps.
fn long(steps: usize, ticks: u16) -> Line {
    line(vec![strike(ticks, 0); steps])
}

/// What is wrong with a song, and the change that makes it so.
type Break = (&'static str, fn(&mut Song));

#[test]
fn check_refuses_every_count_out_of_its_limits_and_every_missing_name() {
    assert_eq!(sound().check(), Ok(()));
    assert_eq!(Song::blank(0).check(), Ok(()));
    let breaks: &[Break] = &[
        ("too slow", |s| s.bpm = 19.0),
        ("no tempo", |s| s.bpm = f32::NAN),
        ("an accelerando past four times", |s| {
            s.tempo_arc = TempoArc::Accel { to: 5.0, bars: 4 }
        }),
        ("an accelerando over no bars", |s| {
            s.tempo_arc = TempoArc::Accel { to: 2.0, bars: 0 }
        }),
        ("a breath too deep", |s| {
            s.tempo_arc = TempoArc::Breath {
                depth: 0.6,
                bars: 4,
            }
        }),
        ("a breath of no number", |s| {
            s.tempo_arc = TempoArc::Breath {
                depth: f32::NAN,
                bars: 4,
            }
        }),
        ("a key note too low", |s| s.home = 5),
        ("a key note too high", |s| s.home = 109),
        ("a scale of no steps", |s| s.scale.cents.clear()),
        ("a scale of 13 steps", |s| {
            s.scale.cents = (0..13).map(|k| k * 90).collect()
        }),
        ("a scale not from its key note", |s| s.scale.cents[0] = 10),
        ("a scale step an octave up", |s| s.scale.cents[6] = 1200),
        ("a room of no size", |s| s.bus.room.size = f32::INFINITY),
        ("a room of no decay", |s| s.bus.room.decay = f32::NAN),
        ("a room of no tone", |s| s.bus.room.tone = f32::NAN),
        ("no predelay", |s| s.bus.room.predelay = f32::NAN),
        ("no gain", |s| s.bus.gain = f32::NAN),
        ("a room too loud", |s| s.bus.room.wet = 1.5),
        ("drive under nothing", |s| s.bus.drive = -0.1),
        ("too heavy", |s| s.bus.heavy = 3.0),
        ("heavy of no number", |s| s.bus.heavy = f32::NAN),
        ("too much tape", |s| s.bus.tape = 2.0),
        ("a bar of no length", |s| s.bar = 0),
        ("a cadence of no bars", |s| s.cadence.bars = 0),
        ("chords of no bars", |s| s.chords.bars = 0),
        ("no chords", |s| s.chords.list.clear()),
        ("nine chords", |s| {
            s.chords.list = vec![Chord::on(0, Quality::Major); 9]
        }),
        ("thirteen parts", |s| {
            for _ in 0..11 {
                s.parts
                    .push(Part::new("x", crate::Instrument::Kit, crate::Manner::Time));
                s.sections[0].cells.push(Cell::SILENT);
            }
        }),
        ("a room send over one", |s| s.parts[0].room = 2.0),
        ("an echo send under nothing", |s| s.parts[0].echo = -1.0),
        ("varies of no number", |s| s.parts[1].varies = f32::NAN),
        ("joins of no number", |s| s.parts[1].joins = f32::NAN),
        ("too much swing", |s| s.parts[0].swing = 2.0),
        ("a level of no number", |s| s.parts[0].level = f32::NAN),
        ("a pan of no number", |s| s.parts[0].pan = f32::INFINITY),
        ("a tuning of no number", |s| s.parts[0].tune = f32::NAN),
        ("a tie to nobody", |s| {
            s.parts[0].tie = Some(Tie {
                part: 9,
                stroke: None,
            })
        }),
        ("a tie to itself", |s| {
            s.parts[0].tie = Some(Tie {
                part: 0,
                stroke: None,
            })
        }),
        ("a tie to a tied part", |s| {
            s.parts
                .push(Part::new("c", crate::Instrument::Kit, crate::Manner::Time));
            s.sections[0].cells.push(Cell::SILENT);
            s.parts[1].tie = Some(Tie {
                part: 0,
                stroke: None,
            });
            s.parts[2].tie = Some(Tie {
                part: 1,
                stroke: Some(1),
            });
        }),
        ("licks that are missing", |s| s.parts[0].licks = Some(99)),
        ("a phrase of no ways", |s| s.phrases[0].ways.clear()),
        ("a phrase of 129 ways", |s| {
            let way = s.phrases[0].ways[0].clone();
            s.phrases[0].ways = vec![way; 129];
        }),
        ("a phrase held for no rounds", |s| s.phrases[0].hold = 0),
        ("a walk of no leap", |s| {
            s.phrases[0].fresh = Some(Fresh {
                base: 0,
                writes: Writes::Walk {
                    stream: 0,
                    leap: 0,
                    span: 7,
                },
                stroke: None,
            })
        }),
        ("themes of no line", |s| {
            s.phrases[1].fresh = Some(Fresh {
                base: 0,
                writes: Writes::Arp { stream: 0 },
                stroke: None,
            })
        }),
        ("wear over one", |s| s.phrases[0].carry = Some(1.5)),
        ("wear of no number", |s| s.phrases[0].carry = Some(f32::NAN)),
        ("a cell that is missing", |s| {
            s.phrases[1].grow = Some(Grow { cell: 99, most: 3 })
        }),
        ("growth for one round", |s| {
            s.phrases[1].grow = Some(Grow { cell: 0, most: 1 })
        }),
        ("growth for 17 rounds", |s| {
            s.phrases[1].grow = Some(Grow { cell: 0, most: 17 })
        }),
        ("a way chosen four often", |s| {
            s.phrases[0].ways[1].often = 4
        }),
        ("a line of no steps", |s| line_of(s).steps.clear()),
        ("a line of 1025 steps", |s| *line_of(s) = long(1025, 1)),
        ("a rest of no length", |s| line_of(s).steps[1].len = 0),
        ("a last note of no length", |s| {
            *line_of(s) = line(vec![rest(24), strike(0, 0)])
        }),
        ("no note loop", |s| line_of(s).notes.clear()),
        ("a note loop of 33", |s| line_of(s).notes = vec![0; 33]),
        ("a line that does not turn", |s| {
            line_of(s).speed = Speed { num: 0, den: 1 }
        }),
        ("a line that turns in no time", |s| {
            line_of(s).speed = Speed { num: 1, den: 0 }
        }),
        ("an empty chain", |s| links_of(s).clear()),
        ("a chain of 33", |s| *links_of(s) = vec![Link::to(0); 33]),
        ("a link to a phrase that is missing", |s| {
            links_of(s)[0].phrase = 99
        }),
        ("a link played no times", |s| {
            links_of(s)[0].played.times = 0
        }),
        ("a link played 65 times", |s| {
            links_of(s)[0].played.times = 65
        }),
        ("a link stretched fourfold", |s| {
            links_of(s)[0].played.stretch = 4
        }),
        ("a link squeezed fourfold", |s| {
            links_of(s)[0].played.stretch = -4
        }),
        ("a link to a way that is missing", |s| {
            links_of(s)[1].pick = Pick::Fixed(2)
        }),
        ("no layers", |s| {
            s.phrases[3].ways[0].body = Body::Layers(Vec::new())
        }),
        ("a layer of a phrase that is missing", |s| {
            s.phrases[3].ways[0].body = Body::Layers(vec![Layer {
                link: Link::to(99),
                fit: crate::Fit::Once,
            }])
        }),
        ("an empty row of chords", |s| {
            s.phrases[2].ways[0].body = Body::Chords(Vec::new())
        }),
        ("a chord inverted past its seventh", |s| {
            s.phrases[2].ways[0].body = Body::Chords(vec![Change {
                chord: Chord {
                    inversion: 4,
                    ..Chord::on(0, Quality::Major)
                },
                len: 96,
            }])
        }),
        ("a phrase that names itself", |s| links_of(s)[0].phrase = 1),
        ("a phrase that names itself through its cell", |s| {
            s.phrases[0].grow = Some(Grow { cell: 1, most: 2 })
        }),
        ("a phrase longer than any song", |s| {
            *line_of(s) = long(1024, u16::MAX)
        }),
        ("a cell longer than any song", |s| {
            *line_of(s) = long(1000, 1000);
            s.sections[0].cells[0] = Cell::to(0);
            s.sections[0].cells[1] = Cell::to(0);
            s.sections[0].cells[0].plays.as_mut().unwrap().played.times = 64;
        }),
        ("no sections", |s| s.sections.clear()),
        ("25 sections", |s| {
            s.sections = vec![s.sections[0].clone(); 25]
        }),
        ("energy over one", |s| s.sections[0].energy = 2.0),
        ("a section of no bars", |s| s.sections[0].bars = 0),
        ("a section of 65 bars", |s| s.sections[0].bars = 65),
        ("a cell too few", |s| {
            s.sections[0].cells.pop();
        }),
        ("an ending that is missing", |s| {
            s.sections[0].cells[1].ends = Some(Link::to(99))
        }),
        ("a section's chords that are missing", |s| {
            s.sections[0].chords = Some(Link::to(99))
        }),
        ("keys for no rounds", |s| {
            s.travel = Travel::Keys {
                every: 0,
                keys: vec![0],
            }
        }),
        ("no keys", |s| {
            s.travel = Travel::Keys {
                every: 1,
                keys: Vec::new(),
            }
        }),
        ("13 keys", |s| {
            s.travel = Travel::Keys {
                every: 1,
                keys: vec![0; 13],
            }
        }),
        ("a key past an octave", |s| {
            s.travel = Travel::Keys {
                every: 1,
                keys: vec![13],
            }
        }),
    ];
    for (what, f) in breaks {
        let mut s = sound();
        f(&mut s);
        assert!(s.check().is_err(), "check takes {what}");
    }
}

#[test]
fn check_takes_what_a_song_may_hold() {
    // A struck step of no length sounds with the next; a phrase that writes
    // its own themes has a way for every number.
    let mut s = sound();
    *line_of(&mut s) = line(vec![strike(0, 1), strike(24, 0)]);
    s.phrases[0].fresh = Some(Fresh {
        base: 0,
        writes: Writes::Repeat {
            rep: 2,
            of: Box::new(Writes::Chug { stream: 0 }),
        },
        stroke: None,
    });
    links_of(&mut s)[0].pick = Pick::Fixed(200);
    assert_eq!(s.check(), Ok(()));
    // A phrase lying as deep as phrases may: one deeper is refused.
    let mut s = sound();
    s.phrases = vec![ways(vec![long(1, 24)])];
    s.sections[0].chords = None;
    s.parts[0].licks = None;
    for k in 0..MAX_DEPTH {
        s.phrases.push(chain(&[Link::to(k)]));
    }
    s.sections[0].cells = vec![Cell::to(MAX_DEPTH), Cell::SILENT];
    assert_eq!(s.check(), Ok(()));
    s.phrases.push(chain(&[Link::to(MAX_DEPTH)]));
    assert!(s.check().unwrap_err().contains("deep"));
    // A song's longest: 2^24 ticks as played, to the tick.
    let mut s = sound();
    *line_of(&mut s) = long(1024, 1 << 7);
    links_of(&mut s)[1].played.times = 63;
    links_of(&mut s)[0].played.times = 1;
    s.sections[0].cells[0].plays.as_mut().unwrap().played.times = 2;
    assert_eq!(s.check(), Ok(()));
    links_of(&mut s)[0].played.times = 2;
    assert!(s.check().unwrap_err().contains("lasts"));
}

#[test]
fn every_random_line_is_one_a_song_takes() {
    for seed in 0..200 {
        let mut s = sound();
        *line_of(&mut s) = any_line(&mut Rng::new(seed));
        assert_eq!(s.check(), Ok(()), "seed {seed}");
    }
}
