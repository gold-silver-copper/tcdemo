//! Modulation effects: chorus, flanger and phaser.

use crate::delay::Line;
use crate::osc::sin_turns;

/// A slow sine for sweeping, in turns per sample.
#[derive(Clone, Copy, Debug)]
struct Lfo {
    phase: f32,
    step: f32,
}

impl Lfo {
    fn new(rate: f32, hz: f32, phase: f32) -> Lfo {
        Lfo {
            phase,
            step: hz / rate,
        }
    }

    /// -1..1.
    fn next(&mut self) -> f32 {
        let y = sin_turns(self.phase);
        self.phase = (self.phase + self.step).fract();
        y
    }
}

/// A chorus: `VOICES` copies of the input, each delayed 7–25 ms by its own
/// slowly wandering amount and spread across the stereo field, so one
/// player sounds like several. `mix` 0 (dry) .. 1 (all chorus).
#[derive(Clone, Debug)]
pub struct Chorus<const VOICES: usize> {
    line: Line,
    lfos: [Lfo; VOICES],
    centre: f32,
    depth: f32,
    pub mix: f32,
}

impl<const VOICES: usize> Chorus<VOICES> {
    /// `speed` Hz of wander (around 0.3–1.5) and `depth` 0..1.
    pub fn new(rate: f32, speed: f32, depth: f32) -> Chorus<VOICES> {
        Chorus {
            line: Line::new((rate * 0.04) as usize),
            lfos: std::array::from_fn(|i| {
                let spread = i as f32 / VOICES.max(1) as f32;
                Lfo::new(rate, speed * (0.8 + 0.4 * spread), spread)
            }),
            centre: rate * 0.016,
            depth: rate * 0.009 * depth.clamp(0.0, 1.0),
            mix: 0.5,
        }
    }

    pub fn run(&mut self, x: f32) -> (f32, f32) {
        self.line.push(x);
        let (mut l, mut r) = (0.0, 0.0);
        for (i, lfo) in self.lfos.iter_mut().enumerate() {
            let y = self.line.tap_cubic(self.centre + self.depth * lfo.next());
            // Alternate voices lean left and right.
            if i % 2 == 0 {
                l += y;
                r += 0.4 * y;
            } else {
                r += y;
                l += 0.4 * y;
            }
        }
        let wet = self.mix / (VOICES.max(1) as f32 * 0.7);
        let dry = 1.0 - self.mix;
        (dry * x + wet * l, dry * x + wet * r)
    }
}

/// A flanger: the input plus a copy delayed 0.1–`max_ms` ms by a sweeping
/// amount, fed back, so a comb of notches sweeps up and down (the jet
/// sound). `feedback` -0.95..0.95: negative is hollower.
#[derive(Clone, Debug)]
pub struct Flanger {
    line: Line,
    lfo: Lfo,
    low: f32,
    span: f32,
    last: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl Flanger {
    pub fn new(rate: f32, speed: f32, max_ms: f32) -> Flanger {
        let low = rate * 0.0001;
        let high = rate * max_ms.max(0.2) / 1000.0;
        Flanger {
            line: Line::new(high as usize + 8),
            lfo: Lfo::new(rate, speed, 0.0),
            low,
            span: high - low,
            last: 0.0,
            feedback: 0.5,
            mix: 0.5,
        }
    }

    pub fn run(&mut self, x: f32) -> f32 {
        let fb = self.feedback.clamp(-0.95, 0.95);
        self.line.push(x + fb * self.last);
        let sweep = 0.5 + 0.5 * self.lfo.next();
        let y = self.line.tap_cubic(self.low.max(2.0) + self.span * sweep);
        self.last = y;
        (1.0 - self.mix) * x + self.mix * y
    }
}

/// A phaser: `STAGES` first-order allpasses whose corner sweeps between
/// `low` and `high` Hz, mixed with the dry signal, so notches glide through
/// the spectrum. `feedback` 0..0.95 deepens them.
#[derive(Clone, Copy, Debug)]
pub struct Phaser<const STAGES: usize> {
    rate: f32,
    lfo: Lfo,
    low: f32,
    high: f32,
    z: [f32; STAGES],
    last: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl<const STAGES: usize> Phaser<STAGES> {
    pub fn new(rate: f32, speed: f32, low: f32, high: f32) -> Phaser<STAGES> {
        Phaser {
            rate,
            lfo: Lfo::new(rate, speed, 0.0),
            low: low.max(10.0),
            high: high.min(rate * 0.45).max(low.max(10.0)),
            z: [0.0; STAGES],
            last: 0.0,
            feedback: 0.4,
            mix: 0.5,
        }
    }

    pub fn run(&mut self, x: f32) -> f32 {
        // The sweep is even in pitch: exponential between the corners.
        let sweep = 0.5 + 0.5 * self.lfo.next();
        let f = self.low * (self.high / self.low).powf(sweep);
        let t = (std::f32::consts::PI * f / self.rate).tan();
        let a = (t - 1.0) / (t + 1.0);
        // Fed back inverted: the allpasses pass the lows in phase, so
        // positive feedback would pile up there as a bass boom.
        let mut y = x - self.feedback.clamp(0.0, 0.95) * self.last;
        for z in &mut self.z {
            // y = a x + x[n-1] - a y[n-1], in transposed form.
            let out = a * y + *z;
            *z = y - a * out;
            y = out;
        }
        self.last = y;
        (1.0 - self.mix) * x + self.mix * y
    }
}

/// A rotating speaker (the organ's Leslie): the highs come from a spinning
/// horn and the lows from a spinning drum, each moving toward and away from
/// two mics, so pitch (Doppler) and level swirl, and the two sides differ.
/// `fast` switches between chorale (slow) and tremolo (fast); the rotors
/// speed up and slow down gradually, the horn quicker than the drum.
#[derive(Clone)]
pub struct Rotary {
    rate: f32,
    split: crate::filter::OnePole,
    horn: Line,
    drum: Line,
    /// Rotor angles (turns) and speeds now (Hz).
    angles: [f32; 2],
    speeds: [f32; 2],
    pub fast: bool,
}

impl Rotary {
    pub fn new(rate: f32) -> Rotary {
        Rotary {
            rate,
            split: crate::filter::OnePole::new(rate, 800.0),
            horn: Line::new((rate * 0.004) as usize),
            drum: Line::new((rate * 0.006) as usize),
            angles: [0.0, 0.3],
            speeds: [0.8, 0.7],
            fast: false,
        }
    }

    pub fn run(&mut self, x: f32) -> (f32, f32) {
        let low = self.split.lp(x);
        let high = x - low;
        self.horn.push(high);
        self.drum.push(low);
        let targets = if self.fast { [6.8, 5.9] } else { [0.8, 0.7] };
        // The horn reaches its new speed in about a second, the drum in
        // about four.
        let glide = [1.0 / self.rate, 0.25 / self.rate];
        let (mut l, mut r) = (0.0, 0.0);
        for k in 0..2 {
            let (Some(a), Some(s), Some(t), Some(g)) = (
                self.angles.get_mut(k),
                self.speeds.get_mut(k),
                targets.get(k),
                glide.get(k),
            ) else {
                continue;
            };
            *s += (t - *s) * g * 3.0;
            *a = (*a + *s / self.rate).fract();
            let (line, depth, swing) = if k == 0 {
                (&self.horn, self.rate * 0.0012, 0.4)
            } else {
                (&self.drum, self.rate * 0.0018, 0.2)
            };
            for (side, offset) in [(0, 0.0f32), (1, 0.25)] {
                let turn = sin_turns(*a + offset);
                let y = line.tap_cubic(depth * (1.2 + turn)) * (1.0 - swing * 0.5 * (1.0 + turn));
                if side == 0 {
                    l += y;
                } else {
                    r += y;
                }
            }
        }
        (l, r)
    }
}
