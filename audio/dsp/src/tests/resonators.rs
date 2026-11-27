//! Things that ring: the modal bank and its partial tables, the string,
//! the FM pair and the vowel filter.

use super::*;
use crate::partials::{BELL, FREE_BAR, HARMONIC, MARIMBA, MEMBRANE, VIBES, WOODBLOCK, mallet};
use crate::*;

#[test]
fn a_mode_rings_at_its_pitch_and_level_for_its_time_at_every_rate() {
    for rate in RATES {
        // A low mode too: in tune far below the rate.
        for (freq, t60, amp) in [(31.0, 4.0, 0.7), (440.0, 0.5, 1.0), (9000.0, 0.25, 0.3)] {
            let mut bank = Modal::new(rate, [(freq, t60, amp)]);
            assert_eq!(bank.level(), 0.0);
            assert!(take(100, || bank.run(0.0)).iter().all(|v| *v == 0.0));
            bank.strike(1.0);
            assert_near(bank.level(), amp, 1.001);
            let x = take((t60 * rate) as usize, || bank.run(0.0));
            let early = &x[..x.len() / 4];
            assert_near(peak(early), amp, 1.1);
            let found = loudest(early, rate, freq * 0.9, freq * 1.1);
            assert!(
                (found - freq).abs() < freq * 0.004,
                "{freq} Hz rang at {found} at {rate}"
            );
            // 60 dB down after its ring time.
            assert_near(bank.level(), amp * 0.001, 1.05);
            // A second strike adds to what rings; silence stops it.
            bank.strike(2.0);
            assert!(bank.level() > 1.9 * amp);
            bank.silence();
            assert!(bank.level() == 0.0 && bank.run(0.0) == 0.0);
        }
    }
}

#[test]
fn a_bank_can_be_bent_damped_and_driven() {
    // Bent, it rings on at the new pitch, as loud, for as long.
    let mut bank = Modal::new(RATE, [(500.0, 2.0, 1.0), (800.0, 2.0, 0.5)]);
    bank.strike(1.0);
    take(1000, || bank.run(0.0));
    let before = bank.level();
    bank.bend(1.5);
    assert_eq!(bank.level(), before);
    let x = take(9600, || bank.run(0.0));
    assert!((loudest(&x, RATE, 600.0, 900.0) - 750.0).abs() < 2.0);
    assert!(tone(&x, RATE, 1200.0) > 0.2 && tone(&x, RATE, 500.0) < 0.02);
    assert_near(bank.level(), before * 0.001f32.powf(0.1), 1.02);
    // Damped, every mode is cut to the damper's time; a damper longer than
    // a mode's own ring leaves that mode alone.
    let mut bank = Modal::new(RATE, [(500.0, 2.0, 1.0), (800.0, 0.05, 1.0)]);
    bank.strike(1.0);
    bank.damp(0.1);
    take(4800, || bank.run(0.0));
    assert_near(bank.level(), 0.001, 1.1);
    // A mode changed while it rings keeps what it rings with.
    let mut bank = Modal::new(RATE, [(500.0, 2.0, 1.0)]);
    bank.strike(1.0);
    bank.set(0, 700.0, 2.0, 0.1);
    assert_near(bank.level(), 1.0, 1.001);
    bank.set(5, 100.0, 1.0, 1.0);
    assert_near(bank.level(), 1.0, 1.001);
    // Driven by a sound, it answers at its own pitch far more than off it.
    let answer = |freq: f32| {
        let mut bank = Modal::new(RATE, [(1000.0, 0.3, 1.0)]);
        let y: Vec<f32> = sine(RATE, freq, 9600)
            .iter()
            .map(|v| bank.run(*v))
            .collect();
        rms(&y)
    };
    assert!(answer(1000.0) > 20.0 * answer(1300.0));
}

#[test]
fn modes_that_cannot_sound_are_silent() {
    // At or over half the rate, at zero, below it, not a number.
    for freq in [
        24_000.0,
        30_000.0,
        1e9,
        0.0,
        -440.0,
        f32::NAN,
        f32::INFINITY,
    ] {
        let mut bank = Modal::new(RATE, [(freq, 1.0, 1.0)]);
        let mut noise = White::new(1);
        bank.strike(1.0);
        let x = take(4800, || bank.run(noise.sample()));
        assert_finite(&x);
        assert!(peak(&x[2..]) == 0.0, "a mode at {freq} Hz sounded");
    }
    // A ring time of nothing, less or not a number is a click, not a crash;
    // a bend out of the band silences rather than aliases.
    for t60 in [0.0, -1.0, f32::NAN] {
        let mut bank = Modal::new(RATE, [(440.0, t60, 1.0)]);
        bank.strike(1.0);
        let x = take(4800, || bank.run(0.0));
        assert_finite(&x);
        assert!(peak(&x[100..]) < 1e-6);
    }
    let mut bank = Modal::new(RATE, [(8000.0, 1.0, 1.0)]);
    bank.strike(1.0);
    bank.bend(4.0);
    assert!(peak(&take(100, || bank.run(0.0))[2..]) == 0.0);
}

#[test]
fn the_partial_tables_tune_a_bank() {
    // Each table is a note's partials: ratios from its lowest, the
    // loudest at 1, every one ringing for a time.
    let tables: [&[(f32, f32, f32)]; 7] = [
        &BELL, &FREE_BAR, &MARIMBA, &VIBES, &MEMBRANE, &WOODBLOCK, &HARMONIC,
    ];
    for table in tables {
        assert!(table.windows(2).all(|w| w[1].0 > w[0].0));
        assert!(
            table
                .iter()
                .all(|(ratio, amp, t60)| *ratio > 0.0 && *amp > 0.0 && *amp <= 1.0 && *t60 > 0.0)
        );
        assert_eq!(table.iter().map(|p| p.1).fold(0.0, f32::max), 1.0);
        // Struck, the bank sounds every partial at its place.
        let mut bank = Modal::<8>::tuned(RATE, 300.0, table);
        bank.strike(1.0);
        let x = take(480, || bank.run(0.0));
        for (ratio, amp, _) in table {
            assert!(
                tone(&x, RATE, 300.0 * ratio) > 0.2 * amp,
                "the partial at {ratio}"
            );
        }
    }
    // A bank smaller than the table takes its first partials; one larger
    // leaves the rest silent.
    let mut small = Modal::<2>::tuned(RATE, 300.0, &BELL);
    let mut large = Modal::<16>::tuned(RATE, 300.0, &FREE_BAR);
    small.strike(1.0);
    large.strike(1.0);
    assert_near(small.level(), BELL[0].1 + BELL[1].1, 1.001);
    assert_near(large.level(), FREE_BAR.iter().map(|p| p.1).sum(), 1.001);
    assert_finite(&take(1000, || large.run(0.0)));
}

#[test]
fn a_soft_mallet_leaves_out_the_high_modes() {
    let mut rand = Rand::new(15);
    for _ in 0..2000 {
        let (freq, contact) = (rand.in_(0.0, 20_000.0), rand.in_(-0.001, 0.01));
        let m = mallet(freq, contact);
        assert!((0.0..=1.0).contains(&m), "{freq} Hz, {contact} s: {m}");
        // No contact time (or less) is a click: every mode, fully.
        assert_eq!(mallet(freq, 0.0), 1.0);
        assert_eq!(mallet(freq, -contact.abs()), 1.0);
        // The spectrum is continuous through the point where its formula
        // divides by zero.
        let at = 1.0 / (2.0 * contact.abs().max(1e-4));
        let near = mallet(at * 1.001, contact.abs().max(1e-4));
        assert!((near - std::f32::consts::FRAC_PI_4).abs() < 0.01, "{near}");
    }
    assert_eq!(mallet(0.0, 0.003), 1.0);
    // A hard mallet (0.2 ms) excites 2 kHz nearly whole, a soft one (5 ms)
    // barely.
    assert!(mallet(2000.0, 0.0002) > 0.8 && mallet(2000.0, 0.005) < 0.05);
    assert!(mallet(100.0, 0.005) > mallet(200.0, 0.005));
}

/// "Tuned to a fraction of a sample, so high notes are in tune", and
/// "ringing as long as asked at any pitch".
#[test]
fn a_string_is_in_tune_and_rings_as_long_as_asked_at_every_rate() {
    for rate in RATES {
        for (freq, bright) in [
            (41.2, 1.0),
            (110.0, 0.2),
            (440.0, 0.6),
            (1318.5, 0.0),
            (2637.0, 1.0),
            (4186.0, 0.5),
        ] {
            let t60 = 0.8;
            let mut string = KsString::new(rate, 30.0, freq, t60, bright, 7);
            string.pluck(0.9);
            let n = (rate * t60) as usize;
            let x = take(n + n / 4, || string.run(0.0));
            assert_near(peak(&x[..(rate / freq) as usize + 1]), 0.9, 1.01);
            let window = n / 4;
            let found = loudest(&x[..n], rate, freq * 0.97, freq * 1.03);
            // Within 5 cents from 80 Hz to 2 kHz, 9 below and above.
            assert!(
                (found - freq).abs()
                    < freq
                        * if (80.0..2000.0).contains(&freq) {
                            0.0029
                        } else {
                            0.005
                        },
                "{freq} Hz sounded at {found} at {rate}"
            );
            // The note itself is 60 dB down a ring time later: within 6 dB.
            let (start, end) = (tone(&x[..window], rate, found), tone(&x[n..], rate, found));
            let fell = 20.0 * (end / start).log10();
            assert!(
                (fell + 60.0).abs() < 6.0,
                "{freq} Hz, bright {bright}, at {rate}: fell {fell} dB in its ring time"
            );
        }
    }
}

#[test]
fn a_string_can_be_picked_damped_retuned_and_driven() {
    let mut string = KsString::new(RATE, 40.0, 220.0, 3.0, 0.8, 3);
    assert!(string.level() == 0.0 && string.run(0.0) == 0.0);
    // Picked: its level reads at once, the burst has no offset, and where
    // it is picked takes out the harmonics with a node there.
    string.pick(0.8, 0.5, 1.0);
    assert_eq!(string.level(), 0.8);
    let x = take(9600, || string.run(0.0));
    assert!(mean(&x[..218]).abs() < 0.01);
    let middle = tone(&x, RATE, 440.0) / tone(&x, RATE, 220.0);
    string.pick(0.8, 0.12, 1.0);
    let x = take(9600, || string.run(0.0));
    let bridge = tone(&x, RATE, 440.0) / tone(&x, RATE, 220.0);
    assert!(
        middle < 0.15 && bridge > 3.0 * middle,
        "picked at the middle {middle}, near the bridge {bridge}"
    );
    // A soft pick is rounder than a hard one.
    let top = |hardness: f32| {
        let mut s = KsString::new(RATE, 40.0, 220.0, 3.0, 1.0, 3);
        s.pick(1.0, 0.0, hardness);
        let x = take(2400, || s.run(0.0));
        let mut hp = Biquad::highpass(RATE, 5000.0, 0.7);
        rms(&x.iter().map(|v| hp.run(*v)).collect::<Vec<_>>()) / rms(&x)
    };
    assert!(top(1.0) > 3.0 * top(0.0));
    // A finger on it: it dies in the damper's time, and the damper can be
    // pressed every sample.
    let level = string.level();
    assert!(level > 0.1);
    take(24_000, || {
        string.damp(0.05);
        string.run(0.0)
    });
    assert!(string.level() < level * 0.01);
    // Retuned while it rings (a slide), it rings on at the new pitch.
    let mut string = KsString::new(RATE, 40.0, 220.0, 3.0, 0.8, 3);
    string.pluck(1.0);
    take(2400, || string.run(0.0));
    string.tune(330.0, 3.0);
    let x = take(9600, || string.run(0.0));
    assert!((loudest(&x[2400..], RATE, 200.0, 400.0) - 330.0).abs() < 2.0);
    assert!(string.level() > 0.05);
    // Driven, it answers its own note far more than another.
    let answer = |freq: f32| {
        let mut s = KsString::new(RATE, 40.0, 220.0, 1.0, 0.8, 3);
        rms(&sine(RATE, freq, 24_000)
            .iter()
            .map(|v| s.run(0.01 * v))
            .collect::<Vec<_>>())
    };
    assert!(answer(220.0) > 10.0 * answer(275.0));
    // The same seed plucks the same string; another seed another.
    let pluck = |seed: u32| {
        let mut s = KsString::new(RATE, 40.0, 220.0, 1.0, 0.8, seed);
        s.pluck(1.0);
        take(1000, || s.run(0.0))
    };
    assert_eq!(pluck(5), pluck(5));
    assert_ne!(pluck(5), pluck(6));
}

/// "The loss can't be above 1, or the lows would grow without end":
/// whatever a string is asked for, it rings down, never up.
#[test]
fn a_string_asked_for_anything_rings_down() {
    let mut rand = Rand::new(16);
    for round in 0..150 {
        let rate = RATES[rand.below(3)];
        let lowest = rand.wild(20.0, 200.0);
        let mut string = KsString::new(
            rate,
            lowest,
            rand.wild(20.0, 5000.0),
            rand.wild(0.01, 20.0),
            rand.wild(0.0, 1.0),
            round,
        );
        string.pick(1.0, rand.in_(-0.5, 1.0), rand.in_(-1.0, 2.0));
        assert!(string.level() <= 1.0);
        let mut loudest = 0.0f32;
        for i in 0..30_000 {
            match rand.below(3000) {
                0 => string.tune(rand.wild(20.0, 5000.0), rand.wild(0.01, 20.0)),
                1 => string.set_bright(rand.wild(0.0, 1.0)),
                2 => string.damp(rand.wild(0.01, 20.0)),
                _ => {}
            }
            let y = string.run(0.0);
            assert!(
                y.is_finite() && string.level().is_finite(),
                "round {round}, sample {i}"
            );
            loudest = loudest.max(y.abs());
        }
        // A retune moves the loop's length, which can stack what rings a
        // little; it never runs away.
        assert!(loudest < 4.0, "round {round}: {loudest}");
        // A pluck of nothing is nothing.
        string.pick(0.0, 0.2, 0.5);
    }
}

#[test]
fn an_fm_pair_is_a_sine_until_it_is_modulated() {
    for rate in RATES {
        let mut pair = FmPair::new(rate, 2.0);
        let x = take(4800, || pair.next(1000.0, 0.0));
        let clean = sine(rate, 1000.0, 4800);
        assert!(x.iter().zip(&clean).all(|(a, b)| (a - b).abs() < 2e-3));
        // Modulated, sidebands appear `ratio` times the note either side.
        let x = take(4800, || pair.next(1000.0, 0.2));
        assert!(tone(&x, rate, 3000.0) > 0.2 && tone(&x, rate, 2000.0) < 0.02);
        // Feedback takes the modulator from a sine toward a saw: under a
        // light modulation, its second harmonic shows as a sideband twice
        // as far out, where a sine modulator leaves next to nothing.
        let sine_modulator = take(4800, || pair.next(1000.0, 0.01));
        pair.feedback = 0.15;
        let saw_modulator = take(4800, || pair.next(1000.0, 0.01));
        assert!(tone(&saw_modulator, rate, 5000.0) > 4.0 * tone(&sine_modulator, rate, 5000.0));
    }
    // In range and finite whatever the frequency, index, ratio and
    // feedback, and it recovers.
    let mut rand = Rand::new(17);
    let mut pair = FmPair::new(RATE, 1.0);
    for i in 0..30_000 {
        if i % 100 == 0 {
            pair.ratio = rand.in_(-8.0, 8.0);
            pair.feedback = rand.in_(-2.0, 2.0);
        }
        let y = pair.next(rand.wild(-20_000.0, 20_000.0), rand.in_(-5.0, 5.0));
        assert!(y.abs() <= 1.0001, "sample {i}: {y}");
    }
}

#[test]
fn a_formant_filter_speaks_its_vowel() {
    // The first formants of a, e, i, o, u (Peterson & Barney).
    let firsts = [730.0, 530.0, 270.0, 570.0, 300.0];
    let answer = |f: &mut Formant, freq: f32| {
        // A copy: every question is put to a filter at rest.
        let mut f = *f;
        let y: Vec<f32> = sine(RATE, freq, 9600).iter().map(|v| f.run(*v)).collect();
        tone(&y[4800..], RATE, freq)
    };
    for (vowel, first) in firsts.into_iter().enumerate() {
        let mut f = Formant::new(RATE, vowel as f32);
        // Its first resonance passes at about unity, and louder than a
        // little either side of it.
        let on = answer(&mut f, first);
        assert_near(on, 1.0, 1.25);
        assert!(on > 1.5 * answer(&mut f, first * 0.7) && on > 1.5 * answer(&mut f, first * 1.25));
        // A smaller head: every formant moves up by the shift.
        f.set(vowel as f32, 1.5);
        assert!(answer(&mut f, first * 1.5) > 1.5 * answer(&mut f, first));
    }
    // Between two vowels the formants are between theirs, and past either
    // end of the row is the end.
    let mut f = Formant::new(RATE, 0.5);
    assert!(
        answer(&mut f, 630.0) > answer(&mut f, 730.0)
            && answer(&mut f, 630.0) > answer(&mut f, 530.0)
    );
    for (out, end) in [(-3.0, 0.0), (9.0, 4.0)] {
        let (mut a, mut b) = (Formant::new(RATE, out), Formant::new(RATE, end));
        assert_eq!(answer(&mut a, 300.0), answer(&mut b, 300.0));
    }
    // Swept every sample under noise, it stays bounded.
    let (mut noise, mut rand) = (White::new(2), Rand::new(18));
    let mut f = Formant::new(RATE, 0.0);
    let y = take(100_000, || {
        f.set(rand.in_(-1.0, 5.0), rand.in_(0.5, 2.0));
        f.run(noise.sample())
    });
    assert_finite(&y);
    assert!(peak(&y) < 20.0);
}

#[test]
fn a_bright_string_keeps_its_top_and_a_dull_one_loses_it() {
    let top = |bright: f32| {
        let mut string = KsString::new(RATE, 40.0, 110.0, 3.0, bright, 9);
        string.pluck(1.0);
        let x = take(9600, || string.run(0.0));
        let mut hp = Biquad::highpass(RATE, 3000.0, 0.7);
        rms(&x[4800..].iter().map(|v| hp.run(*v)).collect::<Vec<_>>()) / rms(&x[4800..])
    };
    let (dull, half, bright) = (top(0.0), top(0.5), top(1.0));
    assert!(
        bright > 1.3 * half && half > 1.1 * dull,
        "{dull}, {half}, {bright}"
    );
    // Past 0..1 is the end of it.
    assert!(top(7.0) == bright && top(-7.0) == dull);
}

/// "In double precision, so a low mode is in tune": 30 Hz to a cent,
/// counted in whole cycles over two seconds.
#[test]
fn a_low_mode_is_in_tune_to_a_cent() {
    for rate in RATES {
        let mut bank = Modal::new(rate, [(30.0, 8.0, 1.0)]);
        bank.strike(1.0);
        let x = take(2 * rate as usize, || bank.run(0.0));
        // Where it crosses zero going up, to a fraction of a sample.
        let ups: Vec<f64> = x
            .windows(2)
            .enumerate()
            .filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0)
            .map(|(i, w)| i as f64 + f64::from(w[0] / (w[0] - w[1])))
            .collect();
        let cycles = (ups.len() - 1) as f64;
        let freq = cycles * f64::from(rate) / (ups[ups.len() - 1] - ups[0]);
        let cents = 1200.0 * (freq / 30.0).log2();
        assert!(
            cents.abs() < 1.0,
            "30 Hz rang at {freq} Hz at {rate}: {cents} cents"
        );
    }
}
