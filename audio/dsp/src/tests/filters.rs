//! Filters and delay lines.

use super::*;
use crate::*;

type Make = fn(f32, f32, f32, f32) -> Biquad;
const KINDS: [(&str, Make); 8] = [
    ("lowpass", |r, f, q, _| Biquad::lowpass(r, f, q)),
    ("highpass", |r, f, q, _| Biquad::highpass(r, f, q)),
    ("bandpass", |r, f, q, _| Biquad::bandpass(r, f, q)),
    ("notch", |r, f, q, _| Biquad::notch(r, f, q)),
    ("allpass", |r, f, q, _| Biquad::allpass(r, f, q)),
    ("peak", Biquad::peak),
    ("lowshelf", Biquad::lowshelf),
    ("highshelf", Biquad::highshelf),
];

/// How much of a sine at `freq` (a multiple of 10 Hz) comes out of `f`,
/// once it has settled.
fn passes(rate: f32, freq: f32, mut f: impl FnMut(f32) -> f32) -> f32 {
    let n = (rate / 10.0) as usize;
    let y: Vec<f32> = sine(rate, freq, 3 * n).into_iter().map(&mut f).collect();
    tone(&y[2 * n..], rate, freq)
}

/// `gain_at` is "computed, not measured": here it is measured, for every
/// mode at every rate.
#[test]
fn a_biquad_passes_what_gain_at_says() {
    let mut rand = Rand::new(6);
    for rate in RATES {
        for (name, make) in KINDS {
            for _ in 0..3 {
                let centre = (rand.in_(20.0, 600.0)).round() * 10.0;
                let (q, db) = (rand.in_(0.4, 4.0), rand.in_(-12.0, 12.0));
                let filter = make(rate, centre, q, db);
                for probe in [centre / 2.0, centre, centre * 2.0] {
                    let probe = (probe / 10.0).round() * 10.0;
                    let mut f = filter;
                    let (measured, computed) = (
                        passes(rate, probe, |x| f.run(x)),
                        filter.gain_at(rate, probe),
                    );
                    assert!(
                        (measured - computed).abs() < 0.01 + 0.01 * computed,
                        "{name} at {centre} Hz, q {q}, {db} dB, rate {rate}: {probe} Hz passes {measured}, not {computed}"
                    );
                }
            }
        }
    }
}

#[test]
fn each_biquad_mode_does_what_its_name_says() {
    let db = |x: f32| 10f32.powf(x / 20.0);
    for rate in RATES {
        let gain = |f: Biquad, freq: f32| f.gain_at(rate, freq);
        let (low, mid, high) = (20.0, 1000.0, 20_000.0);
        let lowpass = Biquad::lowpass(rate, mid, 2.0);
        assert_near(gain(lowpass, low), 1.0, 1.01);
        assert_near(gain(lowpass, mid), 2.0, 1.01);
        assert!(gain(lowpass, high) < 0.01);
        let highpass = Biquad::highpass(rate, mid, 2.0);
        assert!(gain(highpass, low) < 0.01);
        assert_near(gain(highpass, mid), 2.0, 1.01);
        assert_near(gain(highpass, high), 1.0, 1.01);
        let bandpass = Biquad::bandpass(rate, mid, 3.0);
        assert_near(gain(bandpass, mid), 1.0, 1.001);
        assert!(gain(bandpass, mid / 2.0) < 0.5 && gain(bandpass, mid * 2.0) < 0.5);
        let notch = Biquad::notch(rate, mid, 3.0);
        assert!(gain(notch, mid) < 1e-3);
        assert_near(gain(notch, low), 1.0, 1.01);
        assert_near(gain(notch, high), 1.0, 1.01);
        let allpass = Biquad::allpass(rate, mid, 3.0);
        let identity = Biquad::default();
        for freq in [low, 300.0, mid, 5000.0, high] {
            assert_near(gain(allpass, freq), 1.0, 1.0001);
            assert_eq!(gain(identity, freq), 1.0);
        }
        for boost in [-12.0, -3.0, 6.0] {
            let peak = Biquad::peak(rate, mid, 1.0, boost);
            assert_near(gain(peak, mid), db(boost), 1.001);
            assert_near(gain(peak, low), 1.0, 1.02);
            assert_near(gain(peak, high), 1.0, 1.02);
            let shelf = Biquad::lowshelf(rate, mid, 0.7, boost);
            assert_near(gain(shelf, low), db(boost), 1.02);
            assert_near(gain(shelf, high), 1.0, 1.02);
            let shelf = Biquad::highshelf(rate, mid, 0.7, boost);
            assert_near(gain(shelf, low), 1.0, 1.02);
            assert_near(gain(shelf, high), db(boost), 1.02);
        }
    }
    // The default passes sound through unchanged.
    let mut f = Biquad::identity();
    let mut noise = White::new(1);
    assert!((0..1000).all(|_| {
        let x = noise.sample();
        f.run(x) == x
    }));
}

/// "The frequency is clamped to 10 Hz..0.45 × `rate` and `q` to at least
/// 0.05": whatever is asked, the filter is one of those, and stable.
#[test]
fn a_biquad_asked_for_anything_is_a_stable_filter() {
    let same = |a: Biquad, b: Biquad| {
        [50.0, 700.0, 9000.0]
            .iter()
            .all(|f| a.gain_at(RATE, *f) == b.gain_at(RATE, *f))
    };
    for (name, make) in KINDS {
        for low in [0.0, -500.0, 3.0, f32::NAN, f32::NEG_INFINITY] {
            assert!(
                same(make(RATE, low, 1.0, 6.0), make(RATE, 10.0, 1.0, 6.0)),
                "{name} at {low} Hz"
            );
        }
        for high in [23_000.0, 1e9, f32::INFINITY] {
            assert!(
                same(
                    make(RATE, high, 1.0, 6.0),
                    make(RATE, 0.45 * RATE, 1.0, 6.0)
                ),
                "{name} at {high} Hz"
            );
        }
        for q in [0.0, -2.0, 0.01, f32::NAN] {
            assert!(
                same(make(RATE, 500.0, q, 6.0), make(RATE, 500.0, 0.05, 6.0)),
                "{name} with q {q}"
            );
        }
    }
    let mut rand = Rand::new(7);
    for (name, make) in KINDS {
        for _ in 0..12 {
            let (freq, q, db) = (
                rand.wild(10.0, 20_000.0),
                rand.wild(0.05, 8.0).min(8.0),
                rand.in_(-18.0, 18.0),
            );
            let mut f = make(RATE, freq, q, db);
            let mut noise = White::new(3);
            let loud = take(4000, || f.run(noise.sample()));
            // Bounded while fed, and what rings afterwards dies away.
            assert_finite(&loud);
            assert!(
                peak(&loud) < 100.0,
                "{name} at {freq} Hz, q {q}, {db} dB: {}",
                peak(&loud)
            );
            let ring = take(120_000, || f.run(0.0));
            assert!(
                peak(&ring[119_000..]) < 1e-3,
                "{name} at {freq} Hz, q {q}, {db} dB rings on"
            );
        }
    }
}

#[test]
fn retuning_a_filter_keeps_what_it_rings_with() {
    let x = sine(RATE, 300.0, 4000);
    let to = Biquad::lowpass(RATE, 2000.0, 0.7);
    let mut swept = Biquad::lowpass(RATE, 400.0, 0.7);
    let mut pole = OnePole::new(RATE, 400.0);
    // Retuned while its output is far from zero,
    let mut at = 0;
    let mut last = (0.0, 0.0);
    while at < 1000 || last.0 < 0.5 {
        last = (swept.run(x[at]), pole.lp(x[at]));
        at += 1;
    }
    swept.retune(to);
    pole.retune(RATE, 2000.0);
    // it is the new filter from here on,
    assert_eq!(swept.gain_at(RATE, 3000.0), to.gain_at(RATE, 3000.0));
    // and its next sample goes on from the last: no click, where the new
    // filter started from nothing would jump.
    let next = (swept.run(x[at]), pole.lp(x[at]));
    assert!((next.0 - last.0).abs() < 0.1 && (next.1 - last.1).abs() < 0.1);
    let (mut fresh, mut fresh_pole) = (to, OnePole::new(RATE, 2000.0));
    assert!((fresh.run(x[at]) - last.0).abs() > 0.3 && (fresh_pole.lp(x[at]) - last.1).abs() > 0.2);
    let after: Vec<f32> = x[at + 1..].iter().map(|v| swept.run(*v)).collect();
    assert!(tone(&after[400..2000], RATE, 300.0) > 0.95);
}

#[test]
fn a_one_pole_splits_a_sound_into_lows_and_the_rest() {
    for rate in RATES {
        let (mut a, mut b) = (OnePole::new(rate, 300.0), OnePole::new(rate, 300.0));
        let mut noise = White::new(2);
        for _ in 0..1000 {
            let x = noise.sample();
            assert!((a.lp(x) + b.hp(x) - x).abs() < 1e-6);
        }
        // A steady level passes the low side whole; the corner is 3 dB down.
        let mut f = OnePole::new(rate, 300.0);
        assert!((take(rate as usize, || f.lp(0.5))[rate as usize - 1] - 0.5).abs() < 1e-4);
        let mut f = OnePole::new(rate, 300.0);
        assert_near(passes(rate, 300.0, |x| f.lp(x)), 0.5f32.sqrt(), 1.03);
        let mut f = OnePole::new(rate, 300.0);
        assert!(passes(rate, 30.0, |x| f.lp(x)) > 0.98);
        let mut f = OnePole::new(rate, 300.0);
        assert!(passes(rate, 30.0, |x| f.hp(x)) < 0.12);
        let mut f = OnePole::new(rate, 300.0);
        assert!(passes(rate, 6000.0, |x| f.hp(x)) > 0.9);
    }
}

#[test]
fn a_state_variable_filter_gives_every_mode_at_once() {
    for rate in RATES {
        for (freq, q) in [(200.0, 0.7), (1000.0, 4.0), (15_000.0, 2.0)] {
            // At the cutoff the band, the low and the high all ring `q`
            // times; in tune up to near the top of the band.
            for mode in 0..6 {
                let mut f = Svf::new(rate, freq, q);
                let at = |probe: f32, f: &mut Svf| {
                    passes(rate, probe, |x| {
                        let out = f.run(x);
                        [out.low, out.band, out.high, out.notch, out.peak, out.all][mode]
                    })
                };
                let (below, on, above) = (
                    at(freq / 10.0, &mut f),
                    at(freq, &mut f),
                    at((freq * 10.0).min(0.45 * rate).max(freq), &mut f),
                );
                // (well below the cutoff, at it): what should pass, or at most.
                let (far, here) = match mode {
                    0 => (Ok(1.0), Ok(q)),
                    1 => (Err(0.2 * q.max(1.0)), Ok(q)),
                    2 => (Err(0.02), Ok(q)),
                    3 => (Ok(1.0), Err(0.02)),
                    4 => (Ok(1.0), Ok(2.0 * q)),
                    _ => (Ok(1.0), Ok(1.0)),
                };
                for (got, want) in [(below, far), (on, here)] {
                    match want {
                        Ok(gain) => assert_near(got, gain, 1.03),
                        Err(most) => assert!(got < most, "mode {mode} at {freq} Hz, q {q}: {got}"),
                    }
                }
                if mode == 5 {
                    assert_near(above, 1.0, 1.03);
                }
            }
        }
    }
    // The six outputs are sums of three, sample by sample; `tick` is `set`
    // then `run`.
    let (mut a, mut b) = (Svf::new(RATE, 500.0, 1.0), Svf::new(RATE, 500.0, 1.0));
    let (mut noise, mut rand) = (White::new(4), Rand::new(8));
    for _ in 0..2000 {
        let (x, freq, q) = (noise.sample(), rand.in_(50.0, 5000.0), rand.in_(0.5, 5.0));
        let out = a.tick(RATE, freq, q, x);
        b.set(RATE, freq, q);
        let same = b.run(x);
        assert_eq!(
            (out.low, out.band, out.high),
            (same.low, same.band, same.high)
        );
        assert_eq!(out.notch, out.low + out.high);
        assert_eq!(out.peak, out.low - out.high);
        assert!((out.low + out.high + out.band / q - x).abs() < 1e-3);
    }
}

/// "Its cutoff and resonance can change every sample": moved anywhere a
/// caller might, every sample, under full-scale noise, it stays bounded.
#[test]
fn a_state_variable_filter_swept_every_sample_stays_bounded() {
    let (mut noise, mut rand) = (White::new(5), Rand::new(9));
    let mut f = Svf::default();
    for i in 0..200_000 {
        let (freq, q) = (rand.wild(20.0, 20_000.0), rand.wild(0.3, 10.0).min(10.0));
        let out = f.tick(RATE, freq, q, noise.sample());
        for y in [out.low, out.band, out.high, out.notch, out.peak, out.all] {
            assert!(y.abs() < 1000.0, "sample {i}: {y} at {freq} Hz, q {q}");
        }
    }
}

#[test]
fn a_delay_line_gives_back_what_was_pushed_that_long_ago() {
    // Asked for nothing, it still holds the six samples a cubic tap needs.
    for len in [0, 6, 100] {
        let mut line = Line::new(len);
        let most = len.max(6) - 2;
        for i in 1..=500 {
            line.push(i as f32);
            for ago in 1..=most.min(i) {
                assert_eq!(line.tap(ago as f32), (i - ago + 1) as f32);
            }
        }
        // Between two samples, the line between them; a cubic tap agrees on
        // a ramp, which is a line.
        assert_eq!(line.tap(1.5), 499.5);
        assert_eq!(line.tap(2.25), 498.75);
        assert_eq!(line.tap_cubic(2.0), 499.0);
        assert!((line.tap_cubic(2.25) - 498.75).abs() < 1e-3);
        assert!((line.tap_cubic(2.9) - 498.1).abs() < 1e-3);
        // What it cannot give is clamped to what it holds, never a panic.
        assert_eq!(line.tap(0.0), 500.0);
        assert_eq!(line.tap(-9.0), 500.0);
        assert_eq!(line.tap(f32::NAN), 500.0);
        assert_eq!(line.tap(1e9), line.tap(most as f32));
        assert_eq!(line.tap(f32::INFINITY), line.tap(most as f32));
        assert_eq!(line.tap_cubic(f32::NAN), 499.0);
        assert_eq!(line.tap_cubic(-1.0), 499.0);
        assert_eq!(line.tap_cubic(1e9), line.tap_cubic((most - 1) as f32));
        line.clear();
        assert!((1..=most).all(|ago| line.tap(ago as f32) == 0.0));
    }
    // A cubic tap follows a curve closer than a straight one does.
    let mut line = Line::new(64);
    let curve = |i: f32| (i * 0.3).sin();
    for i in 0..64 {
        line.push(curve(i as f32));
    }
    let (mut straight, mut cubic) = (0.0f32, 0.0f32);
    for k in 0..100 {
        let ago = 10.0 + k as f32 / 100.0;
        let real = curve(64.0 - ago);
        straight = straight.max((line.tap(ago) - real).abs());
        cubic = cubic.max((line.tap_cubic(ago) - real).abs());
    }
    assert!(
        cubic < 0.2 * straight && cubic < 1e-3,
        "cubic {cubic}, straight {straight}"
    );
}

#[test]
fn a_comb_echoes_and_an_allpass_only_smears() {
    // An echo every `delay` samples, each `feedback` times the last.
    let mut comb = Comb::new(100, 100.0, 0.5, 0.0);
    let y: Vec<f32> = (0..500)
        .map(|i| comb.run(if i == 0 { 1.0 } else { 0.0 }))
        .collect();
    for (i, v) in y.iter().enumerate() {
        let echo = if i > 0 && i % 100 == 0 {
            0.5f32.powi(i as i32 / 100 - 1)
        } else {
            0.0
        };
        assert_eq!(*v, echo, "sample {i}");
    }
    // Damped, the highs die first: each echo of a click is lower and wider.
    let mut comb = Comb::new(100, 100.0, 0.9, 0.5);
    let y: Vec<f32> = (0..500)
        .map(|i| comb.run(if i == 0 { 1.0 } else { 0.0 }))
        .collect();
    assert!(y[200] < 0.5 && y[201] > 0.1 && y[300] < y[200]);
    // Damping and feedback past their range ring on, bounded, not away.
    let mut comb = Comb::new(100, 1e9, 0.99, 7.0);
    let mut noise = White::new(6);
    let y = take(100_000, || comb.run(noise.sample()));
    assert_finite(&y);
    assert!(peak(&y) < 200.0);

    // An allpass loses and adds nothing: a click's energy all comes out,
    for gain in [-0.7, 0.3, 0.7] {
        let mut ap = Allpass::new(50, 37.0, gain);
        let y: Vec<f32> = (0..5000)
            .map(|i| ap.run(if i == 0 { 1.0 } else { 0.0 }))
            .collect();
        assert_near(y.iter().map(|v| v * v).sum::<f32>(), 1.0, 1.001);
        // smeared over many samples, the first as loud as the gain.
        assert_eq!(y[0], -gain);
        assert!(y.iter().filter(|v| v.abs() > 1e-4).count() > 3);
        // and every pitch passes at its own level.
        for freq in [100.0, 1000.0, 10_000.0] {
            let mut ap = Allpass::new(50, 37.0, gain);
            assert_near(passes(RATE, freq, |x| ap.run(x)), 1.0, 1.001);
        }
    }
    // Its line can be read elsewhere, for outputs from inside a tank.
    let mut ap = Allpass::new(50, 37.0, 0.5);
    ap.run(1.0);
    assert_eq!(ap.tap(1.0), 1.0);
    ap.run(0.0);
    assert_eq!((ap.tap(1.0), ap.tap(2.0)), (0.0, 1.0));
}

#[test]
fn a_ping_pong_echo_bounces_from_left_to_right() {
    let mut echo = PingPong::new(RATE);
    // Every 227 ms, keeping 38%, unless set.
    assert_near(echo.time, 0.2268 * RATE, 1.001);
    assert_eq!(echo.feedback, 0.38);
    echo.time = 1000.0;
    let (l, r) = take2(5000, {
        let mut i = 0;
        move || {
            i += 1;
            echo.run(if i == 1 { 1.0 } else { 0.0 })
        }
    });
    let energy = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
    // Nothing, then the left, then the right, then the left again, fainter
    // and darker each time round.
    assert_eq!(
        energy(&l[..1000]) + energy(&r[..2000]) + energy(&l[1500..3000]),
        0.0
    );
    assert!(l[1000] > 0.1);
    assert_eq!(&l[1000..1500], &r[2000..2500]);
    assert_eq!(energy(&r[2500..4000]), 0.0);
    let again = energy(&l[3000..3500]) / energy(&l[1000..1500]);
    assert!(again > 0.01 && again < 0.38 * 0.38, "{again}");
    assert!(l[3000] / l[1000] < 0.38 * 0.5);
    // A time past the two seconds it holds is two seconds.
    let mut echo = PingPong::new(8000.0);
    echo.time = 1e9;
    echo.feedback = 1.0;
    let mut noise = White::new(7);
    let (l, r) = take2(80_000, || echo.run(0.2 * noise.sample()));
    assert_finite(&l);
    assert_finite(&r);
    assert_eq!(energy(&l[..15_990]), 0.0);
    assert!(energy(&l[16_000..17_000]) > 0.0 && peak(&l) < 50.0);
}

/// "A pitched resonator at `rate / delay` Hz."
#[test]
fn a_comb_rings_at_the_pitch_of_its_delay() {
    let mut noise = White::new(8);
    let mut comb = Comb::new(100, 100.0, 0.95, 0.0);
    let y = take(48_000, || comb.run(noise.sample()));
    // 480 Hz and its multiples.
    for k in [1.0, 2.0, 3.0] {
        let found = loudest(&y[24_000..], RATE, 480.0 * k - 200.0, 480.0 * k + 200.0);
        assert!(
            (found - 480.0 * k).abs() < 5.0,
            "harmonic {k} at {found} Hz"
        );
    }
}
