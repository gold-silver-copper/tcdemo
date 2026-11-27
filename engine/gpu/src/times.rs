//! Where the frames go: one recorder for whatever a game times (the frame,
//! parts of it on the CPU, the GPU's frame and passes from a
//! [`FrameClock`]), the middle, the slow end and the worst of each over the
//! last frames, and one line of text with all of them for an overlay, a
//! `status` answer or a log.
//!
//! ```no_run
//! # fn f(clock: &gpu::FrameClock, paint: &mut gpu::Paint) {
//! let mut times = gpu::Times::new(240); // the last 240 frames
//! // each frame:
//! let t = std::time::Instant::now();
//! // ... the game's drawing ...
//! times.since("draw", t);
//! times.gpu(clock); // "gpu" and each named pass, when a new frame has landed
//! paint.text(8.0, 8.0, &times.line(), gpu::rgb(0xffffff));
//! // ms p50/p95/worst: draw 0.41/0.52/1.90  gpu 3.02/3.40/4.11  march 2.10/2.31/2.90
//! # }
//! ```

use crate::FrameClock;
use std::collections::VecDeque;
use std::fmt::Write;
use std::time::Instant;

pub struct Times {
    window: usize,
    rows: Vec<Row>,
    /// The clock reading last taken ([`FrameClock::readings`]).
    seen: u64,
}

struct Row {
    name: &'static str,
    /// In the order they came.
    ms: VecDeque<f32>,
    /// The same, kept sorted as they come and go: read without sorting.
    sorted: Vec<f32>,
}

/// Of one name's last frames, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stat {
    /// Half the frames took this or less.
    pub p50: f32,
    /// All but the slowest twentieth took this or less.
    pub p95: f32,
    pub worst: f32,
}

impl Times {
    /// A recorder that keeps each name's last `window` values (at least one).
    pub fn new(window: usize) -> Times {
        Times {
            window: window.max(1),
            rows: Vec::new(),
            seen: 0,
        }
    }

    /// `ms` milliseconds under `name`. Names show in the order they first came.
    pub fn push(&mut self, name: &'static str, ms: f32) {
        let row = match self.rows.iter().position(|r| r.name == name) {
            Some(i) => self.rows.get_mut(i),
            None => {
                self.rows.push(Row {
                    name,
                    ms: VecDeque::with_capacity(self.window),
                    sorted: Vec::with_capacity(self.window),
                });
                self.rows.last_mut()
            }
        };
        if let Some(row) = row {
            if row.ms.len() >= self.window
                && let Some(old) = row.ms.pop_front()
            {
                let at = row.sorted.partition_point(|v| v.total_cmp(&old).is_lt());
                if at < row.sorted.len() {
                    row.sorted.remove(at);
                }
            }
            row.ms.push_back(ms);
            let at = row.sorted.partition_point(|v| v.total_cmp(&ms).is_lt());
            row.sorted.insert(at, ms);
        }
    }

    /// The time since `start` under `name`: a part of the frame on the CPU.
    pub fn since(&mut self, name: &'static str, start: Instant) {
        self.push(name, start.elapsed().as_secs_f32() * 1000.0);
    }

    /// The GPU's time for a frame under `gpu` and for each of its named
    /// passes under the pass's name, when `clock` has read back a frame
    /// since the last call (once a frame: a reading is never counted twice).
    pub fn gpu(&mut self, clock: &FrameClock) {
        if clock.readings() == self.seen {
            return;
        }
        self.seen = clock.readings();
        if let Some(ms) = clock.frame_ms() {
            self.push("gpu", ms);
        }
        for &(name, ms) in clock.spans_ms() {
            self.push(name, ms);
        }
    }

    /// `name`'s numbers, None when nothing came under it.
    pub fn stat(&self, name: &str) -> Option<Stat> {
        self.rows.iter().find(|r| r.name == name).and_then(stat)
    }

    /// Every name with its numbers, in the order the names first came.
    pub fn stats(&self) -> impl Iterator<Item = (&'static str, Stat)> + '_ {
        self.rows.iter().filter_map(|r| Some((r.name, stat(r)?)))
    }

    /// One line with every name: `ms p50/p95/worst: draw 0.41/0.52/1.90  gpu 3.02/3.40/4.11`.
    /// Empty when nothing was recorded.
    pub fn line(&self) -> String {
        let mut line = String::new();
        for (name, s) in self.stats() {
            line.push_str(if line.is_empty() {
                "ms p50/p95/worst: "
            } else {
                "  "
            });
            let _ = write!(line, "{name} {:.2}/{:.2}/{:.2}", s.p50, s.p95, s.worst);
        }
        line
    }

    /// Forgets everything recorded (a new stretch to measure).
    pub fn clear(&mut self) {
        self.rows.clear();
    }
}

fn stat(row: &Row) -> Option<Stat> {
    let ms = &row.sorted;
    // The value at a share of the way through the sorted list (nearest rank).
    let at = |p: f32| {
        ms.get((ms.len().saturating_sub(1) as f32 * p).round() as usize)
            .copied()
    };
    Some(Stat {
        p50: at(0.5)?,
        p95: at(0.95)?,
        worst: at(1.0)?,
    })
}
