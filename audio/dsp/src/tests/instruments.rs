//! The ready voices: "each plays one note at a time and says when it is
//! done".

use super::*;
use crate::*;

/// How much of `x` is above `freq`.
fn share_above(x: &[f32], freq: f32) -> f32 {
    let mut hp = Biquad::highpass(RATE, freq, 0.7);
    rms(&x.iter().map(|v| hp.run(*v)).collect::<Vec<_>>()) / rms(x)
}

/// How much of `x` sits on the harmonics of `freq` rather than between them.
fn on_pitch(x: &[f32], rate: f32, freq: f32) -> f32 {
    let on: f32 = (1..=5).map(|k| tone(x, rate, freq * k as f32)).sum();
    let off: f32 = (1..=5)
        .map(|k| tone(x, rate, freq * (k as f32 + 0.5)))
        .sum();
    on / off
}

#[test]
fn a_harpsichord_plucks_two_strings_and_its_damper_stops_them() {
    for rate in RATES {
        let mut harp = Harpsichord::new(rate, 1);
        assert!(harp.done() && take(100, || harp.run()).iter().all(|v| *v == 0.0));
        harp.note_on(57.0, 1.0);
        assert!(!harp.done());
        let x = take(rate as usize / 2, || harp.run());
        assert_finite(&x);
        assert!(peak(&x) > 0.05 && peak(&x) < 2.0, "{}", peak(&x));
        // The 8' string at the note and the 4' an octave up.
        assert!((loudest(&x, rate, 205.0, 235.0) - 220.0).abs() < 1.5);
        assert!((loudest(&x, rate, 420.0, 460.0) - 440.0).abs() < 3.0);
        // Held, it is not done however long; released, the damper falls
        // and it is done within a couple of seconds, silent.
        assert!(!harp.done());
        harp.note_off();
        let mut tail = Vec::new();
        while !harp.done() {
            tail.push(harp.run());
            assert!(tail.len() < 3 * rate as usize);
        }
        assert!(peak(&tail[tail.len() - 100..]) < 1e-3 * peak(&x));
    }
}

#[test]
fn a_harpsichord_barely_changes_with_touch_and_low_notes_ring_longer() {
    let pluck = |note: f32, vel: f32, octave: f32| {
        let mut harp = Harpsichord::new(RATE, 2);
        harp.octave = octave;
        harp.note_on(note, vel);
        take(96_000, || harp.run())
    };
    // Velocity only sets the level, from 0.3 to 1 of it.
    let (soft, hard) = (pluck(48.0, 0.0, 0.5), pluck(48.0, 1.0, 0.5));
    assert!(
        soft.iter()
            .zip(&hard)
            .all(|(s, h)| (h * 0.3 - s).abs() < 1e-5)
    );
    assert_eq!(pluck(48.0, 9.0, 0.5), hard);
    assert_eq!(pluck(48.0, -9.0, 0.5), soft);
    // The octave string's level is a knob.
    // What it adds at half is half of what it adds at full.
    let (none, half, full) = (
        pluck(48.0, 1.0, 0.0),
        pluck(48.0, 1.0, 0.5),
        pluck(48.0, 1.0, 1.0),
    );
    let added: Vec<f32> = full.iter().zip(&none).map(|(f, n)| f - n).collect();
    assert!(rms(&added) > 0.1 * rms(&none));
    assert!((0..96_000).all(|i| (2.0 * (half[i] - none[i]) - added[i]).abs() < 1e-4));
    // Like real strings, a low note is still ringing when a high one,
    // struck as hard, has gone.
    let left = |x: &[f32]| rms(&x[86_400..]) / rms(&x[..9600]);
    assert!(left(&pluck(36.0, 1.0, 0.5)) > 5.0 * left(&pluck(96.0, 1.0, 0.5)));
}

#[test]
fn an_organ_sounds_its_drawbars() {
    for rate in RATES {
        let mut organ = Organ::new(rate, 1);
        assert!(organ.done());
        organ.note_on(57.0);
        assert!(!organ.done());
        let x = take(rate as usize / 2, || organ.run());
        let held = &x[x.len() / 2..];
        // 88 8000 000: the 16', 5⅓' and 8' wheels, and no others.
        for (wheel, drawn) in [
            (110.0, true),
            (330.0, true),
            (220.0, true),
            (440.0, false),
            (660.0, false),
            (880.0, false),
            (1760.0, false),
        ] {
            let level = tone(held, rate, wheel);
            assert_eq!(level > 0.2, drawn, "the wheel at {wheel} Hz: {level}");
            assert!(drawn || level < 0.01);
        }
        // A key held is a steady tone: an organ does not decay.
        assert_near(
            rms(&held[..held.len() / 2]),
            rms(&held[held.len() / 2..]),
            1.03,
        );
        // Released, the tone stops at once (12 ms); the key's click is
        // the last thing heard, and then it is done.
        organ.note_off();
        let tone_ends = (0.012 * rate).round() as usize;
        take(tone_ends, || organ.run());
        assert!(!organ.done());
        let click = take(48, || organ.run());
        assert!(rms(&click) > 1e-6 && rms(&click) < 0.02, "{}", rms(&click));
        let mut n = 0;
        while !organ.done() {
            organ.run();
            n += 1;
        }
        assert!((n as f32) < 0.02 * rate);
    }
}

#[test]
fn an_organ_has_nine_drawbars_percussion_and_foldback() {
    let hear = |drawbars: [f32; 9], percussion: Option<bool>, note: f32| {
        let mut organ = Organ::new(RATE, 2);
        (organ.drawbars, organ.percussion) = (drawbars, percussion);
        organ.note_on(note);
        // (Percussion is heard dying away; the wheels are steady at once.)
        take(if percussion.is_some() { 48_000 } else { 9600 }, || {
            organ.run()
        })
    };
    // Each drawbar is its wheel: 16', 5⅓', 8', 4', 2⅔', 2', 1⅗', 1⅓', 1'.
    let wheels = [0.5, 1.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0];
    for (bar, ratio) in wheels.into_iter().enumerate() {
        let mut drawbars = [0.0; 9];
        drawbars[bar] = 8.0;
        let x = hear(drawbars, None, 57.0);
        for other in wheels {
            let level = tone(&x[4800..], RATE, 220.0 * other);
            assert_eq!(
                level > 0.2,
                other == ratio,
                "drawbar {bar}, the wheel at {other}: {level}"
            );
        }
        // A drawbar goes from 0 to 8: half out is half the level, and
        // past the stops is the stop.
        drawbars[bar] = 4.0;
        let half = hear(drawbars, None, 57.0);
        assert_near(
            tone(&half[4800..], RATE, 220.0 * ratio),
            0.5 * tone(&x[4800..], RATE, 220.0 * ratio),
            1.02,
        );
        drawbars[bar] = 80.0;
        assert_eq!(hear(drawbars, None, 57.0), x);
    }
    // Percussion: the 2nd or 3rd harmonic on the attack, gone by a second.
    for (third, at) in [(false, 440.0), (true, 660.0)] {
        let x = hear(
            [8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            Some(third),
            57.0,
        );
        assert!(
            tone(&x[..4800], RATE, at) > 0.1,
            "{}",
            tone(&x[..4800], RATE, at)
        );
        assert!(tone(&x[43_200..], RATE, at) < 0.01);
    }
    // Wheels that would pass the top of the band are left out, not folded
    // back down: note 120 is 8372 Hz, its 3rd harmonic would land at 22.9 kHz.
    let x = hear([8.0; 9], None, 120.0);
    assert!(tone(&x[4800..], RATE, hz(120.0)) > 0.2);
    assert!(tone(&x[4800..], RATE, RATE - 3.0 * hz(120.0)) < 0.01);
    assert!(tone(&x[4800..], RATE, RATE - 4.0 * hz(120.0)) < 0.01);
}

#[test]
fn a_choir_swells_sings_its_note_and_fades() {
    for rate in RATES {
        let mut choir = Choir::<3>::new(rate, 3);
        assert!(choir.done() && take(100, || choir.run()).iter().all(|v| *v == 0.0));
        choir.note_on(57.0);
        let x = take(rate as usize, || choir.run());
        assert_finite(&x);
        let tenth = rate as usize / 10;
        // A slow attack (half a second), then held.
        assert!(rms(&x[..tenth / 2]) < 0.15 * rms(&x[8 * tenth..]));
        assert!(peak(&x) > 0.05 && peak(&x) < 3.0, "{}", peak(&x));
        assert!(on_pitch(&x[5 * tenth..], rate, 220.0) > 4.0);
        assert!(!choir.done());
        // A slow release: 1.2 s, to the sample, then silence.
        choir.note_off();
        let tail = take((1.2 * rate).round() as usize - 1, || choir.run());
        assert!(!choir.done() && rms(&tail[..tenth]) > rms(&tail[tail.len() - tenth..]));
        choir.run();
        assert!(choir.done() && take(100, || choir.run()).iter().all(|v| *v == 0.0));
    }
}

#[test]
fn a_choir_has_vowels_singers_and_a_seed() {
    let sing = |seed: u32, vowel: f32, vibrato: f32| {
        let mut choir = Choir::<4>::new(RATE, seed);
        (choir.vowel, choir.vibrato) = (vowel, vibrato);
        choir.note_on(45.0);
        take(52_800, || choir.run())[28_800..].to_vec()
    };
    // An "aah" has its weight around 700 Hz, an "ooh" around 300.
    let around = |x: &[f32], freq: f32| {
        let mut band = Biquad::bandpass(RATE, freq, 3.0);
        rms(&x.iter().map(|v| band.run(*v)).collect::<Vec<_>>())
    };
    let (aah, ooh) = (sing(1, 0.0, 0.15), sing(1, 4.0, 0.15));
    assert!(
        around(&aah, 730.0) / around(&aah, 300.0) > 3.0 * around(&ooh, 730.0) / around(&ooh, 300.0)
    );
    // The same seed is the same choir; another has other singers.
    assert_eq!(sing(1, 0.0, 0.15), aah);
    assert!(sing(2, 0.0, 0.15) != aah);
    // Vibrato is a knob, in semitones: how far one singer's pitch swings
    // (a 20th of a second at a time).
    let swing = |vibrato: f32| {
        let mut singer = Choir::<1>::new(RATE, 1);
        singer.vibrato = vibrato;
        singer.note_on(69.0);
        let x = take(52_800, || singer.run());
        let pitches = x[28_800..]
            .chunks(2400)
            .map(|w| loudest(w, RATE, 390.0, 490.0));
        let (low, high) = pitches.fold((f32::MAX, 0.0f32), |(l, h), p| (l.min(p), h.max(p)));
        1200.0 * (high / low).log2()
    };
    let (still, wide) = (swing(0.0), swing(1.0));
    assert!(
        still < 30.0 && wide > 100.0 && wide < 230.0,
        "{still} and {wide} cents"
    );
    // A choir of none, or of one, is still a voice that starts and ends.
    let mut none = Choir::<0>::new(RATE, 1);
    none.note_on(60.0);
    assert_finite(&take(1000, || none.run()));
    let mut one = Choir::<1>::new(RATE, 1);
    one.note_on(60.0);
    assert!(rms(&take(48_000, || one.run())) > 0.01);
}

#[test]
fn a_pad_swells_breathes_and_fades() {
    {
        let rate = RATE;
        let mut pad = Pad::new(rate);
        assert!(pad.done() && take(100, || pad.run()).iter().all(|v| *v == 0.0));
        pad.note_on(45.0);
        let x = take(2 * rate as usize, || pad.run());
        assert_finite(&x);
        let tenth = rate as usize / 10;
        // A slow swell: 1.2 s up.
        assert!(rms(&x[..tenth]) < 0.2 * rms(&x[12 * tenth..]));
        assert!(peak(&x) > 0.05 && peak(&x) < 3.0, "{}", peak(&x));
        assert!(on_pitch(&x[12 * tenth..], rate, 110.0) > 4.0);
        assert!(!pad.done());
        // Released: two seconds down, to the sample, then silence.
        pad.note_off();
        take((2.0 * rate) as usize - 1, || pad.run());
        assert!(!pad.done());
        pad.run();
        assert!(pad.done() && take(100, || pad.run()).iter().all(|v| *v == 0.0));
    }
    // `bright` opens the filter; `spread` detunes the seven saws, which
    // makes them beat.
    let hear = |bright: f32, spread: f32| {
        let mut pad = Pad::new(RATE);
        (pad.bright, pad.spread) = (bright, spread);
        pad.note_on(45.0);
        take(105_600, || pad.run())[57_600..].to_vec()
    };
    let (dark, open) = (hear(0.0, 18.0), hear(1.0, 18.0));
    assert!(share_above(&open, 1500.0) > 3.0 * share_above(&dark, 1500.0));
    assert_eq!(hear(-5.0, 18.0), dark);
    assert_eq!(hear(5.0, 18.0), open);
    let beats = |x: &[f32]| {
        let levels: Vec<f32> = x.chunks(2400).map(rms).collect();
        levels.iter().fold(0.0f32, |m, v| m.max(*v))
            / levels.iter().fold(f32::MAX, |m, v| m.min(*v))
    };
    assert!(beats(&hear(0.3, 30.0)) > 1.3 * beats(&hear(0.3, 0.0)));
}
