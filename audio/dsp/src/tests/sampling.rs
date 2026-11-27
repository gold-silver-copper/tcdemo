//! Playing from a buffer: grains, slices, stretching and finding the hits.

use super::*;
use crate::*;

#[test]
fn onsets_finds_the_hits_in_a_loop() {
    // Frames are 256 samples. Three loud hits at frames 0, 40 and 160; a
    // quiet bed of sound from frame 80; and at frame 120 the bed gets a
    // little more than twice as strong.
    let level = |i: usize| match i / 256 {
        0..4 | 40..44 | 160..164 => 0.9,
        4..40 | 44..80 => 0.0,
        80..120 => 0.1,
        _ => 0.15,
    };
    let buf: Vec<f32> = (0..48_000)
        .map(|i| if i % 2 == 0 { level(i) } else { -level(i) })
        .collect();
    let near = |found: &[usize], frame: usize| found.iter().any(|f| f.abs_diff(frame * 256) <= 256);
    // The first hit is always the start; every sound that starts is found
    // within a frame of where it starts; a small swell is not a hit.
    let found = onsets(&buf, RATE, 0.5, 0.05);
    assert_eq!(found, [0, 40 * 256, 80 * 256, 160 * 256]);
    // More sensitive, the swell is one too; past 0..1 is the end of the range.
    let keen = onsets(&buf, RATE, 1.0, 0.05);
    assert!(
        keen.len() == 5 && near(&keen, 120) && near(&keen, 160),
        "{keen:?}"
    );
    assert_eq!(onsets(&buf, RATE, 9.0, 0.05), keen);
    assert_eq!(onsets(&buf, RATE, 0.0, 0.05), found);
    assert_eq!(onsets(&buf, RATE, -9.0, 0.05), found);
    // Hits closer than the gap count as one.
    assert_eq!(onsets(&buf, RATE, 0.5, 0.25), [0, 80 * 256, 160 * 256]);
    // Nothing to find: the start alone, whatever the buffer.
    for quiet in [&[][..], &[0.5][..], &[0.0; 5000][..], &[0.3; 5000][..]] {
        assert_eq!(onsets(quiet, RATE, 1.0, 0.0), [0]);
    }
    // Any gap, any rate: ascending, inside the buffer, never a panic.
    let mut rand = Rand::new(22);
    for _ in 0..50 {
        let found = onsets(
            &buf,
            rand.wild(8000.0, 96_000.0),
            rand.wild(0.0, 1.0),
            rand.wild(0.0, 0.5),
        );
        assert!(
            found[0] == 0
                && found.windows(2).all(|w| w[1] > w[0])
                && found[found.len() - 1] < buf.len()
        );
    }
}

#[test]
fn a_slicer_plays_its_slice_and_no_more() {
    let buf: Vec<f32> = (0..10_000).map(|i| i as f32).collect();
    let mut slicer = Slicer::new(RATE);
    assert!(slicer.done() && slicer.run(&buf) == 0.0);
    // Forwards at speed 1: the slice's samples, faded 2 ms at each edge
    // so a chop never clicks, then done.
    slicer.play(1000, 3000, 1.0, 0.5);
    assert!(!slicer.done() && slicer.position() == 1000.0 && slicer.speed() == 1.0);
    let y = take(2000, || slicer.run(&buf));
    assert!(!slicer.done());
    assert_eq!(y[0], 0.0);
    for (i, v) in y.iter().enumerate() {
        let edge = (i.min(2000 - i) as f32 / 96.0).min(1.0);
        let full = 0.5 * (1000 + i) as f32;
        assert!((v - full * edge).abs() < 1e-3 * full, "sample {i}: {v}");
    }
    assert!(slicer.run(&buf) == 0.0 && slicer.done() && slicer.run(&buf) == 0.0);
    // No fade for a player that fades itself; a fade that is no number is
    // not taken, and one under nothing is none.
    slicer.set_fade(0.0);
    slicer.set_fade(f32::NAN);
    slicer.play(1000, 3000, 1.0, 1.0);
    assert_eq!(take(2000, || slicer.run(&buf)), buf[1000..3000]);
    slicer.set_fade(-1.0);
    // Backwards: from the slice's last sample to its first. The ends may
    // be given either way round.
    for (start, end) in [(1000, 3000), (3000, 1000)] {
        slicer.play(start, end, -1.0, 1.0);
        let y = take(2000, || slicer.run(&buf));
        assert!(y.iter().enumerate().all(|(i, v)| *v == (2999 - i) as f32));
        assert!(slicer.run(&buf) == 0.0 && slicer.done());
    }
    // Twice as fast is half as long; between samples it reads between them.
    slicer.play(1000, 3000, 2.0, 1.0);
    take(1000, || slicer.run(&buf));
    assert!(!slicer.done() && slicer.run(&buf) == 0.0 && slicer.done());
    slicer.play(1000, 3000, 0.25, 1.0);
    assert_eq!(
        take(4, || slicer.run(&buf)),
        [1000.0, 1000.25, 1000.5, 1000.75]
    );
    // The speed can change as it plays (a record slowing to a stop).
    slicer.set_speed(3.0);
    slicer.set_speed(f32::NAN);
    assert_eq!(slicer.speed(), 3.0);
    assert_eq!(take(2, || slicer.run(&buf)), [1001.0, 1004.0]);
    // Cut, it is done at once.
    slicer.stop();
    assert!(slicer.done() && slicer.run(&buf) == 0.0);
    // An empty slice plays nothing; a speed that is no number is 1.
    slicer.play(500, 500, 1.0, 1.0);
    assert!(slicer.done());
    slicer.play(500, 600, f32::NAN, 1.0);
    assert_eq!(slicer.speed(), 1.0);
    // A slice past the buffer's end reads silence there, never a panic.
    slicer.play(9990, 20_000, 1.0, 1.0);
    let y = take(200, || slicer.run(&buf));
    assert!(y[9] == 9999.0 && y[10..].iter().all(|v| *v == 0.0));
    slicer.play(0, usize::MAX, -1e30, 1.0);
    assert_finite(&take(10, || slicer.run(&buf)));
}

#[test]
fn a_slicer_goes_on_from_the_same_place_when_its_buffer_is_swapped() {
    // The same music twice as long: the slice and the place in it scale.
    let buf: Vec<f32> = (0..10_000).map(|i| i as f32).collect();
    let mut slicer = Slicer::new(RATE);
    slicer.set_fade(0.0);
    slicer.play(1000, 3000, 1.0, 1.0);
    take(500, || slicer.run(&buf));
    slicer.rescale(2.0);
    assert_eq!(slicer.position(), 3000.0);
    take(3000, || slicer.run(&buf));
    assert!(!slicer.done() && slicer.run(&buf) == 0.0 && slicer.done());
    // A scale that is nothing, less, or no number is not taken.
    slicer.play(1000, 3000, 1.0, 1.0);
    for k in [0.0, -2.0, f64::NAN, f64::INFINITY] {
        slicer.rescale(k);
        assert_eq!(slicer.position(), 1000.0);
    }
}

#[test]
fn stretching_changes_the_tempo_or_the_pitch_alone() {
    for rate in RATES {
        // A steady level stays steady: the two grains always sum to it,
        // from the first sample.
        let mut stretch = Stretch::new(rate, 0.03);
        let level = [0.7; 5000];
        assert!(
            take(20_000, || stretch.run(&level))
                .iter()
                .all(|v| (v - 0.7).abs() < 1e-3)
        );
        // A tone, one second long.
        let buf = sine(rate, 400.0, rate as usize);
        let hear = |speed: f32, pitch: f32| {
            let mut stretch = Stretch::new(rate, 0.03);
            (stretch.speed, stretch.pitch) = (speed, pitch);
            let y = take(rate as usize / 5, || stretch.run(&buf));
            (y, stretch.position())
        };
        // As it is: the tone, and a fifth of a second played is a fifth of the
        // way through.
        let (y, at) = hear(1.0, 1.0);
        assert!((loudest(&y, rate, 200.0, 1000.0) - 400.0).abs() < 3.0);
        assert!((at - f64::from(rate) / 5.0).abs() < 1.0);
        assert_near(rms(&y), 0.5f32.sqrt(), 1.1);
        // Half tempo: half as far through, at the same pitch.
        let (y, at) = hear(0.5, 1.0);
        assert!((loudest(&y, rate, 200.0, 1000.0) - 400.0).abs() < 6.0);
        assert!((at - f64::from(rate) / 10.0).abs() < 1.0);
        // An octave up: the same place, twice the pitch.
        let (y, at) = hear(1.0, 2.0);
        assert!((loudest(&y, rate, 200.0, 1000.0) - 800.0).abs() < 6.0);
        assert!((at - f64::from(rate) / 5.0).abs() < 1.0);
    }
    // The buffer loops, backwards too; a seek jumps; less than two samples
    // of buffer is silence.
    let buf = sine(RATE, 300.0, 4800);
    let mut stretch = Stretch::new(RATE, 0.0);
    for speed in [1.0, -1.0, 1e9, -1e9] {
        stretch.speed = speed;
        stretch.pitch = -speed;
        for _ in 0..20_000 {
            assert!(stretch.run(&buf).abs() <= 2.0);
            assert!((0.0..4800.0).contains(&stretch.position()));
        }
    }
    stretch.seek(1234);
    assert_eq!(stretch.position(), 1234.0);
    assert!(stretch.run(&[]) == 0.0 && stretch.run(&[1.0]) == 0.0);
    assert_eq!(stretch.position(), 1234.0);
}

#[test]
fn grains_play_from_around_their_position() {
    // A buffer whose samples say where they are: 0 at its start, 1 at its end.
    let buf: Vec<f32> = (0..48_000).map(|i| i as f32 / 48_000.0).collect();
    let mut grains = Granular::<8>::new(RATE, 1);
    (
        grains.position,
        grains.spread,
        grains.width,
        grains.density,
        grains.length,
    ) = (0.5, 0.0, 0.0, 10.0, 0.05);
    let (l, r) = take2(48_000, || grains.run(&buf));
    // No width: every grain in the middle, at equal power.
    assert_eq!(l, r);
    // Each grain is a window over the buffer at the position: silent at
    // its edges, the buffer's value (here 0.525, half a grain on from the
    // position, through the pan) at its peak.
    assert_near(peak(&l), 0.525 * 0.5f32.sqrt(), 1.02);
    assert_eq!(l[0], 0.0);
    let quiet = l.iter().filter(|v| v.abs() < 0.01).count();
    assert!(
        quiet > 5000 && quiet < 43_000,
        "{quiet} quiet samples of 48000"
    );
    // Spread: grains start anywhere within it, so the levels vary; width:
    // they sit apart, so the sides differ.
    (grains.spread, grains.width) = (0.8, 1.0);
    let (l, r) = take2(96_000, || grains.run(&buf));
    assert!(l != r && peak(&l) > 0.6 && peak(&r) > 0.6);
    // Denser and longer grains overlap, up to the most it can hold.
    let mut few = Granular::<2>::new(RATE, 1);
    (few.density, few.length, few.width, few.position, few.spread) = (500.0, 0.5, 0.0, 0.5, 0.0);
    let (l, _) = take2(48_000, || few.run(&buf));
    // One grain peaks at 0.75 of full scale here (half a grain on), through
    // the pan; two at once at up to twice full scale.
    assert!(
        peak(&l) > 1.3 * 0.75 * 0.5f32.sqrt() && peak(&l) <= 2.0 * 0.5f32.sqrt() * 1.01,
        "{}",
        peak(&l)
    );
}

#[test]
fn grains_repeat_for_a_seed_and_take_any_buffer_and_knobs() {
    let mut noise = White::new(2);
    let buf = take(3000, || noise.sample());
    let run = |seed: u32| {
        let mut grains = Granular::<6>::new(RATE, seed);
        take2(20_000, || grains.run(&buf))
    };
    assert_eq!(run(3), run(3));
    assert!(run(3) != run(4));
    // Pitch: an octave up reads twice as fast; backwards reads backwards.
    let tone_buf = sine(RATE, 400.0, 48_000);
    let pitched = |pitch: f32| {
        let mut grains = Granular::<6>::new(RATE, 5);
        (grains.pitch, grains.length, grains.density) = (pitch, 0.2, 30.0);
        loudest(
            &take2(14_400, || grains.run(&tone_buf)).0,
            RATE,
            100.0,
            1000.0,
        )
    };
    assert!(
        (pitched(1.0) - 400.0).abs() < 5.0
            && (pitched(2.0) - 800.0).abs() < 10.0
            && (pitched(-0.5) - 200.0).abs() < 5.0
    );
    // Too little buffer is silence; no grains at all is silence.
    let mut grains = Granular::<6>::new(RATE, 6);
    assert!(grains.run(&[]) == (0.0, 0.0) && grains.run(&[1.0]) == (0.0, 0.0));
    let mut none = Granular::<0>::new(RATE, 6);
    assert!((0..5000).all(|_| none.run(&buf) == (0.0, 0.0)));
    // Whatever the knobs and the buffer's length, it is bounded by its
    // grains: at most N of them, each no louder than the buffer.
    let mut rand = Rand::new(23);
    for i in 0..100_000 {
        if i % 500 == 0 {
            grains.position = rand.in_(-2.0, 3.0);
            grains.spread = rand.in_(-2.0, 3.0);
            grains.length = rand.in_(-0.1, 0.3);
            grains.density = rand.in_(-100.0, 600.0);
            grains.pitch = rand.in_(-4.0, 4.0);
            grains.width = rand.in_(-2.0, 2.0);
        }
        let (l, r) = grains.run(&buf[..2 + i % 2998]);
        assert!(l.abs() <= 6.0 && r.abs() <= 6.0, "sample {i}: ({l}, {r})");
    }
}
