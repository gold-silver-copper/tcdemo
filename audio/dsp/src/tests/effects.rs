//! Rooms (reverb, plate, spring), the sweeping effects, tape and the
//! bitcrusher.

use super::*;
use crate::*;

/// A short burst of noise, then silence, `n` samples in all.
fn burst(n: usize, seed: u32) -> Vec<f32> {
    let mut noise = White::new(seed);
    (0..n)
        .map(|i| if i < 480 { noise.sample() } else { 0.0 })
        .collect()
}

/// How alike two signals are, -1..1.
fn alike(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    dot / (rms(a) * rms(b) * a.len() as f32)
}

fn db(ratio: f32) -> f32 {
    20.0 * ratio.log10()
}

#[test]
fn a_reverb_tail_falls_60_db_in_the_time_set_at_every_rate() {
    for (rate, size, times) in [
        (44_100.0, 1.0, &[0.8][..]),
        (RATE, 1.0, &[0.8, 2.5][..]),
        (RATE, 0.3, &[0.8][..]),
        (RATE, 2.0, &[0.8][..]),
        (96_000.0, 1.0, &[0.8][..]),
    ] {
        for &seconds in times {
            let mut reverb = Reverb::sized(rate, size);
            reverb.decay(seconds);
            reverb.damp = 0.0;
            let n = (rate * (seconds + 0.5)) as usize;
            let (l, r) = take2(n, {
                let x = burst(n, 1);
                let mut i = 0;
                move || {
                    i += 1;
                    reverb.run(x[i - 1])
                }
            });
            assert_finite(&l);
            // Between a quarter of a second in and `seconds` later.
            let (from, window) = ((0.25 * rate) as usize, (0.2 * rate) as usize);
            let to = from + (seconds * rate) as usize;
            for side in [&l, &r] {
                let fell = db(rms(&side[to..to + window]) / rms(&side[from..from + window]));
                assert!(
                    (fell + 60.0).abs() < 8.0,
                    "{seconds} s at {rate}, size {size}: fell {fell} dB"
                );
            }
            // Dense, and the two sides unrelated.
            assert!(alike(&l[from..to], &r[from..to]).abs() < 0.2);
        }
    }
}

#[test]
fn a_reverb_fed_nothing_is_silent_and_a_rested_one_is_a_new_one() {
    let mut reverb = Reverb::new(RATE);
    assert!((0..1000).all(|_| reverb.run(0.0) == (0.0, 0.0)));
    // After a sound its tail falls under -140 dB, and then it is silence
    // exactly, not a tail that never ends.
    reverb.decay(0.3);
    let x = burst(96_000, 2);
    let (l, _) = take2(96_000, {
        let x = x.clone();
        let mut i = 0;
        let reverb = &mut reverb;
        move || {
            i += 1;
            reverb.run(x[i - 1])
        }
    });
    assert!(rms(&l[..4800]) > 1e-3);
    assert!(l[72_000..].iter().all(|v| *v == 0.0));
    // From there it answers like one that was never fed: here, one that
    // only kept time.
    let mut fresh = Reverb::new(RATE);
    fresh.decay(0.3);
    for _ in 0..97_000 {
        fresh.idle();
    }
    for v in &x[..20_000] {
        assert_eq!(reverb.run(*v), fresh.run(*v));
    }
}

/// "Two reverbs asked for the same samples wander alike whatever each was
/// fed: stems add up to the mix."
#[test]
fn reverbs_of_two_stems_add_up_to_the_reverb_of_the_mix() {
    let n = 60_000;
    let (first, second) = (burst(n, 3), burst(n - 20_000, 4));
    let stem = |i: usize| (first[i], if i < 20_000 { 0.0 } else { second[i - 20_000] });
    let (mut a, mut b, mut mix) = (Reverb::new(RATE), Reverb::new(RATE), Reverb::new(RATE));
    for i in 0..n {
        let (x, y) = stem(i);
        let wet_a = a.run(x);
        // The second stem's reverb is skipped while its stem is silent.
        let wet_b = if i < 20_000 {
            b.idle();
            (0.0, 0.0)
        } else {
            b.run(y)
        };
        let wet = mix.run(x + y);
        assert!(
            (wet_a.0 + wet_b.0 - wet.0).abs() < 1e-4 && (wet_a.1 + wet_b.1 - wet.1).abs() < 1e-4,
            "sample {i}"
        );
    }
}

#[test]
fn a_reverb_has_a_size_a_low_cut_and_damping_and_never_runs_away() {
    let tail = |mut reverb: Reverb, x: &[f32]| -> Vec<f32> {
        x.iter().map(|v| reverb.run(*v).0).collect()
    };
    let x = burst(48_000, 5);
    let onset = |y: &[f32]| y.iter().position(|v| v.abs() > 1e-6).unwrap();
    // A smaller room answers sooner; sizes past 0.1..2 are the ends.
    let (small, normal, large) = (
        tail(Reverb::sized(RATE, 0.3), &x),
        tail(Reverb::new(RATE), &x),
        tail(Reverb::sized(RATE, 2.0), &x),
    );
    assert!(onset(&small) < onset(&normal) && onset(&normal) < onset(&large));
    assert_eq!(tail(Reverb::sized(RATE, 1.0), &x), normal);
    assert_eq!(tail(Reverb::sized(RATE, 50.0), &x), large);
    assert_eq!(
        tail(Reverb::sized(RATE, -1.0), &x),
        tail(Reverb::sized(RATE, 0.1), &x)
    );
    // The tail hears little below 200 Hz unless the cut is lowered.
    let bass: Vec<f32> = sine(RATE, 60.0, 48_000)
        .iter()
        .enumerate()
        .map(|(i, v)| if i < 24_000 { *v } else { 0.0 })
        .collect();
    let mut full = Reverb::new(RATE);
    full.set_low_cut(20.0);
    assert!(rms(&tail(full, &bass)) > 2.0 * rms(&tail(Reverb::new(RATE), &bass)));
    // Damped, the highs die faster than the lows.
    let top = |damp: f32| {
        let mut reverb = Reverb::new(RATE);
        reverb.damp = damp;
        let y = tail(reverb, &x);
        let mut hp = Biquad::highpass(RATE, 4000.0, 0.7);
        rms(&y[24_000..].iter().map(|v| hp.run(*v)).collect::<Vec<_>>()) / rms(&y[24_000..])
    };
    assert!(top(0.8) < 0.5 * top(0.0));
    // Feedback, damping and decay past their ranges, under loud noise:
    // bounded, and it still dies away afterwards.
    let mut reverb = Reverb::new(RATE);
    let mut noise = White::new(6);
    for (feedback, damp) in [(7.0, -3.0), (-7.0, 9.0), (1.0, 0.5)] {
        (reverb.feedback, reverb.damp) = (feedback, damp);
        let (l, r) = take2(48_000, || reverb.run(noise.sample()));
        assert_finite(&l);
        assert!(peak(&l) < 20.0 && peak(&r) < 20.0, "{}", peak(&l));
    }
    reverb.decay(0.0);
    let (l, _) = take2(96_000, || reverb.run(0.0));
    assert!(l[72_000..].iter().all(|v| *v == 0.0));
}

#[test]
fn a_plate_and_a_spring_ring_and_die() {
    {
        let rate = RATE;
        let n = 3 * rate as usize / 2;
        let x = burst(n, 7);
        let ring = |mut room: Box<dyn FnMut(f32) -> (f32, f32)>| -> (Vec<f32>, Vec<f32>) {
            x.iter().map(|v| room(*v)).unzip()
        };
        let plate = |decay: f32, damp: f32| {
            let mut plate = Plate::new(rate);
            (plate.decay, plate.damp) = (decay, damp);
            ring(Box::new(move |v| plate.run(v)))
        };
        let spring = |feedback: f32| {
            let mut spring = Spring::new(rate);
            spring.feedback = feedback;
            ring(Box::new(move |v| spring.run(v)))
        };
        let sec = rate as usize;
        for (name, (l, r), (longer, _)) in [
            ("plate", plate(0.5, 0.3), plate(0.9, 0.3)),
            ("spring", spring(0.5), spring(0.9)),
        ] {
            assert_finite(&l);
            assert_finite(&r);
            // It sounds on both sides, differently, and dies away; turned
            // up, it rings longer.
            assert!(
                rms(&l[..sec / 2]) > 1e-3 && rms(&r[..sec / 2]) > 1e-3,
                "{name} at {rate}"
            );
            assert!(
                alike(&l[..sec], &r[..sec]).abs() < 0.3,
                "{name}'s sides are alike"
            );
            let left = |x: &[f32]| rms(&x[sec..]) / rms(&x[..sec / 2]);
            assert!(left(&l) < 0.03, "{name} at {rate} rings on: {}", left(&l));
            assert!(left(&longer) > 3.0 * left(&l), "{name} at {rate}");
        }
        // Past their ranges and under loud noise for seconds, neither runs away.
        let mut noise = White::new(8);
        let (mut plate, mut spring) = (Plate::new(rate), Spring::new(rate));
        (plate.decay, plate.damp, spring.feedback) = (9.0, -9.0, 9.0);
        for _ in 0..n {
            let x = noise.sample();
            let (p, s) = (plate.run(x), spring.run(x));
            assert!(p.0.abs() < 50.0 && p.1.abs() < 50.0 && s.0.abs() < 50.0 && s.1.abs() < 50.0);
        }
    }
}

#[test]
fn a_plate_can_wait_and_damp_and_a_spring_chirps() {
    let click: Vec<f32> = (0..24_000)
        .map(|i| if i == 0 { 1.0 } else { 0.0 })
        .collect();
    let onset = |y: &[f32]| y.iter().position(|v| v.abs() > 1e-5).unwrap();
    let plate = |predelay: f32, damp: f32| {
        let mut plate = Plate::new(RATE);
        (plate.predelay, plate.damp) = (predelay, damp);
        click.iter().map(|v| plate.run(*v).0).collect::<Vec<f32>>()
    };
    // The predelay is in samples.
    let at = onset(&plate(0.0, 0.3));
    assert_eq!(onset(&plate(1000.0, 0.3)), at + 1000);
    assert_eq!(onset(&plate(1.0, 0.3)), at + 1);
    assert_eq!(onset(&plate(-5.0, 0.3)), at);
    // More than it holds (0.2 s) is what it holds.
    assert!(onset(&plate(1e9, 0.3)) <= at + 9600);
    // Damped, the highs die faster.
    let top = |y: &[f32]| {
        let mut hp = Biquad::highpass(RATE, 4000.0, 0.7);
        rms(&y[12_000..].iter().map(|v| hp.run(*v)).collect::<Vec<_>>()) / rms(&y[12_000..])
    };
    assert!(top(&plate(0.0, 0.9)) < 0.5 * top(&plate(0.0, 0.0)));

    // A spring: each echo of a click comes back spread into a chirp tens
    // of milliseconds long, and a steady push (no sound) is not passed.
    let mut spring = Spring::new(RATE);
    let (l, r) = take2(24_000, {
        let mut i = 0;
        move || {
            i += 1;
            spring.run(click[i - 1])
        }
    });
    let sounding = |y: &[f32]| y[..4800].iter().filter(|v| v.abs() > 1e-3).count();
    assert!(
        sounding(&l) > 480 && sounding(&r) > 480,
        "{} {}",
        sounding(&l),
        sounding(&r)
    );
    assert!(
        onset(&l) > 1000 && onset(&l) < onset(&r),
        "the left spring is the shorter"
    );
    let mut spring = Spring::new(RATE);
    let (l, _) = take2(96_000, || spring.run(0.5));
    assert!(peak(&l[90_000..]) < 0.01);
}

#[test]
fn the_sweeping_effects_mix_from_dry_to_wet() {
    let mut noise = White::new(9);
    let x = take(24_000, || 0.5 * noise.sample());
    let mut chorus = Chorus::<3>::new(RATE, 0.8, 0.5);
    let mut flanger = Flanger::new(RATE, 0.4, 5.0);
    let mut phaser = Phaser::<6>::new(RATE, 0.5, 300.0, 3000.0);
    // All dry: the sound itself.
    (chorus.mix, flanger.mix, phaser.mix) = (0.0, 0.0, 0.0);
    for v in &x {
        assert_eq!(chorus.run(*v), (*v, *v));
        assert_eq!(flanger.run(*v), *v);
        assert_eq!(phaser.run(*v), *v);
    }
    // All wet: none of the sound itself, only its delayed copies. A
    // chorus's are 7 to 25 ms late, a flanger's 0.1 ms to its longest.
    let click = |i: usize| if i == 0 { 1.0 } else { 0.0 };
    let mut chorus = Chorus::<3>::new(RATE, 0.8, 1.0);
    chorus.mix = 1.0;
    let (l, r) = take2(4800, {
        let mut i = 0;
        move || {
            i += 1;
            chorus.run(click(i - 1))
        }
    });
    let ms = |from: f32, to: f32, y: &[f32]| rms(&y[(from * 48.0) as usize..(to * 48.0) as usize]);
    assert!(ms(0.0, 6.9, &l) == 0.0 && ms(25.1, 100.0, &l) == 0.0 && ms(6.9, 25.1, &l) > 0.01);
    assert!(ms(0.0, 6.9, &r) == 0.0 && ms(25.1, 100.0, &r) == 0.0 && l != r);
    let mut flanger = Flanger::new(RATE, 0.4, 5.0);
    (flanger.mix, flanger.feedback) = (1.0, 0.0);
    let y: Vec<f32> = (0..4800).map(|i| flanger.run(click(i))).collect();
    assert!(ms(0.0, 0.04, &y) == 0.0 && ms(5.1, 100.0, &y) == 0.0 && ms(0.04, 5.1, &y) > 0.01);
    // A phaser's wet side is allpasses: every pitch at its own level.
    let mut phaser = Phaser::<6>::new(RATE, 0.5, 300.0, 3000.0);
    (phaser.mix, phaser.feedback) = (1.0, 0.0);
    let y: Vec<f32> = x.iter().map(|v| phaser.run(*v)).collect();
    assert_near(rms(&y), rms(&x), 1.02);
    // Mixed, its notches take some of the sound away, and they move.
    phaser.mix = 0.5;
    let tone_through = |phaser: &mut Phaser<6>| {
        let y: Vec<f32> = sine(RATE, 900.0, 96_000)
            .iter()
            .map(|v| phaser.run(*v))
            .collect();
        let levels: Vec<f32> = y.chunks(2400).map(rms).collect();
        (
            levels.iter().fold(f32::MAX, |m, v| m.min(*v)),
            levels.iter().fold(0.0f32, |m, v| m.max(*v)),
        )
    };
    let (least, most) = tone_through(&mut phaser);
    assert!(
        least < 0.3 * most && most < 0.75,
        "a 900 Hz tone ran from {least} to {most}"
    );
}

#[test]
fn the_sweeping_effects_stay_bounded_past_their_ranges() {
    let mut rand = Rand::new(21);
    let mut noise = White::new(10);
    for rate in RATES {
        let mut chorus = Chorus::<4>::new(rate, rand.in_(0.0, 5.0), 9.0);
        let mut none = Chorus::<0>::new(rate, 1.0, 0.5);
        let mut flanger = Flanger::new(rate, rand.in_(0.0, 5.0), rand.in_(-1.0, 12.0));
        let mut phaser = Phaser::<8>::new(
            rate,
            rand.in_(0.0, 5.0),
            rand.in_(-100.0, 2000.0),
            rand.in_(0.0, 1e6),
        );
        let mut bare = Phaser::<0>::new(rate, 1.0, 5000.0, 200.0);
        let mut rotary = Rotary::new(rate);
        (flanger.feedback, phaser.feedback, bare.feedback) = (9.0, 9.0, 9.0);
        for i in 0..30_000 {
            if i % 3000 == 0 {
                flanger.feedback = -flanger.feedback;
                rotary.fast = !rotary.fast;
            }
            let x = noise.sample();
            let (c, n, r) = (chorus.run(x), none.run(x), rotary.run(x));
            for y in [
                c.0,
                c.1,
                n.0,
                n.1,
                r.0,
                r.1,
                flanger.run(x),
                phaser.run(x),
                bare.run(x),
            ] {
                assert!(y.abs() < 60.0, "sample {i} at {rate}: {y}");
            }
            // A chorus of no voices is the dry share of the sound.
            assert_eq!(n, (0.5 * x, 0.5 * x));
        }
    }
    // Feedback and depth past their ranges are the ends of them.
    let (mut a, mut b) = (Flanger::new(RATE, 0.4, 5.0), Flanger::new(RATE, 0.4, 5.0));
    (a.feedback, b.feedback) = (-9.0, -0.95);
    let (mut c, mut d) = (
        Phaser::<4>::new(RATE, 0.4, 200.0, 2000.0),
        Phaser::<4>::new(RATE, 0.4, 200.0, 2000.0),
    );
    (c.feedback, d.feedback) = (-9.0, 0.0);
    let (mut e, mut f) = (
        Chorus::<2>::new(RATE, 0.4, -9.0),
        Chorus::<2>::new(RATE, 0.4, 0.0),
    );
    for _ in 0..5000 {
        let x = noise.sample();
        assert_eq!(a.run(x), b.run(x));
        assert_eq!(c.run(x), d.run(x));
        assert_eq!(e.run(x), f.run(x));
    }
}

#[test]
fn a_rotary_speaker_swirls_slow_then_fast() {
    // How many times a second the level of a steady hiss swells, on one
    // side: up through a third of the way from its least to its most,
    // then on through two thirds.
    let swells = |y: &[f32]| {
        let levels: Vec<f32> = y.chunks(960).map(rms).collect();
        let (least, most) = levels
            .iter()
            .fold((f32::MAX, 0.0f32), |(l, m), v| (l.min(*v), m.max(*v)));
        let (mut low, mut count) = (false, 0);
        for level in levels {
            if level < least + (most - least) / 3.0 {
                low = true;
            } else if low && level > most - (most - least) / 3.0 {
                (low, count) = (false, count + 1);
            }
        }
        count as f32 / (y.len() as f32 / RATE)
    };
    // The top of the band goes to the horn alone.
    let mut noise = White::new(12);
    let mut hp = Biquad::highpass(RATE, 3000.0, 0.7);
    let x = take(8 * 48_000, || hp.run(noise.sample()));
    let mut rotary = Rotary::new(RATE);
    let (l, r): (Vec<f32>, Vec<f32>) = x[..4 * 48_000].iter().map(|v| rotary.run(*v)).unzip();
    assert_finite(&l);
    assert!(l != r && rms(&l) > 0.2 && peak(&l) < 3.0 && peak(&r) < 3.0);
    // Chorale: the horn turns under once a second.
    let slow = swells(&l);
    assert!(
        (0.6..=1.0).contains(&slow),
        "{slow} swells a second on chorale"
    );
    // Tremolo: it takes about a second to spin up to nearly 7 a second.
    rotary.fast = true;
    let (l, _): (Vec<f32>, Vec<f32>) = x[4 * 48_000..].iter().map(|v| rotary.run(*v)).unzip();
    let (spinning_up, fast) = (swells(&l[..48_000]), swells(&l[2 * 48_000..]));
    assert!(
        spinning_up > slow && spinning_up < fast,
        "{spinning_up} while spinning up"
    );
    assert!(
        (6.0..=7.4).contains(&fast),
        "{fast} swells a second on tremolo"
    );
    // Pitch swirls too (Doppler): a tone comes out smeared around its pitch.
    let mut rotary = Rotary::new(RATE);
    rotary.fast = true;
    let y: Vec<f32> = sine(RATE, 3000.0, 3 * 48_000)
        .iter()
        .map(|v| rotary.run(*v).0)
        .collect();
    assert!(tone(&y[2 * 48_000..], RATE, 3000.0) < 0.8 * rms(&y[2 * 48_000..]) * 2f32.sqrt());
}

#[test]
fn tape_with_every_knob_at_zero_is_only_its_delay() {
    for rate in RATES {
        let mut tape = Tape::new(rate, 1);
        (tape.wow, tape.flutter, tape.hiss, tape.drive, tape.age) = (0.0, 0.0, 0.0, 0.0, 0.0);
        let late = tape.latency();
        assert!(
            (late as f32 / rate - 0.0025).abs() < 0.0002,
            "{late} samples at {rate}"
        );
        let x = sine(rate, 200.0, 9600);
        let y: Vec<f32> = x.iter().map(|v| tape.run(0.5 * v)).collect();
        for i in 1000..9600 {
            assert!(
                (y[i] - 0.5 * x[i - late]).abs() < 0.01,
                "sample {i} at {rate}"
            );
        }
        // No signal, no hiss: nothing.
        let mut tape = Tape::new(rate, 1);
        (tape.wow, tape.flutter, tape.hiss) = (1.0, 1.0, 0.0);
        assert!(take(5000, || tape.run(0.0)).iter().all(|v| *v == 0.0));
    }
}

#[test]
fn each_tape_knob_does_its_one_thing() {
    let off = |seed: u32| {
        let mut tape = Tape::new(RATE, seed);
        (tape.wow, tape.flutter, tape.hiss, tape.drive, tape.age) = (0.0, 0.0, 0.0, 0.0, 0.0);
        tape
    };
    let through =
        |mut tape: Tape, x: &[f32]| -> Vec<f32> { x.iter().map(|v| tape.run(*v)).collect() };
    // Hiss: noise under the signal, up to about -30 dB, there with no signal.
    let mut tape = off(1);
    tape.hiss = 1.0;
    let hiss = through(tape.clone(), &[0.0; 48_000]);
    assert!(
        rms(&hiss) > 0.001 && peak(&hiss) < 0.0632,
        "hiss at {} rms, {} peak",
        rms(&hiss),
        peak(&hiss)
    );
    // The same seed is the same tape; another hisses otherwise.
    assert_eq!(through(tape, &[0.0; 48_000]), hiss);
    // (Seed 2's hiss would be seed 1's: see the noise test.)
    let mut other = off(3);
    other.hiss = 1.0;
    assert!(through(other, &[0.0; 48_000]) != hiss);
    // Drive: unity for quiet signals, loud ones squash.
    let mut tape = off(1);
    tape.drive = 1.0;
    let tone_at = |tape: &Tape, level: f32| {
        let x: Vec<f32> = sine(RATE, 200.0, 9600).iter().map(|v| level * v).collect();
        peak(&through(tape.clone(), &x)[4800..]) / level
    };
    assert_near(tone_at(&tape, 0.001), 1.0, 1.02);
    assert!(tone_at(&tape, 1.0) < 0.21);
    assert_near(tone_at(&off(1), 1.0), 1.0, 1.02);
    // Age: the top end falls.
    let top = |age: f32| {
        let mut tape = off(1);
        tape.age = age;
        tone(
            &through(tape, &sine(RATE, 10_000.0, 9600))[4800..],
            RATE,
            10_000.0,
        )
    };
    assert!(top(0.0) > 0.8 && top(0.5) < top(0.0) && top(1.0) < 0.5 * top(0.0));
    // Wow: the pitch drifts up to ±12 cents, once every two seconds. Here
    // a quarter second where it is lowest, and one where it is highest.
    let mut tape = off(1);
    tape.wow = 1.0;
    let y = through(tape, &sine(RATE, 1000.0, 96_000));
    let (down, up) = (
        loudest(&y[..12_000], RATE, 980.0, 1020.0),
        loudest(&y[48_000..60_000], RATE, 980.0, 1020.0),
    );
    let cents = |f: f32| 1200.0 * (f / 1000.0).log2();
    assert!(
        (-13.0..=-9.0).contains(&cents(down)) && (9.0..=13.0).contains(&cents(up)),
        "{} and {} cents",
        cents(down),
        cents(up)
    );
    // Flutter: faster and far smaller.
    let mut tape = off(1);
    tape.flutter = 1.0;
    let y = through(tape, &sine(RATE, 1000.0, 48_000));
    assert_finite(&y);
    assert!(
        tone(&y[4800..], RATE, 1000.0) > 0.9 && y != through(off(1), &sine(RATE, 1000.0, 48_000))
    );
    // Knobs past 0..1 are the ends.
    let (mut over, mut full) = (off(3), off(3));
    (over.wow, over.flutter, over.hiss, over.drive, over.age) = (9.0, 9.0, 9.0, 9.0, 9.0);
    (full.wow, full.flutter, full.hiss, full.drive, full.age) = (1.0, 1.0, 1.0, 1.0, 1.0);
    let x = sine(RATE, 440.0, 20_000);
    assert_eq!(through(over, &x), through(full, &x));
    let mut under = off(3);
    (under.wow, under.flutter, under.hiss, under.drive, under.age) = (-9.0, -9.0, -9.0, -9.0, -9.0);
    assert_eq!(through(under, &x), through(off(3), &x));
}

#[test]
fn a_cassette_colours_from_none_to_all() {
    let x = sine(RATE, 300.0, 4800);
    // None, by default and when set to none: the sound itself.
    let mut cassette = Cassette::default();
    assert_eq!(cassette.amount(), 0.0);
    for amount in [0.0, -4.0, f32::NAN] {
        cassette.set(RATE, amount);
        assert_eq!(cassette.amount(), 0.0);
        assert!(
            x.iter()
                .all(|v| cassette.run(*v, -0.5 * v) == (*v, -0.5 * v))
        );
    }
    cassette.set(RATE, 4.0);
    assert_eq!(cassette.amount(), 1.0);
    // An old cassette: the top falls, loud parts squash, quiet parts warm.
    let through = |amount: f32, freq: f32, level: f32| {
        let mut cassette = Cassette::default();
        cassette.set(RATE, amount);
        let (l, r): (Vec<f32>, Vec<f32>) = sine(RATE, freq, 9600)
            .iter()
            .map(|v| cassette.run(level * v, level * v))
            .unzip();
        assert_eq!(l, r);
        tone(&l[4800..], RATE, freq) / level
    };
    assert!(through(1.0, 10_000.0, 0.01) < 0.4 * through(1.0, 300.0, 0.01));
    assert!(through(0.3, 10_000.0, 0.01) > through(1.0, 10_000.0, 0.01));
    assert!(through(1.0, 300.0, 1.0) < 0.5 * through(1.0, 300.0, 0.01));
    assert!(through(1.0, 300.0, 0.01) > 1.0);
    // The sides are apart: one silent side stays silent.
    cassette.set(RATE, 0.7);
    assert!(x.iter().all(|v| cassette.run(*v, 0.0).1 == 0.0));
}

#[test]
fn a_crusher_rounds_and_holds() {
    let mut noise = White::new(11);
    let x = take(10_000, || noise.sample());
    // All its bits at the full rate: the sound itself, to a 24-bit step.
    let mut crusher = Crusher::new(RATE, 24.0, RATE);
    assert!(x.iter().all(|v| (crusher.run(*v) - v).abs() < 2e-7));
    // `bits` bits: every sample on one of that many levels' steps.
    for bits in [1.0, 2.0, 4.0, 8.5] {
        let mut crusher = Crusher::new(RATE, bits, RATE);
        let steps = 2f32.powf(bits - 1.0);
        for v in &x {
            let y = crusher.run(*v);
            assert!(
                (y * steps - (y * steps).round()).abs() < 1e-3
                    && (y - v).abs() <= 0.5 / steps + 1e-6
            );
        }
    }
    // Held at a quarter of the rate: each sample four times.
    let mut crusher = Crusher::new(RATE, 16.0, RATE / 4.0);
    let y: Vec<f32> = x.iter().map(|v| crusher.run(*v)).collect();
    let (y, x) = (&y[3..], &x[3..]);
    assert!(y.chunks(4).all(|c| c.iter().all(|v| *v == c[0])));
    assert!(
        y.chunks(4)
            .zip(x.chunks(4))
            .all(|(c, v)| (c[0] - v[0]).abs() < 1e-4)
    );
    // Knobs past their ranges are the ends; a rate or hold that is no
    // number still gives a working crusher, never a stuck one.
    let same = |mut a: Crusher, mut b: Crusher| x.iter().all(|v| a.run(*v) == b.run(*v));
    assert!(same(
        Crusher::new(RATE, 0.0, RATE),
        Crusher::new(RATE, 1.0, RATE)
    ));
    assert!(same(
        Crusher::new(RATE, 99.0, RATE),
        Crusher::new(RATE, 24.0, RATE)
    ));
    assert!(same(
        Crusher::new(RATE, 8.0, 1e9),
        Crusher::new(RATE, 8.0, RATE)
    ));
    for (rate, hold) in [
        (f32::NAN, 8000.0),
        (RATE, f32::NAN),
        (f32::NAN, f32::NAN),
        (0.0, 0.0),
        (-1.0, f32::INFINITY),
    ] {
        let mut crusher = Crusher::new(rate, 16.0, hold);
        // (A hold that is no number is the slowest, 1 Hz.)
        let y: Vec<f32> = x
            .iter()
            .cycle()
            .take(100_000)
            .map(|v| crusher.run(*v))
            .collect();
        assert_finite(&y);
        let changes = y.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(changes > 1, "rate {rate}, hold {hold}: stuck");
    }
}

#[test]
fn depth_and_feedback_are_what_make_the_sweeping_effects_sweep() {
    let click = |i: usize| if i == 0 { 1.0 } else { 0.0 };
    // A chorus with no depth is one fixed echo, 16 ms late: a click comes
    // back as a click, where one with depth smears it over its voices.
    let echoes = |depth: f32| {
        let mut chorus = Chorus::<3>::new(RATE, 0.8, depth);
        chorus.mix = 1.0;
        let y: Vec<f32> = (0..2400).map(|i| chorus.run(click(i)).0).collect();
        y.iter()
            .enumerate()
            .filter(|(_, v)| v.abs() > 1e-4)
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    let (fixed, swept) = (echoes(0.0), echoes(1.0));
    assert!(
        !fixed.is_empty() && fixed.iter().all(|i| i.abs_diff(768) <= 2),
        "{fixed:?}"
    );
    assert!(swept.iter().any(|i| i.abs_diff(768) > 48));
    // A flanger's feedback: with none a click comes back once, with a lot
    // it comes back again and again, each time fainter.
    let returns = |feedback: f32| {
        let mut flanger = Flanger::new(RATE, 0.0, 5.0);
        (flanger.mix, flanger.feedback) = (1.0, feedback);
        let y: Vec<f32> = (0..2400).map(|i| flanger.run(click(i))).collect();
        y.iter().filter(|v| v.abs() > 0.05).count()
    };
    assert!(
        (1..=4).contains(&returns(0.0)) && returns(0.9) > 3 * returns(0.0),
        "{} and {}",
        returns(0.0),
        returns(0.9)
    );
    // A phaser's feedback deepens what it does to a steady hiss: the wet
    // side alone is level; fed back, it has peaks, so it is louder.
    let mut noise = White::new(13);
    let x = take(48_000, || noise.sample());
    let wet = |feedback: f32| {
        let mut phaser = Phaser::<6>::new(RATE, 0.5, 300.0, 3000.0);
        (phaser.mix, phaser.feedback) = (1.0, feedback);
        rms(&x.iter().map(|v| phaser.run(*v)).collect::<Vec<_>>())
    };
    assert_near(wet(0.0), rms(&x), 1.02);
    assert!(wet(0.9) > 1.3 * wet(0.0), "{} and {}", wet(0.9), wet(0.0));
}
