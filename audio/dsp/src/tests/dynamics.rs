//! The compressor, the limiter, the leveller and the master they make.

use super::*;
use crate::*;

#[test]
fn a_compressor_turns_down_what_is_over_its_threshold_by_its_ratio() {
    let mut rand = Rand::new(10);
    for _ in 0..50 {
        let (threshold, ratio) = (rand.in_(0.05, 0.8), rand.in_(1.0, 20.0));
        let mut comp = Comp::new(RATE, threshold, ratio, 0.002, 0.05);
        // Under the threshold nothing happens.
        let quiet = rand.in_(0.0, threshold);
        assert!((0..2000).all(|_| comp.gain(quiet) == 1.0));
        // Over it, the level comes out `ratio` times nearer the threshold
        // (in dB), once the attack has passed.
        let loud = threshold * rand.in_(1.1, 10.0);
        let gains = take(4800, || comp.gain(loud));
        assert!(gains.windows(2).all(|w| w[1] <= w[0] && w[1] > 0.0));
        let out_db = 20.0 * (loud * gains[4799] / threshold).log10();
        let in_db = 20.0 * (loud / threshold).log10();
        assert!(
            (out_db - in_db / ratio).abs() < 0.05,
            "ratio {ratio}: {in_db} dB over came out {out_db} dB over"
        );
        // Let go, it comes back.
        let back = take(48_000, || comp.gain(0.0));
        assert!(back.windows(2).all(|w| w[1] >= w[0]) && back[47_999] == 1.0);
    }
}

/// "No sample leaves louder than `ceiling`", whatever comes in.
#[test]
fn nothing_leaves_a_limiter_over_its_ceiling() {
    let mut rand = Rand::new(11);
    // (The last: a long look-ahead at a high rate, where the running
    // minimum must see the whole window.)
    for (rate, ceiling, lookahead) in [
        (RATE, 0.89, 0.003),
        (RATE, 0.5, 0.0),
        (RATE, 0.1, 0.02),
        (RATE, 2.0, 0.0005),
        (96_000.0, 0.3, 0.05),
    ] {
        let mut limiter = Limiter::new(rate, ceiling, lookahead, 0.05);
        assert_eq!(limiter.latency(), ((lookahead * rate) as usize).max(1));
        let mut size = 0.1;
        for i in 0..300_000 {
            // Quiet stretches, loud stretches, single spikes, and now and
            // then something that isn't a number.
            if i % 1500 == 0 {
                size = [0.01, 0.3, 1.0, 5.0, 300.0][rand.below(5)];
            }
            let spike = if rand.below(4000) == 0 {
                rand.wild(-1e4, 1e4)
            } else {
                0.0
            };
            let (l, r) = limiter.run(
                size * rand.in_(-1.0, 1.0) + spike,
                size * rand.in_(-1.0, 1.0),
            );
            assert!(
                l.abs() <= ceiling && r.abs() <= ceiling,
                "sample {i}: ({l}, {r}) over {ceiling}"
            );
        }
    }
    // A ceiling under nothing, or not a number, is silence, not a crash.
    for ceiling in [-1.0, f32::NAN, 0.0] {
        let mut limiter = Limiter::new(RATE, ceiling, 0.003, 0.05);
        let (l, r) = take2(2000, || {
            limiter.run(rand.in_(-1.0, 1.0), rand.in_(-1.0, 1.0))
        });
        assert!(peak(&l) == 0.0 && peak(&r) == 0.0);
    }
}

#[test]
fn a_limiter_leaves_quiet_sound_alone_and_bends_loud_sound_smoothly() {
    let mut limiter = Limiter::new(RATE, 0.8, 0.004, 0.05);
    let late = limiter.latency();
    assert_eq!(late, 192);
    // Under the ceiling the sound comes out as it went in, `latency` late.
    let x = sine(RATE, 440.0, 10_000);
    let (l, r) = take2(10_000, {
        let mut i = 0;
        let x = x.clone();
        move || {
            i += 1;
            limiter.run(0.7 * x[i - 1], -0.35 * x[i - 1])
        }
    });
    assert!(peak(&l[..late]) == 0.0);
    for i in late..10_000 {
        assert_eq!((l[i], r[i]), (0.7 * x[i - late], -0.35 * x[i - late]));
    }
    // One loud peak: the gain is already down when the peak arrives, both
    // sides share it (the image doesn't move), it never jumps, and it
    // comes back afterwards.
    let mut limiter = Limiter::new(RATE, 0.8, 0.004, 0.05);
    let input = |i: usize| if i == 5000 { 4.0 } else { 0.4 };
    let (l, r) = take2(40_000, {
        let mut i = 0;
        move || {
            i += 1;
            limiter.run(input(i - 1), 0.2)
        }
    });
    assert_near(l[5000 + late], 0.8, 1.0001);
    assert_near(r[5000 + late], 0.2 * 0.8 / 4.0, 1.001);
    assert!(r[4999] == 0.2 && r[5000] < 0.2);
    assert!(r[5000 + late - 10] < 0.1, "the gain falls before the peak");
    assert!(
        r[late..]
            .windows(2)
            .all(|w| (w[1] - w[0]).abs() < 0.2 / 100.0)
    );
    assert!(r[5000 + late..].windows(2).all(|w| w[1] >= w[0]));
    assert_near(r[39_999], 0.2, 1.001);
}

#[test]
fn a_leveller_rides_to_its_target_and_holds_through_silence() {
    // Too quiet and too loud both come out at the target.
    for level in [0.05, 0.5] {
        let mut ride = Leveler::new(RATE, 1.0, 0.2, 8.0);
        let x = sine(RATE, 220.0, 400_000);
        let y: Vec<f32> = x
            .iter()
            .map(|v| level * v * ride.gain(level * v, level * v))
            .collect();
        assert_near(rms(&y[390_000..]), 0.2, 1.03);
        // A rest: the gain it had (near enough: it takes the 50 ms follower
        // a moment to notice) is the gain the next bar starts with.
        let held = ride.gain(0.0, 0.0);
        let rest = take(300_000, || ride.gain(0.0, 0.0));
        assert_near(rest[299_999], held, 1.1);
        assert_eq!(rest[299_999], rest[40_000]);
        // What isn't a number is not heard.
        for bad in [f32::NAN, f32::INFINITY] {
            assert_eq!(ride.gain(bad, 0.0), rest[299_999]);
            assert_eq!(ride.gain(0.1, bad), rest[299_999]);
        }
    }
    // "For the first second of sound it reads and rides over 0.3 s", so a
    // song starts at its level: a slow leveller is there within a second.
    // (Half a second of silence first: an intro's rest is not the start.)
    let mut ride = Leveler::new(RATE, 30.0, 0.2, 8.0);
    assert!((0..24_000).all(|_| ride.gain(0.0, 0.0) == 1.0));
    let x = sine(RATE, 220.0, 48_000);
    let y: Vec<f32> = x
        .iter()
        .map(|v| 0.6 * v * ride.gain(0.6 * v, 0.6 * v))
        .collect();
    assert_near(rms(&y[43_200..]), 0.2, 1.15);
}

#[test]
fn a_leveller_never_rides_further_than_its_range() {
    let mut rand = Rand::new(12);
    for range in [3.0, 1.0, 0.2, f32::NAN] {
        let most = if range >= 1.0 { range } else { 1.0 };
        let mut ride = Leveler::new(RATE, 0.05, 0.2, range);
        let mut size = 1.0;
        for i in 0..200_000 {
            if i % 5000 == 0 {
                size = [0.0, 1e-4, 0.01, 1.0, 50.0][rand.below(5)];
            }
            let g = ride.gain(size * rand.in_(-1.0, 1.0), size * rand.in_(-1.0, 1.0));
            assert!(
                g <= most * 1.0001 && g >= 0.9999 / most,
                "sample {i}: gain {g} with range {range}"
            );
        }
    }
}

#[test]
fn the_master_lands_any_mix_at_one_loudness_under_the_ceiling() {
    let s = MasterSettings::BAND;
    {
        let rate = RATE;
        let mut louds = Vec::new();
        for level in [0.12, 0.9] {
            let mut master = Master::new(rate, s);
            assert_eq!(master.settings(), s);
            assert_eq!(master.latency(), (0.003 * rate) as usize);
            let n = 6 * rate as usize;
            let x = sine(rate, 110.0, n);
            let mut noise = White::new(3);
            // A tone and some hiss, the right side a little quieter, with an
            // offset no speaker should be sent.
            let (l, r) = take2(n, {
                let mut i = 0;
                move || {
                    i += 1;
                    let v = level * (0.8 * x[i - 1] + 0.2 * noise.sample());
                    master.run(v + 0.05, 0.7 * v + 0.05)
                }
            });
            assert!(peak(&l) <= s.ceiling && peak(&r) <= s.ceiling);
            let end = &l[n - rate as usize..];
            assert!(
                mean(end).abs() < 0.002,
                "the offset is still there: {}",
                mean(end)
            );
            // The sides keep their balance.
            assert_near(rms(&r[n - rate as usize..]) / rms(end), 0.7, 1.02);
            louds
                .push((rms(end).powi(2) / 2.0 + rms(&r[n - rate as usize..]).powi(2) / 2.0).sqrt());
        }
        // About -17 dB RMS, whether the mix came in at -24 or -6.
        for loud in &louds {
            assert_near(*loud, s.target, 1.2);
        }
        assert_near(louds[0], louds[1], 1.15);
    }
}

#[test]
fn the_master_takes_new_settings_without_a_click() {
    // Loud enough that the glue is working. The same settings set again
    // change nothing: no state is thrown away, so nothing jumps.
    let (mut a, mut b) = (
        Master::new(RATE, MasterSettings::BAND),
        Master::new(RATE, MasterSettings::BAND),
    );
    for i in 0..48_000 {
        let x = 0.8 * (i as f32 * 0.02).sin();
        if i % 1000 == 77 {
            b.set(MasterSettings::BAND);
        }
        assert_eq!(a.run(x, -x), b.run(x, -x), "sample {i}");
    }
    // Any settings at any time: it reports them, and its ceiling holds
    // from that sample on.
    let mut rand = Rand::new(13);
    let mut master = Master::new(RATE, MasterSettings::BAND);
    let mut ceiling = MasterSettings::BAND.ceiling;
    for i in 0..200_000 {
        if i % 10_000 == 9_999 {
            let s = MasterSettings {
                low_cut: rand.wild(10.0, 80.0),
                shelf_hz: rand.wild(40.0, 300.0),
                shelf_db: rand.in_(-6.0, 6.0),
                glue: rand.in_(0.1, 1.0),
                ratio: rand.in_(1.0, 8.0),
                target: rand.in_(0.05, 0.3),
                range: rand.wild(1.0, 4.0),
                ceiling: rand.in_(0.3, 1.0),
            };
            master.set(s);
            ceiling = s.ceiling;
        }
        let x = 2.0 * (i as f32 * 0.02).sin();
        let (l, r) = master.run(x, 0.5 * x);
        assert!(
            l.abs() <= ceiling && r.abs() <= ceiling,
            "sample {i}: ({l}, {r}) over {ceiling}"
        );
    }
}

#[test]
fn the_masters_low_cut_and_shelf_shape_the_bottom() {
    // 50 Hz and 1 kHz at one level in; how much more 50 Hz than 1 kHz
    // comes out (the ride and the glue move both alike).
    let lows = |s: MasterSettings| {
        let mut master = Master::new(RATE, s);
        let (low, high) = (sine(RATE, 50.0, 48_000), sine(RATE, 1000.0, 48_000));
        let y: Vec<f32> = low
            .iter()
            .zip(&high)
            .map(|(l, h)| master.run(0.1 * l + 0.1 * h, 0.0).0)
            .collect();
        tone(&y[24_000..], RATE, 50.0) / tone(&y[24_000..], RATE, 1000.0)
    };
    let band = MasterSettings::BAND;
    // The band setting cuts rumble under 28 Hz and has no shelf: 50 Hz
    // passes nearly whole.
    assert_near(lows(band), 0.95, 1.06);
    // A cut at 200 Hz takes 50 Hz down 12 dB an octave: two octaves.
    assert_near(
        lows(MasterSettings {
            low_cut: 200.0,
            ..band
        }),
        1.0 / 16.0,
        1.25,
    );
    // A shelf of +6 dB (twice) and of -6 dB (half) below 400 Hz.
    assert_near(
        lows(MasterSettings {
            shelf_hz: 400.0,
            shelf_db: 6.0,
            ..band
        }) / lows(band),
        2.0,
        1.08,
    );
    assert_near(
        lows(MasterSettings {
            shelf_hz: 400.0,
            shelf_db: -6.0,
            ..band
        }) / lows(band),
        0.5,
        1.08,
    );
}

#[test]
fn the_master_comes_back_from_a_silence_at_the_level_it_had() {
    let mut master = Master::new(RATE, MasterSettings::BAND);
    let mut noise = White::new(5);
    // Six seconds of a quiet mix, two of silence, then the mix again.
    let mut music =
        |master: &mut Master, n: usize| take(n, || master.run(0.05 * noise.sample(), 0.0).0);
    let before = music(&mut master, 6 * 48_000);
    let rest = take(2 * 48_000, || master.run(0.0, 0.0).0);
    assert!(peak(&rest[4800..]) < 0.001);
    let after = music(&mut master, 24_000);
    // (The first tenth of a second is the low cut settling.)
    assert_near(rms(&after[4800..]), rms(&before[5 * 48_000..]), 1.25);
}
