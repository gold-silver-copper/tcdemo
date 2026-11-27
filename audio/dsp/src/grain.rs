//! Granular playback: many short windowed grains read from a buffer.

use crate::noise::White;
use crate::pan::equal_power;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default)]
struct Grain {
    /// Read position in the buffer (samples), and step per output sample.
    pos: f32,
    step: f32,
    age: u32,
    len: u32,
    gains: (f32, f32),
}

/// Up to `N` grains at once, started at `density` per second from around
/// `position` in the buffer it is given each sample. Grains are
/// Hann-windowed, last `length` seconds, play at `pitch` times speed and
/// sit at a random place within `width` of the centre. The randomness
/// comes from the seed, so a run repeats exactly.
#[derive(Clone, Debug)]
pub struct Granular<const N: usize> {
    rate: f32,
    grains: [Grain; N],
    /// Samples until the next grain starts.
    wait: f32,
    noise: White,
    /// Where grains start, 0..1 of the buffer.
    pub position: f32,
    /// How far (0..1 of the buffer) a start may stray from `position`.
    pub spread: f32,
    /// Grain length in seconds.
    pub length: f32,
    /// Grains per second (each start is jittered by up to half a gap).
    pub density: f32,
    /// Playback speed: 2 is an octave up, negative plays backwards.
    pub pitch: f32,
    /// Stereo spread, 0 (all centred) .. 1 (anywhere).
    pub width: f32,
}

impl<const N: usize> Granular<N> {
    pub fn new(rate: f32, seed: u32) -> Granular<N> {
        Granular {
            rate,
            grains: [Grain::default(); N],
            wait: 0.0,
            noise: White::new(seed),
            position: 0.0,
            spread: 0.02,
            length: 0.08,
            density: 20.0,
            pitch: 1.0,
            width: 0.5,
        }
    }

    /// Uniform in 0..1.
    fn uniform(&mut self) -> f32 {
        0.5 * (self.noise.sample() + 1.0)
    }

    fn spawn(&mut self, len: usize) {
        let at = (self.position + self.spread * (self.uniform() - 0.5)).rem_euclid(1.0);
        let pan = self.width * (2.0 * self.uniform() - 1.0);
        let grain = Grain {
            pos: at * len as f32,
            step: self.pitch,
            age: 0,
            len: (self.length * self.rate).max(2.0) as u32,
            gains: equal_power(pan),
        };
        if let Some(slot) = self.grains.iter_mut().find(|g| g.age >= g.len) {
            *slot = grain;
        }
    }

    /// One stereo sample from the grains reading `buf` (any length; the
    /// same buffer each call, or one that changes, as a live input).
    pub fn run(&mut self, buf: &[f32]) -> (f32, f32) {
        let n = buf.len();
        if n < 2 {
            return (0.0, 0.0);
        }
        self.wait -= 1.0;
        if self.wait <= 0.0 {
            self.spawn(n);
            let gap = self.rate / self.density.max(0.01);
            self.wait += gap * (0.5 + self.uniform());
        }
        let (mut l, mut r) = (0.0, 0.0);
        for g in &mut self.grains {
            if g.age >= g.len {
                continue;
            }
            let at = g.pos.rem_euclid(n as f32);
            let i = at as usize % n;
            let frac = at - at.floor();
            let a = buf.get(i).copied().unwrap_or(0.0);
            let b = buf.get((i + 1) % n).copied().unwrap_or(0.0);
            let window = 0.5 - 0.5 * (TAU * g.age as f32 / g.len as f32).cos();
            let x = (a + (b - a) * frac) * window;
            l += x * g.gains.0;
            r += x * g.gains.1;
            g.pos += g.step;
            g.age += 1;
        }
        (l, r)
    }
}
