//! A tape machine: wow and flutter, hiss, saturation and the high end it
//! loses.

use crate::delay::Line;
use crate::filter::{Biquad, OnePole};
use crate::noise::{Pink, White};
use crate::osc::sin_turns;
use crate::shape::soft;

/// Runs a signal through tape. Every knob is 0..1 (0 is off):
/// - `wow`: slow pitch drift (about 0.5 Hz), up to ±12 cents;
/// - `flutter`: fast, slightly irregular pitch wobble (about 7 Hz);
/// - `hiss`: pink noise under the signal, up to -30 dB;
/// - `drive`: soft saturation, louder parts squash and warm;
/// - `age`: the top end falls from 18 kHz toward 4 kHz.
#[derive(Clone, Debug)]
pub struct Tape {
    rate: f32,
    line: Line,
    wow_phase: f32,
    flutter_phase: f32,
    /// A slowly changing random part of the flutter.
    jitter: OnePole,
    /// Scales the filtered noise to about unit size.
    jitter_gain: f32,
    /// How far back the tape is read: just what wow and flutter need.
    base: f32,
    random: White,
    noise: Pink,
    hiss_tone: OnePole,
    top: OnePole,
    tuned_age: f32,
    pub wow: f32,
    pub flutter: f32,
    pub hiss: f32,
    pub drive: f32,
    pub age: f32,
}

impl Tape {
    pub fn new(rate: f32, seed: u32) -> Tape {
        Tape {
            rate,
            line: Line::new((rate * 0.006) as usize + 16),
            wow_phase: 0.0,
            flutter_phase: 0.0,
            jitter: OnePole::new(rate, 3.0),
            // A one-pole with coefficient a passes a/2 of white noise's
            // power; uniform noise's power is 1/3.
            jitter_gain: (6.0 / (1.0 - (-std::f32::consts::TAU * 3.0 / rate).exp())).sqrt(),
            base: rate * (0.0022 + 0.00025) + 4.0,
            random: White::new(seed),
            noise: Pink::new(seed.wrapping_add(1)),
            hiss_tone: OnePole::new(rate, 1500.0),
            top: OnePole::new(rate, 18_000.0),
            tuned_age: 0.0,
            wow: 0.3,
            flutter: 0.2,
            hiss: 0.1,
            drive: 0.3,
            age: 0.2,
        }
    }

    /// The samples of delay it adds (the tape is read this far back, the
    /// least wow and flutter need): delay other buses by as much to keep
    /// them in time.
    pub fn latency(&self) -> usize {
        // The sample just written is one back, not none.
        (self.base - 1.0).round() as usize
    }

    pub fn run(&mut self, x: f32) -> f32 {
        if self.age != self.tuned_age {
            let corner = 18_000.0 * (4_000.0f32 / 18_000.0).powf(self.age.clamp(0.0, 1.0));
            self.top.retune(self.rate, corner.min(self.rate * 0.45));
            self.tuned_age = self.age;
        }
        self.wow_phase = (self.wow_phase + 0.5 / self.rate).fract();
        self.flutter_phase = (self.flutter_phase + 7.0 / self.rate).fract();
        let jitter = self.jitter.lp(self.random.sample()) * self.jitter_gain;
        // Pitch moves as the read point moves: a ±12 cent drift at 0.5 Hz
        // is a delay swing of about rate × 0.0022 samples.
        let wow = self.wow.clamp(0.0, 1.0) * self.rate * 0.0022 * sin_turns(self.wow_phase);
        let flutter = self.flutter.clamp(0.0, 1.0)
            * self.rate
            * 0.000_08
            * (sin_turns(self.flutter_phase) + 0.5 * jitter);
        // Unity for quiet signals; loud ones squash.
        let shaped = if self.drive > 0.0 {
            let drive = 1.0 + 4.0 * self.drive.min(1.0);
            soft(x * drive) / drive
        } else {
            x
        };
        self.line.push(shaped);
        // Flutter's random part is about unit size; cap it so it stays in
        // the line.
        let cap = self.rate * 0.00025;
        let flutter = flutter.max(-cap).min(cap);
        let y = self.line.tap_cubic(self.base + wow + flutter);
        let hiss = self.hiss.clamp(0.0, 1.0) * 0.03 * self.hiss_tone.hp(self.noise.sample());
        self.top.lp(y) + hiss
    }
}

/// A cassette's colour on a stereo bus, from 0 (none) to 1 (an old
/// cassette): its top falls from 18 kHz toward 5 kHz, and loud parts warm
/// and squash. It has no wow, flutter or hiss ([`Tape`] has those).
#[derive(Clone, Copy, Debug)]
pub struct Cassette {
    amount: f32,
    top: [Biquad; 2],
}

impl Default for Cassette {
    fn default() -> Cassette {
        Cassette {
            amount: 0.0,
            top: [Biquad::identity(); 2],
        }
    }
}

impl Cassette {
    /// How much of it, 0..1.
    pub fn amount(&self) -> f32 {
        self.amount
    }

    /// Sets how much of it, 0..1. It allocates nothing.
    pub fn set(&mut self, rate: f32, amount: f32) {
        // An amount that is no number is none of it.
        self.amount = if amount.is_nan() {
            0.0
        } else {
            amount.clamp(0.0, 1.0)
        };
        let top = 18_000.0 * (1.0 - 0.72 * self.amount);
        self.top = if self.amount > 0.0 {
            [Biquad::lowpass(rate, top, 0.6); 2]
        } else {
            [Biquad::identity(); 2]
        };
    }

    pub fn run(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.amount <= 0.0 {
            return (l, r);
        }
        let drive = 1.0 + 2.5 * self.amount;
        let [tl, tr] = &mut self.top;
        (
            tl.run(soft(l * drive) / drive.sqrt()),
            tr.run(soft(r * drive) / drive.sqrt()),
        )
    }
}
