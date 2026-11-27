//! The master stage: what every mix goes through last so it sounds finished
//! and lands at one loudness.

use crate::dynamics::{Comp, Leveler, Limiter};
use crate::filter::{Biquad, OnePole};

/// How a [`Master`] is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MasterSettings {
    /// Rumble cut (Hz): below the lowest note anything plays.
    pub low_cut: f32,
    /// A low shelf at `shelf_hz` of `shelf_db` dB (weight, or less mud).
    pub shelf_hz: f32,
    pub shelf_db: f32,
    /// The glue compressor's threshold (linear peak) and ratio.
    pub glue: f32,
    pub ratio: f32,
    /// The loudness it rides to (RMS, linear), and how far it may ride
    /// either way (times).
    pub target: f32,
    pub range: f32,
    /// The limiter's ceiling (linear peak).
    pub ceiling: f32,
}

impl MasterSettings {
    /// A band mix at about -17 dB RMS (after the glue and the limiter) with
    /// peaks under -1 dB.
    pub const BAND: MasterSettings = MasterSettings {
        low_cut: 28.0,
        shelf_hz: 90.0,
        shelf_db: 0.0,
        glue: 0.3,
        ratio: 2.5,
        target: 0.165,
        range: 3.0,
        ceiling: 0.89,
    };
}

/// DC block, low cut, low shelf, a glue compressor, a slow loudness ride
/// and a look-ahead limiter, in that order, on a stereo mix.
#[derive(Clone, Debug)]
pub struct Master {
    rate: f32,
    dc: [OnePole; 2],
    low: [[Biquad; 2]; 2],
    glue: Comp,
    ride: Leveler,
    limiter: Limiter,
    settings: MasterSettings,
}

impl Master {
    pub fn new(rate: f32, settings: MasterSettings) -> Master {
        let mut m = Master {
            rate,
            dc: [OnePole::new(rate, 8.0); 2],
            low: [[Biquad::identity(); 2]; 2],
            glue: Comp::new(rate, settings.glue, settings.ratio, 0.012, 0.18),
            ride: Leveler::new(rate, 3.0, settings.target, settings.range),
            limiter: Limiter::new(rate, settings.ceiling, 0.003, 0.12),
            settings,
        };
        m.set(settings);
        m
    }

    /// New settings, keeping every filter's, the glue's and the ride's
    /// state: nothing jumps.
    pub fn set(&mut self, s: MasterSettings) {
        let r = self.rate;
        for [cut, shelf] in &mut self.low {
            cut.retune(Biquad::highpass(r, s.low_cut, 0.7));
            shelf.retune(Biquad::lowshelf(r, s.shelf_hz, 0.7, s.shelf_db));
        }
        self.glue.retune(Comp::new(r, s.glue, s.ratio, 0.012, 0.18));
        self.ride.target = s.target;
        self.ride.range = s.range;
        self.limiter.ceiling = s.ceiling;
        self.settings = s;
    }

    pub fn settings(&self) -> MasterSettings {
        self.settings
    }

    /// The samples of delay it adds (the limiter's look-ahead).
    pub fn latency(&self) -> usize {
        self.limiter.latency()
    }

    pub fn run(&mut self, l: f32, r: f32) -> (f32, f32) {
        let mut x = [l, r];
        for ((v, dc), [cut, shelf]) in x.iter_mut().zip(&mut self.dc).zip(&mut self.low) {
            *v = shelf.run(cut.run(dc.hp(*v)));
        }
        let [l, r] = x;
        let g = self.glue.gain(l.abs().max(r.abs()));
        let (l, r) = (l * g, r * g);
        let k = self.ride.gain(l, r);
        self.limiter.run(l * k, r * k)
    }
}
