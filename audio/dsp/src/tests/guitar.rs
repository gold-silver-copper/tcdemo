//! The guitar chain: oversampling, the amp, the cab, a rig of both, and
//! the guitar that plays through them.

use super::*;
use crate::*;

/// A guitar with no amp and one take: the strings themselves.
const CLEAN: GuitarPatch = GuitarPatch {
    voicing: None,
    double: 0.0,
    ..GuitarPatch::RHYTHM
};

fn play(guitar: &mut Guitar, n: usize) -> (Vec<f32>, Vec<f32>) {
    take2(n, || guitar.run())
}

#[test]
fn oversampling_keeps_the_sound_and_drops_what_would_fold_back() {
    // With nothing done at the high rate, what goes in comes out.
    let mut over = Oversampler::default();
    let steady = take(500, || over.run(0.5, |v| v));
    assert_near(steady[499], 0.5, 1.01);
    for (freq, least) in [(100.0, 0.98), (1000.0, 0.98), (4000.0, 0.95), (8000.0, 0.7)] {
        let mut over = Oversampler::default();
        let y: Vec<f32> = sine(RATE, freq, 9600)
            .iter()
            .map(|v| over.run(*v, |v| v))
            .collect();
        let passed = tone(&y[4800..], RATE, freq);
        assert!(
            passed > least && passed < 1.02,
            "{freq} Hz passed at {passed}"
        );
    }
    // The shaper is asked four times a sample.
    let mut calls = 0;
    over.run(0.0, |v| {
        calls += 1;
        v
    });
    assert_eq!(calls, OVERSAMPLE);
    // A 5 kHz sine clipped hard: its 9th harmonic (45 kHz) folds to 3 kHz
    // at 48 kHz. Clipped at four times the rate, it is filtered out.
    let clip = |v: f32| (10.0 * v).clamp(-1.0, 1.0);
    let x = sine(RATE, 5000.0, 9600);
    let naive: Vec<f32> = x.iter().map(|v| clip(*v)).collect();
    let mut over = Oversampler::default();
    let clean: Vec<f32> = x.iter().map(|v| over.run(*v, clip)).collect();
    assert!(tone(&naive, RATE, 3000.0) > 0.05);
    assert!(tone(&clean[4800..], RATE, 3000.0) < 0.1 * tone(&naive, RATE, 3000.0));
    // The note itself is still there.
    assert_near(
        tone(&clean[4800..], RATE, 5000.0),
        tone(&naive, RATE, 5000.0),
        1.1,
    );
}

#[test]
fn an_amp_distorts_within_its_level_whatever_its_knobs() {
    let mut rand = Rand::new(20);
    for rate in RATES {
        let mut amp = Amp::new(rate);
        // Nothing in, nothing out: no hum, no offset.
        assert!(take(1000, || amp.run(0.0)).iter().all(|v| *v == 0.0));
        let mut noise = White::new(4);
        for i in 0..40_000 {
            if i % 2000 == 0 {
                (amp.gain, amp.tight, amp.level) =
                    (rand.in_(-1.0, 2.0), rand.in_(-1.0, 2.0), rand.in_(0.0, 2.0));
                (amp.bass, amp.mid, amp.treble, amp.presence) = (
                    rand.in_(-40.0, 40.0),
                    rand.in_(-40.0, 40.0),
                    rand.in_(-40.0, 40.0),
                    rand.in_(-40.0, 40.0),
                );
                amp.set();
            }
            let size = if i % 4000 < 2000 { 1.0 } else { 100.0 };
            let y = amp.run(size * noise.sample());
            assert!(
                y.abs() <= amp.level * 1.000_001,
                "sample {i}: {y} over level {}",
                amp.level
            );
        }
    }
    // Knobs past their range are the nearest in range.
    let (mut a, mut b) = (Amp::new(RATE), Amp::new(RATE));
    (a.gain, a.tight, a.bass, a.mid, a.treble, a.presence) = (5.0, 5.0, 40.0, -40.0, 40.0, -40.0);
    (b.gain, b.tight, b.bass, b.mid, b.treble, b.presence) = (1.0, 1.0, 12.0, -12.0, 12.0, -12.0);
    a.set();
    b.set();
    let x = sine(RATE, 196.0, 4800);
    assert!(x.iter().all(|v| a.run(0.1 * v) == b.run(0.1 * v)));
    // Setting the knobs again where they are changes nothing: the filters
    // keep their state.
    let (mut a, mut b) = (Amp::new(RATE), Amp::new(RATE));
    assert!(x.iter().enumerate().all(|(i, v)| {
        if i % 100 == 0 {
            b.set();
        }
        a.run(0.1 * v) == b.run(0.1 * v)
    }));
}

#[test]
fn more_gain_is_louder_and_richer_and_tight_cuts_the_lows_first() {
    let through = |gain: f32, tight: f32, freq: f32| {
        let mut amp = Amp::new(RATE);
        (amp.gain, amp.tight) = (gain, tight);
        amp.set();
        let y: Vec<f32> = sine(RATE, freq, 19_200)
            .iter()
            .map(|v| amp.run(0.005 * v))
            .collect();
        y[9600..].to_vec()
    };
    // Clean at no gain: the note, hardly anything above it. Saturated at
    // full gain: louder, with strong harmonics.
    let (clean, driven) = (through(0.0, 0.5, 200.0), through(1.0, 0.5, 200.0));
    let harmonics = |x: &[f32]| {
        (2..8).map(|k| tone(x, RATE, 200.0 * k as f32)).sum::<f32>() / tone(x, RATE, 200.0)
    };
    assert!(harmonics(&clean) < 0.05, "{}", harmonics(&clean));
    assert!(harmonics(&driven) > 0.5, "{}", harmonics(&driven));
    assert!(rms(&driven) > 3.0 * rms(&clean));
    // Tight takes the low string down before the drive, more than a high one.
    let cut = |freq: f32| rms(&through(0.0, 1.0, freq)) / rms(&through(0.0, 0.0, freq));
    assert!(cut(60.0) < 0.3 && cut(60.0) < 0.3 * cut(2000.0));
}

#[test]
fn a_cab_is_a_speaker_not_a_wire() {
    let through = |mic: f32, cone: f32, freq: f32| {
        let mut cab = Cab::new(RATE);
        (cab.mic, cab.cone) = (mic, cone);
        cab.set();
        let y: Vec<f32> = sine(RATE, freq, 9600).iter().map(|v| cab.run(*v)).collect();
        tone(&y[4800..], RATE, freq)
    };
    // The low cut below the box, the steep fall above 5 kHz.
    assert!(through(0.5, 1.0, 30.0) < 0.2 * through(0.5, 1.0, 150.0));
    assert!(through(0.0, 1.0, 10_000.0) < 0.1 * through(0.0, 1.0, 1000.0));
    assert!(through(0.5, 1.0, 1000.0) > 0.4 && through(0.5, 1.0, 1000.0) < 2.5);
    // The mic at the cone's centre is brighter than at its edge; past the
    // ends is the end.
    assert!(through(1.0, 1.0, 6000.0) > 2.0 * through(0.0, 1.0, 6000.0));
    assert_eq!(through(9.0, 1.0, 6000.0), through(1.0, 1.0, 6000.0));
    assert_eq!(through(-9.0, 1.0, 6000.0), through(0.0, 1.0, 6000.0));
    // The cone's upper-mid peak: all of it, none, or a dip.
    let (peak, flat, dip) = (
        through(0.5, 1.0, 2300.0),
        through(0.5, 0.0, 2300.0),
        through(0.5, -1.0, 2300.0),
    );
    assert!(peak > 1.3 * flat && flat > 1.3 * dip);
    // Silence in, silence out.
    let mut cab = Cab::new(RATE);
    assert!(take(1000, || cab.run(0.0)).iter().all(|v| *v == 0.0));
}

#[test]
fn a_rig_is_an_amp_into_a_cab_set_by_its_voicing() {
    let x = sine(RATE, 110.0, 9600);
    for v in [Voicing::RHYTHM, Voicing::HEAVY, Voicing::LOW, Voicing::LEAD] {
        let mut rig = Rig::new(RATE, v);
        let (mut amp, mut cab) = (Amp::new(RATE), Cab::new(RATE));
        (amp.gain, amp.tight, amp.bass, amp.mid) = (v.gain, v.tight, v.bass, v.mid);
        (amp.treble, amp.presence, amp.level) = (v.treble, v.presence, v.level);
        (cab.mic, cab.cone) = (v.mic, v.cone);
        amp.set();
        cab.set();
        let y: Vec<f32> = x.iter().map(|s| rig.run(0.3 * s)).collect();
        assert!(
            x.iter()
                .zip(&y)
                .all(|(s, y)| cab.run(amp.run(0.3 * s)) == *y)
        );
        // A distorted guitar: loud, bounded, no offset.
        assert_finite(&y);
        assert!(rms(&y[4800..]) > 0.05 && peak(&y) < 3.0 && mean(&y[4800..]).abs() < 0.01);
        // Voiced again mid-note it goes on without a jump; voiced
        // otherwise, it sounds otherwise.
        let mut twin = rig.clone();
        twin.voice(v);
        assert_eq!(rig.run(0.2), twin.run(0.2));
        twin.voice(Voicing {
            gain: 1.0,
            mid: 6.0,
            ..v
        });
        let (a, b) = (take(2000, || rig.run(0.01)), take(2000, || twin.run(0.01)));
        assert!(a != b);
    }
}

#[test]
fn a_clean_guitar_plays_the_note_and_rings_out_to_silence() {
    for rate in RATES {
        let mut guitar = Guitar::new(rate, CLEAN, 40.0, 1);
        assert_eq!(*guitar.patch(), CLEAN);
        assert!(guitar.level() == 0.0 && play(&mut guitar, 100).0.iter().all(|v| *v == 0.0));
        let held = rate as usize / 2;
        guitar.note(196.0, 0.9, held as u64, false);
        let (l, r) = play(&mut guitar, held);
        // One take sits in the middle.
        assert_eq!(l, r);
        assert_finite(&l);
        assert!(peak(&l) > 0.1 && peak(&l) < 2.0);
        let found = loudest(&l[..held / 2], rate, 180.0, 212.0);
        assert!(
            (found - 196.0).abs() < 1.5,
            "196 Hz sounded at {found} at {rate}"
        );
        // Held, it rings (3 s): still there half a second on.
        assert!(guitar.level() > 0.001);
        // The hand lets go: damped, then nothing at all.
        let (tail, _) = play(&mut guitar, 4 * held);
        assert!(rms(&tail[held / 2..held]) < 0.01 * rms(&l[held / 2..]));
        assert!(guitar.level() < 1e-6 && tail[3 * held..].iter().all(|v| *v == 0.0));
    }
}

#[test]
fn short_notes_are_palm_muted() {
    // Held just under and just over the patch's 0.2 s, heard while both
    // are still held: the muted one is softer and dies much sooner.
    let hear = |hold: u64| {
        let mut guitar = Guitar::new(RATE, CLEAN, 40.0, 1);
        guitar.note(110.0, 1.0, hold, false);
        play(&mut guitar, 8000).0
    };
    let (muted, open) = (hear(9000), hear(10_000));
    assert!(peak(&muted[..1000]) < 0.9 * peak(&open[..1000]));
    assert!(rms(&muted[4000..]) < 0.2 * rms(&open[4000..]));
    // Darker too: less of it up high.
    let top = |x: &[f32]| {
        let mut hp = Biquad::highpass(RATE, 6000.0, 0.7);
        rms(&x[..2000].iter().map(|v| hp.run(*v)).collect::<Vec<_>>()) / rms(&x[..2000])
    };
    assert!(top(&muted) < top(&open));
}

#[test]
fn two_takes_differ_and_are_panned_apart() {
    let hear = |patch: GuitarPatch| {
        let mut guitar = Guitar::new(RATE, patch, 40.0, 2);
        guitar.note(146.8, 0.9, 20_000, false);
        play(&mut guitar, 24_000)
    };
    let onset = |x: &[f32]| x.iter().position(|v| v.abs() > 1e-6).unwrap();
    // Hard apart: each side is one take, the second late (7 ms, give or
    // take a third) and a few cents off.
    let wide = GuitarPatch {
        double: 12.0,
        width: 1.0,
        ..CLEAN
    };
    let (l, r) = hear(wide);
    let late = (onset(&r) - onset(&l)) as f32 / RATE;
    assert!(
        late > 0.007 * 0.69 && late < 0.007 * 1.31,
        "the second take is {late} s late"
    );
    let (a, b) = (
        loudest(&l[2400..], RATE, 140.0, 153.0),
        loudest(&r[2400..], RATE, 140.0, 153.0),
    );
    let cents = 1200.0 * (b / a).log2();
    assert!(
        (cents - 12.0).abs() < 4.0,
        "the takes are {cents} cents apart"
    );
    // Narrower, each side hears some of the other; at no width both hear
    // the same; with no second take there is one, in the middle.
    let (l, r) = hear(GuitarPatch { width: 0.5, ..wide });
    assert!(l != r && onset(&l) == onset(&r));
    let (l, r) = hear(GuitarPatch { width: 0.0, ..wide });
    assert_eq!(l, r);
    let (l, r) = hear(GuitarPatch {
        width: -3.0,
        ..wide
    });
    assert_eq!(l, r);
    let (l, r) = hear(GuitarPatch {
        double: 0.0,
        ..wide
    });
    assert_eq!(l, r);
    // Through rigs: each take has its own amp, so the sides still differ.
    let (l, r) = hear(GuitarPatch::RHYTHM);
    assert!(l != r && rms(&l) > 0.01 && rms(&r) > 0.01);
}

#[test]
fn chords_strum_octaves_double_and_a_new_strike_chokes_the_last() {
    // Notes struck in the same sample strum: low string first, each
    // `strum` after the last, and all of them sound.
    let mut guitar = Guitar::new(
        RATE,
        GuitarPatch {
            strum: 0.01,
            ..CLEAN
        },
        40.0,
        3,
    );
    for hz in [110.0, 164.8, 220.0] {
        guitar.note(hz, 0.9, 48_000, false);
    }
    let mut levels = Vec::new();
    let (l, _) = take2(24_000, || {
        levels.push(guitar.level());
        guitar.run()
    });
    assert!(
        levels[1] > 0.8 && levels[1] < 1.0,
        "one string is picked at once: {}",
        levels[1]
    );
    assert!(levels[470] < 1.0 && levels[490] > 1.3 && levels[950] < 2.0 && levels[970] > 2.0);
    for hz in [110.0, 164.8, 220.0] {
        assert!((loudest(&l, RATE, hz * 0.96, hz * 1.04) - hz).abs() < 1.0);
        assert!(tone(&l, RATE, hz) > 0.01);
    }
    // More notes than strings: the oldest give way, nothing breaks.
    for i in 0..30 {
        guitar.note(80.0 + 17.0 * i as f32, 0.9, 10_000, false);
    }
    let (l, _) = play(&mut guitar, 30_000);
    assert_finite(&l);
    assert!(peak(&l) < 8.0 && guitar.level() <= 8.5);
    // An octave string: a second string an octave up, at its level.
    let level = |patch: GuitarPatch| {
        let mut guitar = Guitar::new(RATE, patch, 40.0, 3);
        guitar.note(110.0, 0.8, 48_000, false);
        guitar.run();
        guitar.level()
    };
    assert_near(level(CLEAN), 0.8, 1.01);
    assert_near(
        level(GuitarPatch {
            octave: 0.5,
            ..CLEAN
        }),
        0.8 * 1.5,
        1.01,
    );
    assert_near(
        level(GuitarPatch {
            octave: 0.5,
            double: 5.0,
            late: 0.0,
            ..CLEAN
        }),
        0.8 * 3.0,
        1.01,
    );
    // With `choke`, a new strike stops what the last left ringing; without,
    // each note rings out its hold. The same note struck again re-picks
    // its string either way.
    let after = |choke: bool, second: f32| {
        let mut guitar = Guitar::new(RATE, GuitarPatch { choke, ..CLEAN }, 40.0, 3);
        guitar.note(110.0, 0.9, 96_000, false);
        play(&mut guitar, 4800);
        guitar.note(second, 0.9, 96_000, false);
        let (l, _) = play(&mut guitar, 24_000);
        (tone(&l[9600..], RATE, 110.0), guitar.level())
    };
    assert!(after(true, 185.0).0 < 0.1 * after(false, 185.0).0);
    assert!(after(false, 185.0).1 > 1.5 * after(true, 185.0).1);
    assert_near(after(false, 110.0).1, after(true, 110.0).1, 1.01);
}

#[test]
fn a_stop_silences_every_string_and_rested_rigs_put_out_nothing() {
    for patch in [
        CLEAN,
        GuitarPatch {
            voicing: Some(Voicing::LOW),
            octave: 0.4,
            ..GuitarPatch::RHYTHM
        },
    ] {
        let mut guitar = Guitar::new(RATE, patch, 30.0, 4);
        for hz in [41.2, 61.7, 82.4] {
            guitar.note(hz, 1.0, 480_000, false);
        }
        let (l, r) = play(&mut guitar, 24_000);
        assert_finite(&l);
        assert_finite(&r);
        assert!(rms(&l) > 0.01 && peak(&l) < 4.0 && peak(&r) < 4.0);
        // Strings waiting to be picked (the strum, the late take) are
        // stopped too.
        guitar.note(55.0, 1.0, 480_000, false);
        guitar.choke();
        let (l, r) = play(&mut guitar, 96_000);
        assert!(guitar.level() < 1e-4);
        assert!(
            l[68_000..].iter().chain(&r[68_000..]).all(|v| *v == 0.0),
            "it never rests"
        );
        // And it plays again afterwards.
        guitar.note(82.4, 1.0, 10_000, false);
        assert!(rms(&play(&mut guitar, 10_000).0) > 0.01);
    }
}

#[test]
fn a_held_note_can_slide_tremolo_and_wobble() {
    // Legato with a glide: the held string slides to the new note instead
    // of a second string being picked.
    let glide = GuitarPatch {
        glide: 0.03,
        double: 3.0,
        ..CLEAN
    };
    let mut guitar = Guitar::new(RATE, glide, 40.0, 5);
    guitar.note(110.0, 0.9, 96_000, false);
    play(&mut guitar, 9600);
    let before = guitar.level();
    guitar.note(146.8, 0.9, 96_000, true);
    guitar.run();
    assert!(guitar.level() <= before * 1.05, "a slide picks nothing");
    let (l, _) = play(&mut guitar, 24_000);
    assert!((loudest(&l[9600..], RATE, 100.0, 160.0) - 146.8).abs() < 1.5);
    // With nothing held, or no glide, a legato note is just a note.
    let mut guitar = Guitar::new(RATE, glide, 40.0, 5);
    guitar.note(146.8, 0.9, 96_000, true);
    guitar.run();
    assert!(guitar.level() > 0.5);
    let mut guitar = Guitar::new(RATE, CLEAN, 40.0, 5);
    guitar.note(110.0, 0.9, 96_000, false);
    play(&mut guitar, 9600);
    let before = guitar.level();
    guitar.note(146.8, 0.9, 96_000, true);
    guitar.run();
    assert!(guitar.level() > before + 0.5);

    // Tremolo picking keeps a short string sounding for as long as held.
    let level_after_a_second = |tremolo: f32| {
        let mut guitar = Guitar::new(
            RATE,
            GuitarPatch {
                tremolo,
                ring: 0.3,
                ..CLEAN
            },
            40.0,
            5,
        );
        guitar.note(196.0, 1.0, 96_000, false);
        play(&mut guitar, 48_100);
        guitar.level()
    };
    assert!(level_after_a_second(0.0) < 0.05 && level_after_a_second(16.0) > 0.4);

    // Vibrato comes in after a third of a second held, and stays within
    // its depth of the note.
    let hear = |vibrato: (f32, f32)| {
        let mut guitar = Guitar::new(RATE, GuitarPatch { vibrato, ..CLEAN }, 40.0, 5);
        guitar.note(440.0, 1.0, 96_000, false);
        play(&mut guitar, 96_000).0
    };
    let (plain, wobbly) = (hear((0.0, 0.0)), hear((6.0, 0.5)));
    assert_eq!(plain[..16_000], wobbly[..16_000]);
    assert!(plain[48_000..] != wobbly[48_000..]);
    assert_finite(&wobbly);
    let pitches: Vec<f32> = wobbly[48_000..]
        .chunks(1920)
        .map(|w| loudest(w, RATE, 400.0, 480.0))
        .collect();
    let (low, high) = pitches
        .iter()
        .fold((f32::MAX, 0.0f32), |(l, h), p| (l.min(*p), h.max(*p)));
    let depth = 440.0 * (2f32.powf(0.5 / 12.0) - 1.0);
    assert!(
        low > 440.0 - 1.3 * depth && high < 440.0 + 1.3 * depth,
        "it wobbles from {low} to {high}"
    );
    assert!(
        high - low > 0.5 * depth,
        "it barely wobbles: {low} to {high}"
    );
}

#[test]
fn heaviness_scales_the_gain_and_a_seed_is_a_take() {
    let hear = |heavy: f32, seed: u32| {
        let mut guitar = Guitar::new(RATE, GuitarPatch::RHYTHM, 40.0, seed);
        guitar.set_heavy(heavy);
        guitar.note(82.4, 0.3, 48_000, false);
        play(&mut guitar, 12_000).0
    };
    let (light, normal, heavy) = (hear(0.2, 1), hear(1.0, 1), hear(3.0, 1));
    assert!(rms(&light) < rms(&normal) && rms(&normal) < rms(&heavy));
    // Past its range (0.2..3) is the end of it.
    assert_eq!(hear(0.0, 1), light);
    assert_eq!(hear(50.0, 1), heavy);
    // The same seed is the same take; another is another.
    assert_eq!(hear(1.0, 1), normal);
    assert!(hear(1.0, 2) != normal);
    // A clean guitar has no gain to scale.
    let mut guitar = Guitar::new(RATE, CLEAN, 40.0, 1);
    let mut twin = guitar.clone();
    twin.set_heavy(3.0);
    guitar.note(82.4, 0.5, 4000, false);
    twin.note(82.4, 0.5, 4000, false);
    assert_eq!(play(&mut guitar, 4000), play(&mut twin, 4000));
}

#[test]
fn the_tone_stack_moves_each_band_by_its_decibels_and_level_scales_the_lot() {
    // A quiet tone through a clean amp, with one knob at +12 dB and at -12.
    let through = |set: fn(&mut Amp, f32), db: f32, freq: f32| {
        let mut amp = Amp::new(RATE);
        (amp.gain, amp.bass, amp.mid, amp.treble, amp.presence) = (0.0, 0.0, 0.0, 0.0, 0.0);
        set(&mut amp, db);
        amp.set();
        let y: Vec<f32> = sine(RATE, freq, 9600)
            .iter()
            .map(|v| amp.run(0.001 * v))
            .collect();
        tone(&y[4800..], RATE, freq)
    };
    // (its name, how to set it, a pitch in its band, a pitch out of it)
    type Knob = (&'static str, fn(&mut Amp, f32), f32, f32);
    let knobs: [Knob; 4] = [
        ("bass", |a, v| a.bass = v, 30.0, 5000.0),
        ("mid", |a, v| a.mid = v, 650.0, 8000.0),
        ("treble", |a, v| a.treble = v, 8000.0, 100.0),
        ("presence", |a, v| a.presence = v, 4500.0, 200.0),
    ];
    for (name, set, own, other) in knobs {
        // 24 dB between the ends is 15.8 times, at the band's centre.
        let moved = through(set, 12.0, own) / through(set, -12.0, own);
        assert!(
            moved > 9.0 && moved < 17.0,
            "{name} moved its band {moved} times"
        );
        let left = through(set, 12.0, other) / through(set, -12.0, other);
        assert!(
            left > 0.8 && left < 1.4,
            "{name} moved {other} Hz {left} times"
        );
    }
    let level = |level: f32| {
        let mut amp = Amp::new(RATE);
        amp.level = level;
        sine(RATE, 200.0, 2400)
            .iter()
            .map(|v| amp.run(0.1 * v))
            .collect::<Vec<f32>>()
    };
    let (half, full) = (level(0.25), level(0.5));
    assert!(
        rms(&full) > 0.05
            && half
                .iter()
                .zip(&full)
                .all(|(h, f)| (2.0 * h - f).abs() < 1e-6)
    );
}

#[test]
fn a_patch_sets_the_tone_the_ring_and_the_level() {
    let play_note = |patch: GuitarPatch| {
        let mut guitar = Guitar::new(RATE, patch, 40.0, 1);
        guitar.note(110.0, 0.9, 96_000, false);
        let x = play(&mut guitar, 36_000).0;
        (x, guitar.level())
    };
    // `bright`: a dull guitar has far less above 2 kHz than a bright one.
    let top = |x: &[f32]| {
        let mut hp = Biquad::highpass(RATE, 2000.0, 0.7);
        rms(&x[..9600].iter().map(|v| hp.run(*v)).collect::<Vec<_>>()) / rms(&x[..9600])
    };
    let (dull, bright) = (
        play_note(GuitarPatch {
            bright: 0.0,
            ..CLEAN
        })
        .0,
        play_note(GuitarPatch {
            bright: 1.0,
            ..CLEAN
        })
        .0,
    );
    assert!(
        top(&bright) > 3.0 * top(&dull),
        "{} and {}",
        top(&bright),
        top(&dull)
    );
    // `ring`: the seconds an open note rings. Three quarters of a second
    // in, a string that rings a quarter second has long gone, and one that
    // rings three seconds has not.
    let (short, long) = (
        play_note(GuitarPatch {
            ring: 0.25,
            ..CLEAN
        })
        .1,
        play_note(CLEAN).1,
    );
    assert!(short < 1e-4 && long > 0.001, "{short} and {long}");
    // `gain`: twice is twice, sample for sample.
    let (one, two) = (
        play_note(CLEAN).0,
        play_note(GuitarPatch { gain: 2.0, ..CLEAN }).0,
    );
    assert!(
        rms(&one) > 0.01
            && one
                .iter()
                .zip(&two)
                .all(|(a, b)| (2.0 * a - b).abs() < 1e-5)
    );
}

#[test]
fn a_doubled_rhythm_guitar_is_wide() {
    // Two takes that differ don't sum to the middle: what the sides do
    // not share is within 10 dB of what they share.
    let mut guitar = Guitar::new(RATE, GuitarPatch::RHYTHM, 30.0, 4);
    let (mut mid, mut side) = (Vec::new(), Vec::new());
    for i in 0..48_000 {
        if i % 12_000 == 0 {
            for note in [40.0, 47.0, 52.0] {
                guitar.note(hz(note), 0.9, 4800, false);
            }
        }
        let (l, r) = guitar.run();
        mid.push(l + r);
        side.push(l - r);
    }
    assert_finite(&mid);
    assert!(
        rms(&mid) > 0.05 && rms(&side) > 0.316 * rms(&mid),
        "side {} mid {}",
        rms(&side),
        rms(&mid)
    );
}

#[test]
fn a_note_let_go_stops_whenever_it_is_let_go() {
    let energy = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
    // A palm mute against an open note, half a second on: 30 dB down or more.
    let hear = |patch: GuitarPatch, hold: u64, n: usize| {
        let mut guitar = Guitar::new(RATE, patch, 30.0, 6);
        guitar.note(110.0, 0.9, hold, false);
        play(&mut guitar, n).0
    };
    let (muted, open) = (hear(CLEAN, 4800, 48_000), hear(CLEAN, 96_000, 48_000));
    assert!(energy(&muted[24_000..]) < 1e-3 * energy(&open[24_000..]));
    // Let go on the very sample a vibrato retune falls on (every 32nd),
    // the string is still damped: the retune does not bring its ring back.
    let wobbly = GuitarPatch {
        palm: 0.0,
        vibrato: (5.0, 0.3),
        ring: 6.0,
        ..CLEAN
    };
    for hold in [3199, 3200, 3201, 3232] {
        let x = hear(wobbly, hold, 28_000);
        assert!(
            energy(&x[24_000..27_000]) < 1e-4 * energy(&x[..3000]),
            "held {hold} samples"
        );
    }
    // Picked and let go at once, a note still sounds: a fresh pick is
    // never skipped as rung out.
    let x = hear(CLEAN, 1, 2400);
    assert!(energy(&x) > 0.1, "{}", energy(&x));
}
