//! Drums: a punchy kick (and toms), a snare with real wires, and cymbals
//! and hats. Each is hit, then run until done.

use crate::filter::Biquad;
use crate::noise::White;
use crate::osc::{sin_turns, square};
use crate::shape::soft;

/// The per-sample multiplier that falls to 1/e in `seconds`.
fn fall(rate: f32, seconds: f32) -> f32 {
    (-1.0 / (seconds.max(1e-4) * rate)).exp()
}

/// A kick: a sine whose pitch drops fast from high above the note (the
/// punch), a short beater click, and a drive that thickens it. Tuned
/// 40–60 Hz it is a metal or 808 kick; at 80–200 Hz with less punch, a tom.
///
/// Knobs (read at each hit): `tune` Hz, `punch` 0..1 (pitch drop depth),
/// `decay` seconds (to -60 dB), `click` 0..1, `drive` 0..1.
#[derive(Clone)]
pub struct Kick {
    rate: f32,
    phase: f32,
    sweep: f32,
    sweep_fall: f32,
    env: f32,
    env_fall: f32,
    click_env: f32,
    click_fall: f32,
    click_tone: Biquad,
    noise: White,
    vel: f32,
    pub tune: f32,
    pub punch: f32,
    pub decay: f32,
    pub click: f32,
    pub drive: f32,
}

impl Kick {
    pub fn new(rate: f32, seed: u32) -> Kick {
        Kick {
            rate,
            phase: 0.0,
            sweep: 0.0,
            sweep_fall: fall(rate, 0.025),
            env: 0.0,
            env_fall: 1.0,
            click_env: 0.0,
            click_fall: fall(rate, 0.003),
            click_tone: Biquad::bandpass(rate, 3500.0, 0.8),
            noise: White::new(seed),
            vel: 0.0,
            tune: 50.0,
            punch: 0.7,
            decay: 0.35,
            click: 0.6,
            drive: 0.4,
        }
    }

    /// Strikes at `vel` 0..1; harder hits punch further.
    pub fn hit(&mut self, vel: f32) {
        self.vel = vel.clamp(0.0, 1.0);
        self.phase = 0.0;
        self.sweep = 1.0;
        self.env = 1.0;
        self.env_fall = fall(self.rate, self.decay / 6.9);
        self.click_env = self.click.clamp(0.0, 1.0);
    }

    pub fn done(&self) -> bool {
        self.env < 1e-4 && self.click_env < 1e-4
    }

    pub fn run(&mut self) -> f32 {
        if self.done() {
            return 0.0;
        }
        let depth = 1.0 + 7.0 * self.punch.clamp(0.0, 1.0) * (0.6 + 0.4 * self.vel);
        let freq = self.tune * (1.0 + (depth - 1.0) * self.sweep);
        let body = sin_turns(self.phase) * self.env;
        self.phase = (self.phase + freq / self.rate).fract();
        self.sweep *= self.sweep_fall;
        self.env *= self.env_fall;
        let click = self.click_tone.run(self.noise.sample()) * self.click_env * 2.0;
        self.click_env *= self.click_fall;
        let drive = 1.0 + 4.0 * self.drive.clamp(0.0, 1.0);
        soft((body + click) * drive) / soft(drive) * self.vel
    }
}

/// A snare: two drum-head modes (dropping a little in pitch as the head
/// relaxes), the rattling wires (high-passed noise with its own decay) and
/// the stick's crack. `tune` Hz (the head's first mode, 160–240), `snap`
/// 0..1 (wires against head), `decay` seconds of the wires (to -60 dB).
#[derive(Clone)]
pub struct Snare {
    rate: f32,
    phases: [f32; 2],
    head: f32,
    head_fall: f32,
    wires: f32,
    wires_fall: f32,
    crack: f32,
    crack_fall: f32,
    bend: f32,
    bend_fall: f32,
    wire_tone: [Biquad; 2],
    crack_tone: Biquad,
    noise: White,
    vel: f32,
    pub tune: f32,
    pub snap: f32,
    pub decay: f32,
}

impl Snare {
    pub fn new(rate: f32, seed: u32) -> Snare {
        Snare {
            rate,
            phases: [0.0; 2],
            head: 0.0,
            head_fall: fall(rate, 0.06),
            wires: 0.0,
            wires_fall: 1.0,
            crack: 0.0,
            crack_fall: fall(rate, 0.004),
            bend: 0.0,
            bend_fall: fall(rate, 0.02),
            wire_tone: [
                Biquad::highpass(rate, 1800.0, 0.7),
                Biquad::peak(rate, 5500.0, 1.0, 5.0),
            ],
            crack_tone: Biquad::bandpass(rate, 2200.0, 1.2),
            noise: White::new(seed),
            vel: 0.0,
            tune: 190.0,
            snap: 0.6,
            decay: 0.18,
        }
    }

    pub fn hit(&mut self, vel: f32) {
        self.vel = vel.clamp(0.0, 1.0);
        self.phases = [0.0, 0.25];
        self.head = 1.0;
        self.bend = 1.0;
        self.wires = 1.0;
        // Softer hits are shorter and darker, not just quieter.
        self.wires_fall = fall(self.rate, self.decay * (0.5 + 0.5 * self.vel) / 6.9);
        self.crack = 0.5 + 0.5 * self.vel;
    }

    pub fn done(&self) -> bool {
        self.head < 1e-4 && self.wires < 1e-4 && self.crack < 1e-4
    }

    pub fn run(&mut self) -> f32 {
        if self.done() {
            return 0.0;
        }
        let f = self.tune * (1.0 + 0.25 * self.bend);
        let [p0, p1] = &mut self.phases;
        let head = (sin_turns(*p0) + 0.6 * sin_turns(*p1)) * self.head;
        *p0 = (*p0 + f / self.rate).fract();
        *p1 = (*p1 + f * 1.71 / self.rate).fract();
        let white = self.noise.sample();
        let mut wires = white;
        for t in &mut self.wire_tone {
            wires = t.run(wires);
        }
        let crack = self.crack_tone.run(white) * self.crack;
        let snap = self.snap.clamp(0.0, 1.0);
        let out = head * (1.0 - 0.6 * snap) + wires * self.wires * (0.3 + snap) + crack * 1.5;
        self.head *= self.head_fall;
        self.bend *= self.bend_fall;
        self.wires *= self.wires_fall;
        self.crack *= self.crack_fall;
        soft(out * 1.2) * self.vel
    }
}

/// Inharmonic ratios for six square oscillators: a metallic cluster.
const METAL: [f32; 6] = [1.0, 1.483, 1.932, 2.546, 2.630, 3.897];

/// Cymbals and hats: six detuned square waves at metallic ratios plus
/// noise, through filters that set the instrument, with a decay to match.
/// Make one with [`Cymbal::hat`], [`Cymbal::crash`] or [`Cymbal::ride`];
/// an open hat is a hat hit with `open` set, and [`Cymbal::choke`] stops it
/// (the closing pedal, or a hand grabbing a crash).
#[derive(Clone)]
pub struct Cymbal {
    rate: f32,
    phases: [f32; 6],
    base: f32,
    env: f32,
    env_fall: f32,
    choke_fall: f32,
    choked: bool,
    filters: [Biquad; 2],
    noise: White,
    noise_mix: f32,
    vel: f32,
    /// Ring time (seconds to fall about 60 dB) when not choked.
    pub ring: f32,
    /// A hat: rings `ring` × 8 when open.
    pub open: bool,
}

impl Cymbal {
    fn make(
        rate: f32,
        seed: u32,
        base: f32,
        filters: [Biquad; 2],
        noise_mix: f32,
        ring: f32,
    ) -> Cymbal {
        Cymbal {
            rate,
            phases: std::array::from_fn(|i| i as f32 * 0.17),
            base,
            env: 0.0,
            env_fall: 1.0,
            choke_fall: fall(rate, 0.01),
            choked: false,
            filters,
            noise: White::new(seed),
            noise_mix,
            vel: 0.0,
            ring,
            open: false,
        }
    }

    /// A hi-hat: bright, tight (0.08 s closed).
    pub fn hat(rate: f32, seed: u32) -> Cymbal {
        Cymbal::make(
            rate,
            seed,
            410.0,
            [
                Biquad::highpass(rate, 7000.0, 0.7),
                Biquad::peak(rate, 10_000.0, 1.0, 4.0),
            ],
            0.5,
            0.08,
        )
    }

    /// A crash: wide, washy, long.
    pub fn crash(rate: f32, seed: u32) -> Cymbal {
        Cymbal::make(
            rate,
            seed,
            330.0,
            [
                Biquad::highpass(rate, 3000.0, 0.6),
                Biquad::peak(rate, 6000.0, 0.7, 3.0),
            ],
            0.7,
            2.2,
        )
    }

    /// A ride: more ping (a pitched bell) and less wash.
    pub fn ride(rate: f32, seed: u32) -> Cymbal {
        Cymbal::make(
            rate,
            seed,
            520.0,
            [
                Biquad::highpass(rate, 2500.0, 0.7),
                Biquad::peak(rate, 4800.0, 3.0, 8.0),
            ],
            0.25,
            1.6,
        )
    }

    pub fn hit(&mut self, vel: f32) {
        self.vel = vel.clamp(0.0, 1.0);
        self.env = 1.0;
        self.choked = false;
        let ring = if self.open {
            self.ring * 8.0
        } else {
            self.ring
        };
        self.env_fall = fall(self.rate, ring / 6.9);
    }

    pub fn choke(&mut self) {
        self.choked = true;
    }

    pub fn done(&self) -> bool {
        self.env < 1e-4
    }

    pub fn run(&mut self) -> f32 {
        if self.done() {
            return 0.0;
        }
        let mut metal = 0.0;
        for (p, ratio) in self.phases.iter_mut().zip(METAL) {
            let dt = self.base * ratio / self.rate;
            metal += square(*p, dt);
            *p = (*p + dt).fract();
        }
        let x = metal * (1.0 - self.noise_mix) / 6.0 + self.noise.sample() * self.noise_mix;
        let mut y = x;
        for f in &mut self.filters {
            y = f.run(y);
        }
        self.env *= if self.choked {
            self.choke_fall
        } else {
            self.env_fall
        };
        y * self.env * self.vel * 1.5
    }
}
