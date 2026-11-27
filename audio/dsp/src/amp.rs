//! Guitar amplifier and speaker cabinet.

use crate::delay::Line;
use crate::filter::{Biquad, OnePole};
use crate::oversample::{OVERSAMPLE, Oversampler};
use crate::shape::soft;

/// One asymmetric triode-like stage: biased into a soft curve, so it adds
/// even harmonics like a tube, with the bias's offset taken back out.
fn stage(x: f32, bias: f32) -> f32 {
    soft(x + bias) - soft(bias)
}

/// A high-gain guitar amp: a tight high-pass and mid push before the drive
/// (what a boost pedal does for metal), three cascaded asymmetric gain
/// stages run at four times the rate so they don't alias, a tone stack and
/// a softly clipping power stage. Feed it a string; follow it with a [`Cab`].
///
/// Knobs: `gain` 0..1 (clean to saturated), `tight` 0..1 (how much low end
/// is cut before the drive: high for djent and thall chugs), `bass`, `mid`,
/// `treble`, `presence` in dB (±12), and `level` (output gain). Call
/// [`Amp::set`] after changing them.
#[derive(Clone)]
pub struct Amp {
    rate: f32,
    pre_hp: Biquad,
    push: Biquad,
    over: Oversampler,
    couple: [OnePole; 3],
    smooth: [OnePole; 2],
    tone: [Biquad; 4],
    drive: f32,
    pub gain: f32,
    pub tight: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub presence: f32,
    pub level: f32,
}

impl Amp {
    /// A modern high-gain voicing: lots of gain, tight, mids slightly
    /// scooped.
    pub fn new(rate: f32) -> Amp {
        let high = rate * OVERSAMPLE as f32;
        let mut amp = Amp {
            rate,
            pre_hp: Biquad::identity(),
            push: Biquad::identity(),
            over: Oversampler::default(),
            couple: [OnePole::new(high, 15.0); 3],
            smooth: [OnePole::new(high, 9000.0); 2],
            tone: [Biquad::identity(); 4],
            drive: 1.0,
            gain: 0.8,
            tight: 0.6,
            bass: 2.0,
            mid: -2.0,
            treble: 2.0,
            presence: 3.0,
            level: 0.5,
        };
        amp.set();
        amp
    }

    /// Applies the knobs (keeping the filters' state: no click).
    pub fn set(&mut self) {
        let r = self.rate;
        let tight = self.tight.clamp(0.0, 1.0);
        self.pre_hp
            .retune(Biquad::highpass(r, 60.0 + 640.0 * tight * tight, 0.7));
        self.push
            .retune(Biquad::peak(r, 720.0, 0.8, 3.0 + 6.0 * tight));
        self.drive = 1.0 + 299.0 * self.gain.clamp(0.0, 1.0).powi(2);
        let db = |v: f32| v.clamp(-12.0, 12.0);
        let [bass, mid, treble, presence] = &mut self.tone;
        bass.retune(Biquad::lowshelf(r, 110.0, 0.7, db(self.bass)));
        mid.retune(Biquad::peak(r, 650.0, 0.7, db(self.mid)));
        treble.retune(Biquad::highshelf(r, 2500.0, 0.7, db(self.treble)));
        presence.retune(Biquad::peak(r, 4500.0, 1.0, db(self.presence)));
    }

    pub fn run(&mut self, x: f32) -> f32 {
        let x = self.push.run(self.pre_hp.run(x)) * self.drive;
        let Amp {
            over,
            couple: [c0, c1, c2],
            smooth: [s0, s1],
            ..
        } = self;
        let y = over.run(x, |v| {
            let a = c0.hp(stage(v, 0.2));
            let b = c1.hp(stage(s0.lp(a) * 4.0, -0.15));
            c2.hp(stage(s1.lp(b) * 2.5, 0.1))
        });
        let mut y = y;
        for t in &mut self.tone {
            y = t.run(y);
        }
        soft(y * 1.5) * self.level
    }
}

/// A speaker cabinet without an impulse response: a 4×12's response built
/// from filters (the low cut and box resonance, the cone's upper-mid peak
/// and break-up notch, the steep fall above 5 kHz) plus one short
/// reflection for the ripple a real cab's response has. `mic` 0..1 moves
/// the mic from the cone's edge (dark) to its centre (bright).
#[derive(Clone)]
pub struct Cab {
    rate: f32,
    filters: [Biquad; 7],
    reflect: Line,
    reflect_at: f32,
    pub mic: f32,
    /// How much of the cone's upper-mid peak it has: 1 all, 0 none, less
    /// a dip.
    pub cone: f32,
}

impl Cab {
    pub fn new(rate: f32) -> Cab {
        let mut cab = Cab {
            rate,
            filters: [Biquad::identity(); 7],
            reflect: Line::new((rate * 0.002) as usize + 8),
            reflect_at: rate * 0.000_45,
            mic: 0.5,
            cone: 1.0,
        };
        cab.set();
        cab
    }

    /// Applies `mic`.
    pub fn set(&mut self) {
        let r = self.rate;
        let mic = self.mic.clamp(0.0, 1.0);
        let top = 3800.0 * (2.2f32).powf(mic);
        let targets = [
            Biquad::highpass(r, 75.0, 0.8),
            Biquad::peak(r, 110.0, 1.4, 5.0),
            Biquad::peak(r, 420.0, 1.0, -3.0),
            Biquad::peak(r, 2300.0, 1.4, (3.0 + 3.0 * mic) * self.cone),
            Biquad::peak(r, 4200.0, 3.0, -7.0),
            Biquad::lowpass(r, top, 0.7),
            Biquad::lowpass(r, top * 1.1, 0.9),
        ];
        for (f, to) in self.filters.iter_mut().zip(targets) {
            f.retune(to);
        }
    }

    pub fn run(&mut self, x: f32) -> f32 {
        self.reflect.push(x);
        let mut y = x + 0.25 * self.reflect.tap(self.reflect_at);
        for f in &mut self.filters {
            y = f.run(y);
        }
        y
    }
}
