//! The weather band's own instruments, each played as its player plays it.

use super::{all_finite, frames, level, loudest, on_the_music_thread, pitch, rises};
use crate::storm::{
    Bass, BassKind, Guitar, Hit, Keys, Kit, LeadGuitar, Mono, Pad, PadKind, Poly, chord, pick,
};

/// The next `seconds` of a mono or stereo instrument, as (left, right).
fn run<T>(seconds: f32, mut next: impl FnMut() -> T) -> (Vec<f32>, Vec<f32>)
where
    T: Into<Sides>,
{
    let mut sides = (Vec::new(), Vec::new());
    for _ in 0..frames(seconds) {
        let Sides(l, r) = next().into();
        sides.0.push(l);
        sides.1.push(r);
    }
    all_finite(&sides.0, "the left side");
    all_finite(&sides.1, "the right side");
    sides
}

struct Sides(f32, f32);

impl From<f32> for Sides {
    fn from(y: f32) -> Sides {
        Sides(y, y)
    }
}

impl From<(f32, f32)> for Sides {
    fn from((l, r): (f32, f32)) -> Sides {
        Sides(l, r)
    }
}

const HITS: [Hit; 11] = [
    Hit::Kick,
    Hit::Snare,
    Hit::Ghost,
    Hit::Clap,
    Hit::Hat,
    Hit::OpenHat,
    Hit::Ride,
    Hit::Crash,
    Hit::China,
    Hit::Tom(120.0),
    Hit::Timpani(65.0),
];

#[test]
fn a_chord_and_a_picked_note_are_the_strings_their_docs_say() {
    // Root, fifth and octave; muted short, open long; harder is louder.
    let open = chord(40.0, true, false, 1.0, false);
    assert_eq!(
        open,
        [
            Some((40.0, 1.0, 3.5)),
            Some((47.0, 1.0, 3.5)),
            Some((52.0, 1.0, 3.5))
        ]
    );
    let muted = chord(40.0, false, true, 0.0, false);
    assert_eq!(
        muted,
        [Some((40.0, 0.5, 0.1)), None, Some((52.0, 0.5, 0.1))]
    );
    // A pinch squeals two octaves and a fifth above the root.
    assert_eq!(
        chord(40.0, false, false, 0.5, true)[2],
        Some((71.0, 0.75, 3.5))
    );
    // A picked note with its octave, and a fifth unless told its harmony.
    let strings = pick(50.0, 1.0, None);
    assert_eq!(strings.map(|s| s.0), [50.0, 57.0, 62.0]);
    assert_eq!(pick(50.0, 0.0, Some(53.0)).map(|s| s.0), [50.0, 53.0, 62.0]);
    assert!(
        strings
            .iter()
            .all(|s| (s.1 - 0.75).abs() < 1e-6 && s.2 == 0.5)
    );
}

#[test]
fn every_drum_of_the_kit_sounds_and_on_its_sample() {
    for tight in [false, true] {
        for hit in HITS {
            let mut kit = if tight { Kit::tight(3) } else { Kit::new(3) };
            let (before, _) = run(0.01, || kit.run());
            assert_eq!(loudest(&before), 0.0, "a kit sounds before it is hit");
            kit.hit(hit, 0.9, 0, 1.0);
            let (l, r) = run(0.1, || kit.run());
            let top = loudest(&l).max(loudest(&r));
            assert!(
                top > 0.005 && top < 2.0,
                "{hit:?} (tight {tight}) peaks at {top}"
            );
            // Waiting, it is silent until its sample.
            let mut late = if tight { Kit::tight(3) } else { Kit::new(3) };
            late.hit(hit, 0.9, 700, 1.0);
            let (l, _) = run(0.1, || late.run());
            let first = l.iter().position(|s| *s != 0.0);
            assert!(
                first.is_some_and(|at| (699..710).contains(&at)),
                "{hit:?} waiting 700 starts at {first:?}"
            );
        }
    }
    // The tight kit is another kit: its kick, snare and china are its own.
    for hit in [Hit::Kick, Hit::Snare, Hit::China] {
        let (mut plain, mut tight) = (Kit::new(3), Kit::tight(3));
        plain.hit(hit, 0.9, 0, 1.0);
        tight.hit(hit, 0.9, 0, 1.0);
        assert_ne!(
            run(0.4, || plain.run()),
            run(0.4, || tight.run()),
            "{hit:?}"
        );
    }
}

#[test]
fn the_kit_follows_how_hard_how_high_and_how_loud() {
    let play = |set: &dyn Fn(&mut Kit), hit: Hit, vel: f32, pitch: f32| {
        let mut kit = Kit::new(8);
        set(&mut kit);
        kit.hit(hit, vel, 0, pitch);
        let (l, r) = run(0.25, || kit.run());
        (l, r, kit.kick_env)
    };
    for hit in HITS {
        let (soft, ..) = play(&|_| {}, hit, 0.2, 1.0);
        let (hard, ..) = play(&|_| {}, hit, 1.0, 1.0);
        assert!(
            level(&hard) > 1.5 * level(&soft),
            "{hit:?}: {} soft, {} hard",
            level(&soft),
            level(&hard)
        );
        // The kit's level is its last gain.
        let (half, ..) = play(&|kit| kit.level = 0.4, hit, 1.0, 1.0);
        for (h, f) in half.iter().zip(&hard) {
            assert!((h - f * 0.5).abs() < 1e-6, "{hit:?}");
        }
    }
    // Drums with a pitch are tuned by it: an octave up is twice the waves.
    for hit in [Hit::Tom(100.0), Hit::Timpani(80.0)] {
        let (low, ..) = play(&|_| {}, hit, 1.0, 1.0);
        let (high, ..) = play(&|_| {}, hit, 1.0, 2.0);
        let (low, high) = (rises(&low[2400..]), rises(&high[2400..]));
        assert!(
            low > 10 && (high as f32 / low as f32 - 2.0).abs() < 0.3,
            "{hit:?}: {low} then {high}"
        );
    }
    // The kick's own tuning, and the meter a bass ducks under.
    let (plain, _, env) = play(&|_| {}, Hit::Kick, 1.0, 1.0);
    let (tuned, ..) = play(&|kit| kit.kick_pitch = 1.5, Hit::Kick, 1.0, 1.0);
    assert_ne!(plain, tuned);
    let (.., quiet) = play(&|_| {}, Hit::Snare, 1.0, 1.0);
    assert_eq!(quiet, 0.0, "a snare moves the kick's meter");
    assert!(env > 0.0 && env < 2.0);
    let mut kit = Kit::new(8);
    kit.hit(Hit::Kick, 1.0, 0, 1.0);
    drop(run(0.01, || kit.run()));
    let up = kit.kick_env;
    drop(run(1.0, || kit.run()));
    assert!(
        up > 0.1 && kit.kick_env < up,
        "the meter rises with the kick and falls after it"
    );
}

#[test]
fn the_kits_queue_is_bounded_and_a_closed_hat_chokes_the_open_one() {
    // More waiting hits than the queue holds: the first are kept and
    // played, the rest dropped, and nothing breaks.
    let mut kit = Kit::new(1);
    for k in 0..200u32 {
        kit.hit(HITS[k as usize % HITS.len()], 0.8, 100 + k, 1.0);
    }
    on_the_music_thread(|| {
        kit.hit(Hit::Clap, 0.8, 0, 1.0);
        kit.hit(Hit::Clap, 0.8, 5, 1.0);
        for _ in 0..50 {
            kit.run();
        }
    });
    let (l, _) = run(0.1, || kit.run());
    assert!(loudest(&l) > 0.01 && loudest(&l) < 16.0, "{}", loudest(&l));
    // Its places are free again.
    kit.hit(Hit::Kick, 1.0, 10, 1.0);
    let (l, _) = run(1.5, || kit.run());
    assert!(level(&l[..2400]) > 10.0 * level(&l[l.len() - 2400..]));

    let ring = |choke: bool| {
        let mut kit = Kit::new(1);
        kit.hit(Hit::OpenHat, 1.0, 0, 1.0);
        drop(run(0.03, || kit.run()));
        if choke {
            kit.hit(Hit::Hat, 0.05, 0, 1.0);
        }
        drop(run(0.08, || kit.run()));
        level(&run(0.1, || kit.run()).0)
    };
    assert!(
        ring(true) < 0.5 * ring(false),
        "{} choked, {} left open",
        ring(true),
        ring(false)
    );
}

#[test]
fn the_guitars_are_two_takes_and_the_lead_one_string() {
    let strum = |play: &dyn Fn(&mut Guitar)| {
        let mut guitar = Guitar::new(38.0, 6);
        assert_eq!(
            run(0.01, || guitar.run())
                .0
                .iter()
                .filter(|s| **s != 0.0)
                .count(),
            0
        );
        play(&mut guitar);
        on_the_music_thread(|| {
            for _ in 0..500 {
                guitar.run();
            }
        });
        run(0.3, || guitar.run())
    };
    type Way<'a> = (&'a str, &'a dyn Fn(&mut Guitar));
    let ways: [Way; 5] = [
        ("a string", &|g| g.string(45.0, 0.9, 1.0)),
        ("a chord", &|g| g.chord(40.0, true, false, 0.9, false)),
        ("a muted chord", &|g| g.chord(40.0, false, true, 0.9, false)),
        ("a pinch", &|g| g.chord(40.0, true, false, 0.9, true)),
        ("a picked note", &|g| g.pick(52.0, 0.9, Some(55.0))),
    ];
    for (what, play) in ways {
        let (l, r) = strum(play);
        assert!(
            loudest(&l) > 0.01 && loudest(&l) < 2.0,
            "{what}: {}",
            loudest(&l)
        );
        assert!(
            loudest(&r) > 0.01 && l != r,
            "{what}: the two takes are one"
        );
    }
    // A muted chord is over when an open one still rings.
    let (open, _) = strum(&|g| g.chord(40.0, true, false, 0.9, false));
    let (muted, _) = strum(&|g| g.chord(40.0, true, true, 0.9, false));
    assert!(level(&muted[9600..]) < 0.5 * level(&open[9600..]));
    // Its level is its last gain.
    let mut quiet = Guitar::new(38.0, 6);
    quiet.level = 0.0;
    quiet.string(45.0, 0.9, 1.0);
    assert_eq!(loudest(&run(0.1, || quiet.run()).0), 0.0);

    for vel in [0.3, 0.6, 0.9] {
        let mut lead = LeadGuitar::new(50.0, 6);
        lead.note(64.0, vel);
        on_the_music_thread(|| {
            for _ in 0..500 {
                lead.run();
            }
        });
        let (out, _) = run(0.5, || lead.run());
        assert!(
            loudest(&out) > 0.01 && loudest(&out) < 2.0,
            "a lead note at {vel}: {}",
            loudest(&out)
        );
        // It sustains: still there half a second on.
        assert!(level(&out[out.len() - 4800..]) > 0.05 * level(&out[..4800]));
    }
}

#[test]
fn a_bass_sounds_its_note_and_lets_go() {
    for kind in [
        BassKind::Picked,
        BassKind::Sub,
        BassKind::Reese,
        BassKind::Pedal,
    ] {
        let mut bass = Bass::new(kind, 4);
        assert!(
            loudest(&run(0.01, || bass.run()).0) < 1e-6,
            "{kind:?} sounds before its note"
        );
        bass.note(33.0, 0.9, false);
        let (held, _) = run(0.3, || bass.run());
        let on = level(&held[4800..]);
        assert!(on > 0.01 && loudest(&held) < 2.0, "{kind:?}: {on}");
        on_the_music_thread(|| {
            bass.release();
            bass.run();
            bass.note(40.0, 0.5, true);
            bass.run();
            bass.release();
        });
        let (tail, _) = run(0.6, || bass.run());
        let off = level(&tail[tail.len() - 4800..]);
        assert!(
            off < 0.1 * on,
            "{kind:?} let go still sounds: {off} of {on}"
        );
        // The level is its last gain.
        bass.level = 0.0;
        bass.note(33.0, 0.9, false);
        assert_eq!(loudest(&run(0.05, || bass.run()).0), 0.0);
    }
    // A held bass sounds the pitch it is given (an octave up, twice the waves).
    for kind in [BassKind::Reese, BassKind::Pedal] {
        let waves = |midi: f32| {
            let mut bass = Bass::new(kind, 4);
            bass.note(midi, 0.9, false);
            rises(&run(0.5, || bass.run()).0[9600..]) as f32
        };
        let (low, high) = (waves(45.0), waves(57.0));
        assert!(
            (high / low - 2.0).abs() < 0.25,
            "{kind:?}: {low} then {high}"
        );
    }
    // A picked bass muted is short.
    let ring = |mute: bool| {
        let mut bass = Bass::new(BassKind::Picked, 4);
        bass.note(33.0, 0.9, mute);
        level(&run(0.5, || bass.run()).0[frames(0.4)..])
    };
    assert!(ring(true) < 0.2 * ring(false));
}

#[test]
fn the_keys_play_many_notes_each_to_its_end() {
    let kinds = [
        Keys::Harpsichord,
        Keys::MusicBox,
        Keys::Pluck,
        Keys::Clean,
        Keys::Saw,
        Keys::Square,
        Keys::Guitar,
        Keys::Flute,
    ];
    for kind in kinds {
        let mut keys = Poly::new(kind, 2);
        assert_eq!(loudest(&run(0.01, || keys.run()).0), 0.0);
        // Hard left, after a wait.
        keys.note(60.0, 0.9, -1.0, 500);
        on_the_music_thread(|| {
            for _ in 0..3 {
                keys.run();
            }
        });
        let (l, r) = run(0.3, || keys.run());
        assert_eq!(loudest(&l[..490]), 0.0, "{kind:?} sounds before its sample");
        assert!(
            loudest(&l) > 0.005 && loudest(&l) < 2.0,
            "{kind:?}: {}",
            loudest(&l)
        );
        assert!(loudest(&r) < 1e-6, "{kind:?} hard left is on the right");
        // More notes than it has voices: the oldest are taken.
        for k in 0..30 {
            keys.note(
                40.0 + f32::from(k as u8),
                0.7,
                f32::from(k as u8) / 15.0 - 1.0,
                k * 10,
            );
            keys.run();
        }
        let (l, r) = run(0.2, || keys.run());
        assert!(loudest(&l) > 0.01 && loudest(&r) > 0.01);
        assert!(
            loudest(&l) < 4.0 && loudest(&r) < 4.0,
            "{kind:?}: {}",
            loudest(&l)
        );
        // Every note ends by itself, and the keys are silent again.
        let (l, _) = run(5.5, || keys.run());
        assert!(loudest(&l[l.len() - 4800..]) < 1e-4, "{kind:?} never ends");
        // The level is its last gain.
        keys.level = 0.0;
        keys.note(60.0, 0.9, 0.0, 0);
        assert_eq!(loudest(&run(0.05, || keys.run()).0), 0.0);
    }
}

#[test]
fn a_mono_lead_holds_its_note_and_glides_to_the_next() {
    for kind in [Keys::Saw, Keys::Square, Keys::Flute] {
        let mut lead = Mono::new(kind);
        assert_eq!(loudest(&run(0.01, || lead.run()).0), 0.0);
        lead.note(57.0, 0.8, 0.4);
        on_the_music_thread(|| {
            lead.run();
        });
        let (held, _) = run(0.4, || lead.run());
        let on = level(&held[held.len() - 4800..]);
        assert!(on > 0.005 && loudest(&held) < 1.0, "{kind:?}: {on}");
        // Past its seconds it falls silent.
        let (tail, _) = run(0.8, || lead.run());
        assert!(
            level(&tail[tail.len() - 4800..]) < 0.02 * on,
            "{kind:?} sounds past its note"
        );
    }
    // The flute is nearly a sine: its waves are its pitch. A note while
    // another sounds is reached by a glide, not a jump.
    let mut flute = Mono::new(Keys::Flute);
    flute.note(57.0, 0.8, 5.0);
    let (first, _) = run(0.4, || flute.run());
    let heard = pitch(&first[frames(0.2)..]);
    assert!((heard - 220.0).abs() < 8.0, "220 Hz sounds {heard}");
    flute.note(69.0, 0.8, 5.0);
    let (glide, _) = run(0.01, || flute.run());
    let (then, _) = run(0.4, || flute.run());
    let heard = pitch(&then[frames(0.2)..]);
    assert!((heard - 440.0).abs() < 12.0, "440 Hz sounds {heard}");
    assert!(
        pitch(&glide) < 360.0,
        "the second note jumps: {} Hz at once",
        pitch(&glide)
    );
    // The level is its last gain.
    flute.level = 0.0;
    assert_eq!(loudest(&run(0.05, || flute.run()).0), 0.0);
}

#[test]
fn a_pad_swells_with_its_level_and_rests_at_none() {
    for kind in [PadKind::Organ, PadKind::Choir, PadKind::Dark, PadKind::Air] {
        for seed in [0, 3] {
            let mut pad = Pad::new(kind, seed);
            assert_eq!(loudest(&run(0.05, || pad.run()).0), 0.0, "{kind:?} at rest");
            pad.level = 0.8;
            pad.note = 52.0;
            pad.pan = -1.0;
            on_the_music_thread(|| {
                for _ in 0..200 {
                    pad.run();
                }
            });
            let (l, r) = run(0.6, || pad.run());
            let (early, late) = (level(&l[..4800]), level(&l[l.len() - 4800..]));
            assert!(
                late > 1e-3 && late > early,
                "{kind:?} swells from {early} to {late}"
            );
            assert!(loudest(&l) < 2.0, "{kind:?}: {}", loudest(&l));
            assert!(loudest(&r) < 1e-6, "{kind:?} hard left is on the right");
            // Another chord tone is sounded without a rest.
            pad.note = 59.0;
            pad.pan = 1.0;
            let (l, r) = run(0.3, || pad.run());
            assert!(
                level(&r[9600..]) > 0.3 * late && loudest(&l) < 1e-4,
                "{kind:?} on its new note"
            );
            // Turned down it fades, and then costs and sounds nothing.
            pad.level = 0.0;
            let (_, r) = run(5.5, || pad.run());
            assert_eq!(loudest(&r[r.len() - 2400..]), 0.0, "{kind:?} never rests");
            assert!(
                level(&r[..4800]) > level(&r[48_000..52_800]),
                "{kind:?} does not fade"
            );
        }
    }
}
