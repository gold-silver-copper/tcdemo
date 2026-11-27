//! Breakbeat tools: find the hits in a loop, play slices of it, and
//! stretch it to a new tempo without changing its pitch.

use std::f32::consts::TAU;

/// Where the hits start in `buf` (sample indices, ascending, the first
/// always 0): a frame's energy jumping well above the frames before it.
/// `sensitivity` 0..1 (more finds quieter hits). Hits closer than
/// `min_gap` seconds count as one. This allocates: run it when a sample
/// is loaded, not on the audio thread.
pub fn onsets(buf: &[f32], rate: f32, sensitivity: f32, min_gap: f32) -> Vec<usize> {
    const HOP: usize = 256;
    // Energy of the first difference per hop: transients weigh, bass doesn't.
    let energy: Vec<f32> = (0..buf.len().saturating_sub(1))
        .step_by(HOP)
        .map(|from| {
            let frame = buf
                .get(from..(from + HOP + 1).min(buf.len()))
                .unwrap_or(&[]);
            frame
                .windows(2)
                .map(|w| match w {
                    [a, b] => (b - a) * (b - a),
                    _ => 0.0,
                })
                .sum::<f32>()
        })
        .collect();
    let ratio = 4.0 - 3.0 * sensitivity.clamp(0.0, 1.0);
    let gap = ((min_gap * rate) as usize / HOP).max(1);
    let floor = energy.iter().fold(0.0f32, |m, e| m.max(*e)) * 1e-3;
    let mut hits = vec![0];
    let mut last = 0;
    for (i, e) in energy.iter().enumerate().skip(1) {
        let before = energy.get(i.saturating_sub(4)..i).unwrap_or(&[]);
        let mean = before.iter().sum::<f32>() / before.len().max(1) as f32;
        if *e > floor && *e > ratio * mean.max(1e-12) && i - last >= gap {
            hits.push(i * HOP);
            last = i;
        }
    }
    hits
}

/// Plays one slice of a buffer: from `start` to `end` (samples), at
/// `speed` (2 is an octave up and twice as fast; negative plays it
/// backwards from `end`), with 2 ms fades at both edges so a chop never
/// clicks. The caller passes the buffer each sample.
#[derive(Clone, Copy, Debug)]
pub struct Slicer {
    rate: f32,
    pos: f64,
    start: f64,
    end: f64,
    speed: f64,
    gain: f32,
    playing: bool,
    /// The fade at a slice's edges (samples).
    fade: f64,
}

impl Slicer {
    pub fn new(rate: f32) -> Slicer {
        Slicer {
            rate,
            pos: 0.0,
            start: 0.0,
            end: 0.0,
            speed: 1.0,
            gain: 0.0,
            playing: false,
            fade: f64::from(rate) * 0.002,
        }
    }

    pub fn play(&mut self, start: usize, end: usize, speed: f32, gain: f32) {
        self.start = start.min(end) as f64;
        self.end = start.max(end) as f64;
        self.speed = f64::from(if speed.is_finite() { speed } else { 1.0 });
        // Backwards starts on the slice's last sample: `end` itself is past it.
        self.pos = if self.speed < 0.0 {
            self.end - 1.0
        } else {
            self.start
        };
        self.gain = gain;
        self.playing = self.end > self.start;
    }

    /// The fade at both edges of a slice (seconds; 2 ms unless set). A
    /// player that crossfades its slices itself sets 0: one fade, not two,
    /// keeps a chop's attack.
    pub fn set_fade(&mut self, seconds: f32) {
        if seconds.is_finite() {
            self.fade = f64::from(seconds.max(0.0) * self.rate);
        }
    }

    /// Changes the speed while it plays (a record slowing to a stop).
    pub fn set_speed(&mut self, speed: f32) {
        if speed.is_finite() {
            self.speed = f64::from(speed);
        }
    }

    pub fn speed(&self) -> f32 {
        self.speed as f32
    }

    /// Where it reads, in samples of the buffer.
    pub fn position(&self) -> f64 {
        self.pos
    }

    /// The buffer it reads was swapped for one `k` times as long (the same
    /// music at another tempo): goes on from the same place in the music.
    pub fn rescale(&mut self, k: f64) {
        if k.is_finite() && k > 0.0 {
            self.pos *= k;
            self.start *= k;
            self.end *= k;
        }
    }

    /// Cuts it (with no fade: start another slice or fade it yourself).
    pub fn stop(&mut self) {
        self.playing = false;
    }

    pub fn done(&self) -> bool {
        !self.playing
    }

    pub fn run(&mut self, buf: &[f32]) -> f32 {
        if !self.playing || self.pos < self.start || self.pos >= self.end {
            self.playing = false;
            return 0.0;
        }
        let i = self.pos as usize;
        let frac = (self.pos - i as f64) as f32;
        let a = buf.get(i).copied().unwrap_or(0.0);
        let b = buf.get(i + 1).copied().unwrap_or(0.0);
        let edge = if self.fade > 0.0 {
            ((self.pos - self.start).min(self.end - self.pos) / self.fade).min(1.0) as f32
        } else {
            1.0
        };
        self.pos += self.speed;
        (a + (b - a) * frac) * edge * self.gain
    }
}

/// Time-stretch and pitch-shift by overlapping grains: two Hann grains,
/// each `grain` seconds, half overlapped (they sum to a flat level), read
/// from a moving source position. `speed` is how fast the position moves
/// through the buffer (0.5 is half tempo at the same pitch), `pitch` how
/// fast each grain reads (2 is an octave up at the same tempo). Short
/// grains (20–40 ms) keep drums tight. The buffer loops.
#[derive(Clone, Copy, Debug)]
pub struct Stretch {
    pos: f64,
    hop: u32,
    /// Each grain's read position and age.
    grains: [(f64, u32); 2],
    len: u32,
    pub speed: f32,
    pub pitch: f32,
}

impl Stretch {
    pub fn new(rate: f32, grain: f32) -> Stretch {
        let len = ((grain * rate) as u32).max(16) & !1;
        Stretch {
            pos: 0.0,
            hop: 0,
            // One grain finished, one at its peak: the level is flat from the start.
            grains: [(0.0, len), (0.0, len / 2)],
            len,
            speed: 1.0,
            pitch: 1.0,
        }
    }

    /// Jumps to `pos` samples in the buffer (a new slice of the break).
    pub fn seek(&mut self, pos: usize) {
        self.pos = pos as f64;
    }

    pub fn position(&self) -> f64 {
        self.pos
    }

    pub fn run(&mut self, buf: &[f32]) -> f32 {
        let n = buf.len();
        if n < 2 {
            return 0.0;
        }
        let half = self.len / 2;
        if self.hop == 0 {
            // Restart whichever grain has finished at the source position.
            if let Some(g) = self.grains.iter_mut().max_by_key(|g| g.1) {
                *g = (self.pos, 0);
            }
        }
        self.hop = (self.hop + 1) % half;
        let mut out = 0.0;
        for (src, age) in &mut self.grains {
            if *age >= self.len {
                continue;
            }
            let at = src.rem_euclid(n as f64);
            let i = at as usize % n;
            let frac = (at - at.floor()) as f32;
            let a = buf.get(i).copied().unwrap_or(0.0);
            let b = buf.get((i + 1) % n).copied().unwrap_or(0.0);
            let w = 0.5 - 0.5 * (TAU * *age as f32 / self.len as f32).cos();
            out += (a + (b - a) * frac) * w;
            *src += f64::from(self.pitch);
            *age += 1;
        }
        self.pos = (self.pos + f64::from(self.speed)).rem_euclid(n as f64);
        out
    }
}
