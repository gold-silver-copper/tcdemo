//! Four-operator FM (phase modulation). Each operator is a sine with its own
//! frequency ratio, level and envelope; a routing says which operators
//! modulate which and which are heard. Operators only modulate lower ones,
//! so one pass from the top computes a sample.

use super::{Adsr, Env, SR, TAU, Vibrato};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Op {
    /// Frequency as a multiple of the note's.
    pub ratio: f32,
    /// Added in Hz (a fixed-pitch or slightly beating operator).
    pub hz: f32,
    /// A carrier's loudness, or a modulator's index in radians.
    pub level: f32,
    pub env: Adsr,
    /// How much velocity scales it, 0..1.
    pub vel: f32,
}

pub const fn op(ratio: f32, level: f32, env: Adsr) -> Op {
    Op {
        ratio,
        hz: 0.0,
        level,
        env,
        vel: 0.5,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fm {
    pub ops: [Op; 4],
    /// `mods[i]`: bit j set when op j modulates op i (j > i).
    pub mods: [u8; 4],
    /// Bit i set when op i is heard.
    pub carriers: u8,
    /// Op 3 modulates itself this much.
    pub feedback: f32,
    pub vibrato: Vibrato,
    /// Seconds to slide between notes on a mono voice.
    pub glide: f32,
    /// Semitones the note falls into place from (a bend at the start).
    pub scoop: f32,
    pub gain: f32,
}

impl Fm {
    /// 3 -> 2 -> 1 -> 0, op 0 heard.
    pub const STACK: ([u8; 4], u8) = ([0b0010, 0b0100, 0b1000, 0], 0b0001);
    /// (1 -> 0) + (3 -> 2), ops 0 and 2 heard.
    pub const PAIRS: ([u8; 4], u8) = ([0b0010, 0, 0b1000, 0], 0b0101);
    /// 3 -> 2 -> 0 and 1 -> 0.
    pub const TREE: ([u8; 4], u8) = ([0b0110, 0, 0b1000, 0], 0b0001);
    /// (1 -> 0) + 2 + 3 heard (one modulated, two pure partials).
    pub const BELLS: ([u8; 4], u8) = ([0b0010, 0, 0, 0], 0b1101);
}

#[derive(Clone, Copy, Debug)]
pub struct FmVoice {
    pub patch: Fm,
    phase: [f32; 4],
    env: [Env; 4],
    out: [f32; 4],
    fb: [f32; 2],
    pub hz: f32,
    target: f32,
    vel: f32,
    t: f32,
    vib: f32,
}

impl FmVoice {
    pub fn new(patch: Fm, hz: f32, vel: f32) -> FmVoice {
        let mut v = FmVoice {
            patch,
            phase: [0.0; 4],
            env: [Env::default(); 4],
            out: [0.0; 4],
            fb: [0.0; 2],
            hz: hz * 2f32.powf(-patch.scoop / 12.0),
            target: hz,
            vel,
            t: 0.0,
            vib: 0.0,
        };
        for (e, o) in v.env.iter_mut().zip(patch.ops.iter()) {
            e.start(&o.env);
        }
        v
    }

    /// A new pitch on a held voice: glide to it without starting over.
    pub fn slide(&mut self, hz: f32, vel: f32) {
        self.target = hz;
        self.vel = self.vel.max(vel * 0.8);
        if self.patch.glide <= 0.0 {
            self.hz = hz;
        }
    }

    pub fn retrigger(&mut self, hz: f32, vel: f32) {
        self.slide(hz, vel);
        for (e, o) in self.env.iter_mut().zip(self.patch.ops.iter()) {
            e.start(&o.env);
        }
    }

    pub fn release(&mut self) {
        for e in &mut self.env {
            e.release();
        }
    }

    pub fn done(&self) -> bool {
        self.patch
            .ops
            .iter()
            .zip(self.env.iter())
            .enumerate()
            .all(|(i, (_, e))| self.patch.carriers & (1 << i) == 0 || e.done())
    }

    pub fn releasing(&self) -> bool {
        self.env.first().is_some_and(Env::releasing)
    }

    /// One sample; `bright` scales every modulator's index.
    pub fn next(&mut self, bright: f32) -> f32 {
        // A scoop falls into place in its own time, also on a voice that
        // does not glide between notes.
        let scoop = 1.0 - (-1.0 / (0.04 * SR)).exp();
        let k = match (self.patch.glide > 0.0, self.patch.scoop != 0.0) {
            (true, scoops) => {
                let glide = 1.0 - (-1.0 / (self.patch.glide * SR)).exp();
                if scoops { glide.max(scoop) } else { glide }
            }
            (false, true) => scoop,
            (false, false) => 1.0,
        };
        self.hz += (self.target - self.hz) * k;
        self.t += 1.0 / SR;
        self.vib = (self.vib + self.patch.vibrato.rate / SR).fract();
        let hz = self.hz * self.patch.vibrato.ratio(self.t, self.vib);
        let mut sum = 0.0;
        for i in (0..4).rev() {
            let Some(o) = self.patch.ops.get(i) else {
                continue;
            };
            let mut pm = 0.0;
            let mask = self.patch.mods.get(i).copied().unwrap_or(0);
            for j in (i + 1)..4 {
                if mask & (1 << j) != 0 {
                    pm += self.out.get(j).copied().unwrap_or(0.0);
                }
            }
            if i == 3 {
                pm += self.patch.feedback * (self.fb[0] + self.fb[1]) * 0.5;
            }
            let env = self.env.get_mut(i).map_or(0.0, Env::tick);
            let carrier = self.patch.carriers & (1 << i) != 0;
            let velk = 1.0 - o.vel + o.vel * self.vel;
            let level = if carrier { o.level } else { o.level * bright } * env * velk;
            let ph = self.phase.get(i).copied().unwrap_or(0.0);
            let s = (TAU * ph + pm).sin() * level;
            if let Some(p) = self.phase.get_mut(i) {
                *p = (ph + (hz * o.ratio + o.hz) / SR).fract();
            }
            if let Some(out) = self.out.get_mut(i) {
                *out = s;
            }
            if i == 3 {
                self.fb = [s, self.fb[0]];
            }
            if carrier {
                sum += s;
            }
        }
        sum * self.patch.gain
    }
}
