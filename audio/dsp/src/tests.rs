//! What the blocks promise, checked: the README's three promises for every
//! block (any sample rate, no allocation while processing, the same sound
//! for the same seed) and each block's own (its doc comment). Sounds are
//! measured (level, pitch, ring time, what a filter passes), never compared
//! with a recording.

mod basics;
mod drums;
mod dynamics;
mod effects;
mod env;
mod filters;
mod guitar;
mod instruments;
mod resonators;
mod sampling;
mod voices;

use crate::White;
use std::f64::consts::TAU;

pub const RATE: f32 = 48_000.0;
/// The rates the README names.
pub const RATES: [f32; 3] = [44_100.0, 48_000.0, 96_000.0];

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

pub fn mean(x: &[f32]) -> f32 {
    (x.iter().map(|v| f64::from(*v)).sum::<f64>() / x.len().max(1) as f64) as f32
}

/// The amplitude of the sine at `freq` Hz in `x` (Goertzel's sum: one
/// multiply a sample).
pub fn tone(x: &[f32], rate: f32, freq: f32) -> f32 {
    let turn = 2.0 * (TAU * f64::from(freq) / f64::from(rate)).cos();
    let (mut a, mut b) = (0.0, 0.0);
    for v in x {
        (a, b) = (f64::from(*v) + turn * a - b, a);
    }
    (2.0 * (a * a + b * b - turn * a * b).max(0.0).sqrt() / x.len().max(1) as f64) as f32
}

/// The frequency between `low` and `high` Hz at which `x` is loudest: a
/// sweep fine enough not to step over the peak, then twice closer.
pub fn loudest(x: &[f32], rate: f32, low: f32, high: f32) -> f32 {
    let seconds = x.len() as f32 / rate;
    let steps = (((high - low) * seconds * 3.0) as usize).clamp(8, 300);
    let (mut low, mut high, mut steps) = (low, high, steps);
    let mut best = low;
    for _ in 0..3 {
        let step = (high - low) / steps as f32;
        best = (0..=steps)
            .map(|i| low + step * i as f32)
            .map(|f| (f, tone(x, rate, f)))
            .fold(
                (low, 0.0),
                |best, now| if now.1 > best.1 { now } else { best },
            )
            .0;
        (low, high, steps) = (best - step, best + step, 10);
    }
    best
}

pub fn sine(rate: f32, freq: f32, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| (TAU * f64::from(freq) * i as f64 / f64::from(rate)).sin() as f32)
        .collect()
}

/// `n` samples of whatever `f` gives.
pub fn take(n: usize, f: impl FnMut() -> f32) -> Vec<f32> {
    std::iter::repeat_with(f).take(n).collect()
}

/// `n` stereo samples of whatever `f` gives, as (left, right).
pub fn take2(n: usize, f: impl FnMut() -> (f32, f32)) -> (Vec<f32>, Vec<f32>) {
    std::iter::repeat_with(f).take(n).unzip()
}

#[track_caller]
pub fn assert_finite(x: &[f32]) {
    if let Some(i) = x.iter().position(|v| !v.is_finite()) {
        panic!("sample {i} is {}", x[i]);
    }
}

/// `a` is within `by` times of `b`, either way.
#[track_caller]
pub fn assert_near(a: f32, b: f32, by: f32) {
    assert!(
        a.is_finite() && a <= b * by && a >= b / by,
        "{a} is not within {by} times of {b}"
    );
}

/// The numbers a property is tried on: the crate's own seeded noise.
pub struct Rand(White);

impl Rand {
    pub fn new(seed: u32) -> Rand {
        Rand(White::new(seed))
    }

    /// Uniform in `low..high`.
    pub fn in_(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * 0.5 * (self.0.sample() + 1.0)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.in_(0.0, n as f32) as usize).min(n.saturating_sub(1))
    }

    /// A number a careless caller might pass: mostly in `low..high`, now
    /// and then far outside it, zero, infinite or not a number.
    pub fn wild(&mut self, low: f32, high: f32) -> f32 {
        match self.below(12) {
            0 => f32::NAN,
            1 => f32::INFINITY,
            2 => f32::NEG_INFINITY,
            3 => 0.0,
            4 => -self.in_(low, high).abs() * 1e6,
            5 => self.in_(low, high).abs() * 1e6,
            _ => self.in_(low, high),
        }
    }
}

/// The README's second promise: a block allocates when it is built, never
/// while it processes. Every block is built here, then run with the
/// allocator refusing.
#[test]
fn no_block_allocates_while_it_processes() {
    use crate::*;
    let r = RATE;
    let mut noise = White::new(1);
    let buf: Vec<f32> = take(4096, || noise.sample());
    let mut osc = Osc::new(r, Wave::Saw);
    let table = Wavetable::from_harmonics(&[1.0, 0.5, 0.25]);
    let (mut pink, mut brown) = (Pink::new(2), Brown::new(r, 3));
    let (mut adsr, mut decay) = (
        Adsr::new(r, 0.001, 0.01, 0.5, 0.01).exponential(),
        Decay::new(r),
    );
    let mut seg = Segments::new(r, 0.0, [(1.0, 0.001), (0.0, 0.002)]);
    let (mut biquad, mut pole, mut svf) = (
        Biquad::lowpass(r, 900.0, 1.0),
        OnePole::new(r, 500.0),
        Svf::new(r, 700.0, 2.0),
    );
    let (mut comb, mut allpass, mut echo) = (
        Comb::new(600, 480.0, 0.7, 0.2),
        Allpass::new(300, 211.0, 0.6),
        PingPong::new(r),
    );
    let (mut reverb, mut plate, mut spring) = (Reverb::new(r), Plate::new(r), Spring::new(r));
    let mut formant = Formant::new(r, 1.5);
    let (mut chorus, mut flanger) = (Chorus::<3>::new(r, 0.8, 0.5), Flanger::new(r, 0.3, 5.0));
    let (mut phaser, mut rotary) = (Phaser::<4>::new(r, 0.5, 300.0, 3000.0), Rotary::new(r));
    let (mut tape, mut cassette, mut crusher) = (
        Tape::new(r, 4),
        Cassette::default(),
        Crusher::new(r, 8.0, 8000.0),
    );
    let mut voices = Voices::<4>::new(Steal::Quietest);
    let (mut amp, mut cab) = (Amp::new(r), Cab::new(r));
    let mut guitar = Guitar::new(
        r,
        GuitarPatch {
            octave: 0.5,
            tremolo: 12.0,
            vibrato: (5.0, 0.3),
            glide: 0.05,
            ..GuitarPatch::RHYTHM
        },
        40.0,
        5,
    );
    let mut master = Master::new(r, MasterSettings::BAND);
    let (mut kick, mut snare, mut hat) = (Kick::new(r, 6), Snare::new(r, 7), Cymbal::hat(r, 8));
    let (mut slicer, mut stretch) = (Slicer::new(r), Stretch::new(r, 0.03));
    let (mut harpsichord, mut organ) = (Harpsichord::new(r, 9), Organ::new(r, 10));
    let (mut choir, mut pad) = (Choir::<4>::new(r, 11), Pad::new(r));
    let mut string = KsString::new(r, 40.0, 110.0, 2.0, 0.7, 12);
    let mut modal = Modal::<7>::tuned(r, 440.0, &partials::BELL);
    let mut fm = FmPair::new(r, 2.0);
    let mut grains = Granular::<8>::new(r, 13);
    let mut over = Oversampler::default();
    let mut clock = Clock::new(r, 140.0, 4);
    let mut smoother = Smoother::new(r, 0.01, 0.0);
    let mut sum = 0.0;
    // The guard here only counts (the workspace builds it to warn, not to
    // abort), so the count is what is asserted. First that it does count
    // (in this one test, so nothing else moves the count meanwhile).
    let before = assert_no_alloc::violation_count();
    let boxed = assert_no_alloc::assert_no_alloc(|| Box::new(1.0f32));
    assert!(assert_no_alloc::violation_count() > before && *boxed == 1.0);
    let before = assert_no_alloc::violation_count();
    assert_no_alloc::assert_no_alloc(|| {
        adsr.gate(true);
        seg.trigger();
        decay.hit(1.0, 0.1);
        cassette.set(r, 0.7);
        kick.hit(1.0);
        snare.hit(0.8);
        hat.hit(0.9);
        slicer.play(100, 3000, -1.5, 1.0);
        harpsichord.note_on(60.0, 0.8);
        organ.note_on(48.0);
        choir.note_on(55.0);
        pad.note_on(43.0);
        string.pick(1.0, 0.2, 0.8);
        modal.strike(1.0);
        for i in 0..6000u32 {
            if i % 1500 == 0 {
                let key = i / 1500;
                voices.note_on(key);
                voices.set_level(0, 0.5);
                voices.note_off(key.saturating_sub(1));
                guitar.note(82.4 * (1.0 + key as f32), 0.9, 4000, key % 2 == 1);
                guitar.set_heavy(1.0 + key as f32);
                amp.gain = 0.2 * key as f32;
                amp.set();
                cab.mic = 0.2 * key as f32;
                cab.set();
                master.set(MasterSettings {
                    shelf_db: key as f32,
                    ..MasterSettings::BAND
                });
                reverb.decay(1.0 + key as f32);
                string.tune(110.0 + key as f32, 1.0);
                string.damp(0.5);
                modal.bend(1.01);
                modal.damp(1.0);
                formant.set(key as f32, 1.1);
                stretch.seek(100);
            }
            let x = osc.next(220.0) * 0.5;
            let (t, dt) = osc.advance(1.0);
            sum += table.at(t, dt) + pink.sample() + brown.sample();
            sum += adsr.sample() + decay.sample() + seg.sample();
            sum += biquad.run(x) + pole.lp(x) + svf.tick(r, 700.0 + i as f32, 2.0, x).band;
            sum += comb.run(x) + allpass.run(x) + echo.run(x).0;
            sum += reverb.run(x).0 + plate.run(x).1 + spring.run(x).0 + formant.run(x);
            sum += chorus.run(x).0 + flanger.run(x) + phaser.run(x) + rotary.run(x).1;
            sum += tape.run(x) + cassette.run(x, -x).0 + crusher.run(x);
            sum += cab.run(amp.run(x)) + guitar.run().0 + master.run(x, x).1;
            sum += kick.run() + snare.run() + hat.run();
            sum += slicer.run(&buf) + stretch.run(&buf) + grains.run(&buf).0;
            sum += harpsichord.run() + organ.run() + choir.run() + pad.run();
            sum += string.run(0.0) + modal.run(0.0) + fm.next(220.0, 0.5);
            sum += over.run(x, soft) + smoother.next(x);
            sum += clock.tick().map_or(0.0, |step| step as f32);
        }
    });
    assert_eq!(
        assert_no_alloc::violation_count(),
        before,
        "a block allocated while it processed"
    );
    assert!(sum.is_finite());
}
