//! The song's text: it reads back exactly, says what its docs say, and
//! refuses anything that is not a whole, sound song.

use super::any_song;
use crate::{
    Body, Cell, Chord, End, Fit, Fresh, Grow, Hit, Instrument, Kind, Link, Loud, Manner, Pick,
    Played, Quality, Seventh, Song, Speed, TempoArc, Tie, Tone, Travel, Turn, Writes, read, text,
};
use seed::Rng;

#[test]
fn a_song_reads_back_from_its_text_exactly() {
    for seed in 0..300 {
        let song = any_song(seed);
        let t = text(&song);
        assert_eq!(read(&t).as_ref(), Ok(&song), "seed {seed}:\n{t}");
    }
    let blank = Song::blank(u64::MAX);
    assert_eq!(read(&text(&blank)), Ok(blank));
}

/// A song written by hand, in every word the format's docs name.
const WRITTEN: &str = "song 1
genre Thall of the north
writer rules
seed 42
bpm 80.5
tempo accel 1.5 16
key 40
scale 0 200 300 500 700 800 1000 | natural minor
travel keys 2 | 0 5 -2
room 1 1.5 6000 0.02 0.2
mix 72 0.5 0.25 1
heavy 2
bar 384
cadence 4 tihai

chords 2 0s 3^-1M7i2u 4mj 6d 2a
part Kit Groove 0.9 0 0.2 0 0 1 0 0.35 0.3 0 0 0 0 - - | snare
part Thall Bass 1 -0.5 0.1 0.2 -1 1 0.1 0.5 0 1 1 0 1 0:3 0 mono satb | Low end
phrase 1 | Chugs
way free 1/1 | 24 24:1:a 24:0:g:d5^-1 24:2:s:c3 24:0:p:f0 24:0:p:p1 24:0:p:t5 | 0 2 -1
way 2 section 3/2 | 96:0:p | 0
phrase 2 fresh 3000 - walk 1004 2 7 carry 0.5 | Walks
way free 1/1 | 24:0:p 24 | 0 1
phrase 1 | Row
way chords | 96:0s 0:4M7
phrase 3 grow 0 4 | Mix
way 2 chain | 0 1,f 1,f,c 0,*2 0,w1,s-2,u,b,x1,t
way 0 layers | 0 1~
section Verse 8 0.5 chords 2,f | 0 3>0
section Peak 2 1 | - ->1
";

#[test]
fn the_text_says_what_its_docs_say() {
    let s = read(WRITTEN).unwrap();
    assert_eq!(
        (s.genre.as_str(), s.writer.as_str(), s.seed),
        ("Thall of the north", "rules", 42)
    );
    assert_eq!((s.bpm, s.home, s.bar), (80.5, 40, 384));
    assert_eq!(s.tempo_arc, TempoArc::Accel { to: 1.5, bars: 16 });
    assert_eq!(
        (s.scale.name.as_str(), s.scale.cents.len()),
        ("natural minor", 7)
    );
    assert_eq!(
        s.travel,
        Travel::Keys {
            every: 2,
            keys: vec![0, 5, -2]
        }
    );
    let b = s.bus;
    assert_eq!(
        (
            b.room.size,
            b.room.decay,
            b.room.tone,
            b.room.predelay,
            b.room.wet
        ),
        (1.0, 1.5, 6000.0, 0.02, 0.2)
    );
    assert_eq!(
        (b.echo, b.drive, b.tape, b.gain, b.heavy),
        (72, 0.5, 0.25, 1.0, 2.0)
    );
    assert_eq!((s.cadence.bars, s.cadence.end), (4, End::Tihai));
    // Chords: root, semitones off it, quality, seventh, inversion, fourth.
    assert_eq!(s.chords.bars, 2);
    assert_eq!(
        s.chords.list,
        [
            Chord::on(0, Quality::Scale),
            Chord {
                root: 3,
                alter: -1,
                quality: Quality::Major,
                seventh: Seventh::Natural,
                inversion: 2,
                sus: true,
            },
            Chord {
                seventh: Seventh::Major,
                ..Chord::on(4, Quality::Minor)
            },
            Chord::on(6, Quality::Diminished),
            Chord::on(2, Quality::Augmented),
        ]
    );
    // Parts: the numbers in their order, then the flags, the tie and the licks.
    let kit = &s.parts[0];
    assert_eq!(
        (kit.name.as_str(), kit.instrument, kit.manner),
        ("snare", Instrument::Kit, Manner::Groove)
    );
    assert_eq!(
        (kit.level, kit.room, kit.varies, kit.joins),
        (0.9, 0.2, 0.35, 0.3)
    );
    assert_eq!(
        (kit.tie, kit.licks, kit.mono, kit.satb),
        (None, None, false, false)
    );
    let low = &s.parts[1];
    assert_eq!(low.name, "Low end");
    assert_eq!(
        (low.pan, low.echo, low.octave, low.swing),
        (-0.5, 0.2, -1, 0.1)
    );
    assert_eq!(
        (low.follows, low.mute, low.alone, low.steady),
        (true, true, false, true)
    );
    assert_eq!(
        low.tie,
        Some(Tie {
            part: 0,
            stroke: Some(3)
        })
    );
    assert_eq!((low.licks, low.mono, low.satb), (Some(0), true, true));
    // A line: its turn, its speed, its steps and its note loop. A way with
    // no number is chosen once.
    let chugs = &s.phrases[0];
    assert_eq!(
        (chugs.name.as_str(), chugs.hold, chugs.ways.len()),
        ("Chugs", 1, 2)
    );
    assert_eq!((chugs.ways[0].often, chugs.ways[1].often), (1, 2));
    let l = chugs.ways[0].line().unwrap();
    assert_eq!(
        (l.turn, l.speed, l.notes.as_slice()),
        (Turn::Free, Speed::SAME, &[0i8, 2, -1][..])
    );
    let hits: Vec<Option<Hit>> = l.steps.iter().map(|s| s.hit).collect();
    let hit = |stroke, loud, tone| Some(Hit { stroke, loud, tone });
    assert_eq!(
        hits,
        [
            None,
            hit(1, Loud::Accent, Tone::Loop),
            hit(0, Loud::Ghost, Tone::Step { step: 5, alter: -1 }),
            hit(2, Loud::Soft, Tone::Chord { n: 3, alter: 0 }),
            hit(
                0,
                Loud::Plain,
                Tone::Full {
                    octave: 0,
                    power: false
                }
            ),
            hit(
                0,
                Loud::Plain,
                Tone::Full {
                    octave: 1,
                    power: true
                }
            ),
            hit(0, Loud::Plain, Tone::Shift(5)),
        ]
    );
    let l = chugs.ways[1].line().unwrap();
    assert_eq!(
        (l.turn, l.speed),
        (Turn::WithSection, Speed { num: 3, den: 2 })
    );
    // What a phrase says of itself after its hold.
    let walks = &s.phrases[1];
    let fresh = Fresh {
        base: 3000,
        writes: Writes::Walk {
            stream: 1004,
            leap: 2,
            span: 7,
        },
        stroke: None,
    };
    assert_eq!(
        (walks.hold, walks.fresh.as_ref(), walks.carry),
        (2, Some(&fresh), Some(0.5))
    );
    assert_eq!(s.phrases[3].grow, Some(Grow { cell: 0, most: 4 }));
    // A row of chords; a chain's links and what follows their commas;
    // layers, one lasting as long as the longest.
    let Body::Chords(row) = &s.phrases[2].ways[0].body else {
        panic!("not a row of chords")
    };
    assert_eq!((row[0].len, row[1].len, row[1].chord.root), (96, 0, 4));
    let Body::Chain(links) = &s.phrases[3].ways[0].body else {
        panic!("not a chain")
    };
    let fresh = Link {
        pick: Pick::Fresh,
        ..Link::to(1)
    };
    let twice = Played {
        times: 2,
        ..Played::AS_WRITTEN
    };
    let all = Played {
        stretch: 1,
        shift: -2,
        upside: true,
        backwards: true,
        tremolo: true,
        times: 1,
    };
    assert_eq!(
        links.as_slice(),
        [
            Link::to(0),
            fresh,
            Link {
                changed: true,
                ..fresh
            },
            Link {
                played: twice,
                ..Link::to(0)
            },
            Link {
                pick: Pick::Fixed(1),
                played: all,
                ..Link::to(0)
            },
        ]
    );
    let Body::Layers(layers) = &s.phrases[3].ways[1].body else {
        panic!("not layers")
    };
    assert_eq!(
        (layers[0].fit, layers[1].fit, s.phrases[3].ways[1].often),
        (Fit::Once, Fit::Longest, 0)
    );
    // Sections: their own chords, a cell, an ending after `>`, silence.
    let verse = &s.sections[0];
    assert_eq!(
        (verse.kind, verse.bars, verse.energy),
        (Kind::Verse, 8, 0.5)
    );
    assert_eq!(
        verse.chords,
        Some(Link {
            pick: Pick::Fresh,
            ..Link::to(2)
        })
    );
    assert_eq!(
        verse.cells,
        [
            Cell::to(0),
            Cell {
                plays: Some(Link::to(3)),
                ends: Some(Link::to(0))
            }
        ]
    );
    let peak = &s.sections[1];
    assert_eq!((peak.kind, peak.chords), (Kind::Peak, None));
    assert_eq!(
        peak.cells,
        [
            Cell::SILENT,
            Cell {
                plays: None,
                ends: Some(Link::to(1))
            }
        ]
    );
    // And the song's own text of it reads back the same.
    assert_eq!(read(&text(&s)), Ok(s));
}

/// The text of a blank song with `line` in place of the line that starts
/// with its first word (or at the end, if none does).
fn with(line: &str) -> String {
    let word = line.split_whitespace().next().unwrap_or("");
    let blank = text(&Song::blank(1));
    let mut found = false;
    let mut out: Vec<&str> = blank
        .lines()
        .map(|l| {
            if l.split_whitespace().next() == Some(word) {
                found = true;
                line
            } else {
                l
            }
        })
        .collect();
    if !found {
        out.push(line);
    }
    out.join("\n")
}

#[test]
fn a_text_that_is_not_a_whole_sound_song_is_refused() {
    assert_eq!(read(&with("bpm 90")).map(|s| s.bpm), Ok(90.0));
    for start in ["", "song 2\nbpm 90", "bpm 90\nsong 1", " song 1"] {
        assert_eq!(read(start), Err("not a song".into()));
    }
    let phrase = |way: &str| with(&format!("phrase 1 | x\nway {way}"));
    // A part needs a cell in the one section.
    let part = |words: &str| with(&format!("part {words} | x")).replace("0.5 |", "0.5 | -");
    let good = "Kit Groove 1 0 0.2 0 0 1 0 0.3 0 0 0 0 0";
    let full = format!("{good} - -");
    assert!(read(&part(&full)).is_ok());
    assert!(read(&phrase("free 1/1 | 24:0:p | 0")).is_ok());
    let bad = [
        with("banana 3"),
        with("bpm"),
        with("bpm fast"),
        with("bpm 120 130"),
        with("bpm 5"),
        with("seed -1"),
        with("key 300"),
        with("tempo rubato"),
        with("tempo accel 2"),
        with("scale 0 two | x"),
        with("travel far"),
        with("travel keys 1 | home"),
        with("room 1 1.5 6000 0.02"),
        with("mix 72 0 0"),
        with("bar 0"),
        with("cadence 4 stop"),
        with("chords 1 0x"),
        with("chords 1 0s9"),
        with("chords 1 300s"),
        with("chords 1 0s^"),
        with("chords 1 0si999"),
        with("chords 1 s"),
        with("way free 1/1 | 24 | 0"),
        phrase("free 1:1 | 24 | 0"),
        phrase("free 1/1 | 24:0 | 0"),
        phrase("free 1/1 | 24:0:z | 0"),
        phrase("free 1/1 | 24:0:p:q1 | 0"),
        phrase("free 1/1 | 24:0:p:f0^1 | 0"),
        phrase("free 1/1 | 24:0:p:d | 0"),
        phrase("free 1/1 | 24:0:p:d1:9 | 0"),
        phrase("free 1/1 | 24:0:p: | 0"),
        phrase("free 1/1 | long | 0"),
        phrase("free 1/1 | 24 | high"),
        phrase("free 1/1 | 24 |"),
        phrase("free 1/1 extra | 24 | 0"),
        phrase("spiral | 0"),
        phrase("chain | 0,q"),
        phrase("chain | 0,f2"),
        phrase("chain | 0,"),
        phrase("chain | 0,é"),
        phrase("chain | zero"),
        phrase("chain | 0,*many"),
        phrase("chain | 7"),
        phrase("layers | 0,w~"),
        phrase("chords | 96"),
        phrase("chords | x:0s"),
        with("phrase 1 fresh 1 - hum 3 | x\nway free 1/1 | 24 | 0"),
        with("phrase 1 fresh 1 x arp 3 | x\nway free 1/1 | 24 | 0"),
        with("phrase 1 fresh 1 - walk 3 0 7 | x\nway free 1/1 | 24 | 0"),
        with(
            "phrase 1 fresh 1 - repeat 2 repeat 2 repeat 2 repeat 2 repeat 2 arp 1 | x\nway free 1/1 | 24 | 0",
        ),
        with("phrase 1 | x"),
        part(&full.replace("Kit", "Banjo")),
        part(&full.replace("Groove", "Loudly")),
        part(&full.replace("0 0 0 0 - -", "0 2 0 0 - -")),
        part(&format!("{good} a:b -")),
        part(&format!("{good} 0:b -")),
        part(&format!("{good} 5 -")),
        part(&format!("{good} - x")),
        part(&format!("{good} - 0")),
        part(&format!("{good} - - satb mono")),
        part(good),
        with("chords 1 é"),
        with("chords 1 0é"),
        with("chords 1 ée"),
        with("phrase 1 fresh 1 - walk 3 2 -1 | x\nway free 1/1 | 24 | 0"),
        with("phrase 1 fresh 1 - walk 3 2 7 9 | x\nway free 1/1 | 24 | 0"),
        with("phrase 1 fresh 1 - repeat 0 arp 3 | x\nway free 1/1 | 24 | 0"),
        with("section Verse 0 0.5 |"),
        with("section Verse 65 0.5 |"),
        with("section Verse 4 1.5 |"),
        with("section Verse 4 0.5 9 |"),
        with("section Chorale 4 0.5 |"),
        with("section Verse 4 0.5 | 0"),
        with("section Verse 4 0.5 chords | "),
        with("section Verse 4 0.5 chords 0,q |"),
    ];
    for t in &bad {
        assert!(read(t).is_err(), "read takes:\n{t}");
    }
    // The error names the line and what is wrong in it.
    let names = [
        ("bpm fast", "\"fast\" in \"bpm fast\""),
        ("bpm 120 130", "\"130\" left over"),
        ("banana 3", "\"banana\": not part of a song"),
        ("bpm", "\"bpm\" is too short"),
        ("chords 1 0x", "chord \"0x\""),
        ("bpm 5", "5 bpm"),
    ];
    for (line, says) in names {
        let e = read(&with(line)).unwrap_err();
        assert!(e.contains(says), "{line:?} gave {e:?}");
    }
    // A chord in another alphabet is refused by name, not a panic.
    for chord in ["é", "0é", "ée"] {
        let e = read(&with(&format!("chords 1 {chord}"))).unwrap_err();
        assert!(e.contains("chord") && e.contains(chord), "{e}");
    }
    // A written riff longer than a wheel is a song, up to the most steps a line has.
    let steps = |n: usize| {
        let sixes = " 6".repeat(n);
        with(&format!("phrase 1 | x\nway free 1/1 |{sixes} | 0"))
    };
    for n in [crate::WHEEL_STEPS * 2, crate::MAX_STEPS] {
        let song = read(&steps(n)).unwrap();
        assert_eq!(song.phrases[0].ways[0].line().unwrap().steps.len(), n);
        assert_eq!(read(&text(&song)), Ok(song));
    }
    assert!(read(&steps(crate::MAX_STEPS + 1)).is_err());
    // A theme writer as deep as writers may nest is read.
    let deep =
        "phrase 1 fresh 1 7 repeat 2 repeat 2 repeat 2 repeat 2 chug 1 | x\nway free 1/1 | 24 | 0";
    let s = read(&with(deep)).unwrap();
    assert_eq!(s.phrases[0].fresh.as_ref().unwrap().stroke, Some(7));
}

#[test]
fn a_mangled_text_is_refused_or_read_as_a_sound_song() {
    let letters: Vec<char> = " \n|0123456789-:,^/.~>*abcdfgjkmpstuwxé".chars().collect();
    let mut read_some = 0;
    for seed in 0..500u64 {
        let r = &mut Rng::new(seed);
        let mut t: Vec<char> = text(&any_song(seed % 40)).chars().collect();
        for _ in 0..1 + r.below(3) {
            let at = r.below(t.len());
            let c = letters[r.below(letters.len())];
            match r.below(3) {
                0 => t[at] = c,
                1 => t.insert(at, c),
                _ => {
                    t.remove(at);
                }
            }
        }
        let t: String = t.into_iter().collect();
        if let Ok(song) = read(&t) {
            assert_eq!(song.check(), Ok(()), "seed {seed}");
            assert_eq!(read(&text(&song)), Ok(song), "seed {seed}");
            read_some += 1;
        }
    }
    // Some changes are a number or a name changed: still a song.
    assert!(read_some > 0);
}
