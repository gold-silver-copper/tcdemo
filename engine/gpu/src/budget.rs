//! How much of its full work a game draws each frame, so the GPU keeps
//! within the frame's time: a share of the picture's pixels, of a march's
//! rays, of anything whose cost grows with it. One control for every game,
//! by the GPU's own clock where it keeps one and by the frame's time on the
//! wall where it keeps none.
//!
//! ```no_run
//! # fn f(ctx: &window::Ctx, clock: &gpu::FrameClock) {
//! let mut budget = gpu::Budget::new(0.07);         // once: the least the game can draw
//! // each frame drawn (and only those), before drawing it:
//! let load = budget.frame(clock, ctx.now(), ctx.budget());
//! let scale = load.sqrt();                          // a picture `scale` of its full size each side
//! # }
//! ```
//!
//! What it promises:
//! - It begins at the least, before anything is measured, and grows a step
//!   a second: by the GPU's clock a quarter of the way into the room the
//!   clock shows (the frame that changes the load costs more than the
//!   next), at most half again; without one a tenth. The first frame of a
//!   dear view and a step up are never one long frame.
//! - By the GPU's clock it acts on a reading once, and only when the
//!   reading is of a frame drawn after its last change ([`Reading::frame`]):
//!   readings land some frames late, and one made the old way says nothing
//!   of the new. A frame over its share brings the load down at once, in
//!   proportion.
//! - Without a GPU clock, vsync holds every frame to the display's period
//!   and hides what room there is: every frame on time counts as room, a
//!   few late frames in a row take a fifth off and set a ceiling that is
//!   held 8 s, then tried again, each hold twice as long, up to a minute.
//!   Half the frames of a second or more late (frames that hover about
//!   late, never four in a row) do the same.
//!   Late frames count with a GPU clock too, so one that reads next to
//!   nothing cannot grow the load past what the frames hold.
//! - In a scripted run it goes by the run's own time only, never the GPU's
//!   clock: a script's frames are the same every run.
//! - Late and on time are counted against the frame's own time
//!   ([`window::Ctx::budget`]), whatever the display's rate.
//! - One slow frame (a shader compiling) changes nothing.
//! - By the GPU's clock it remembers the dearest view lately (its cost per
//!   load, beyond the cheapest frame read, halving every 10 s) and never
//!   steps up to a load whose frame in that view would be over twice its
//!   share: turning back to a dear view after a cheap one is not one long
//!   frame of the whole dear cost.

use crate::{FrameClock, Reading};
use std::time::{Duration, Instant};

/// A frame is late past this many of its periods (a 60 Hz frame under 55 fps).
const LATE: f32 = 1.1;
/// Late frames in a row that bring the load down (the first ones after a
/// change were drawn the old way).
const LATE_RUN: u32 = 4;
/// A step up, after this long (ms) with room for it; the most the GPU's
/// clock can make one.
const STEP: f32 = 1.1;
const CALM_MS: f32 = 1000.0;
const STEP_MOST: f32 = 1.5;
/// How far a step up goes into the room the GPU's clock shows. The frame
/// that changes the load costs more than the ones after it (a game makes
/// its targets anew: 5 ms on a GTX 1060 at 1080p), so a step that filled
/// the room would make that one frame late.
const STEP_SHARE: f32 = 0.25;
/// Frames drawn that late frames wait for the GPU clock's reading of them.
const CLOCK_WAIT: u64 = 64;
/// How long (ms) a ceiling learnt from late frames is first held, and at most.
const HOLD_FIRST: f32 = 8000.0;
const HOLD_MOST: f32 = 60_000.0;
/// How long (ms) the dearest view lately takes to be half forgotten, and
/// how many times its share a frame of it may cost at a step up.
const DEAR_HALF: f32 = 10_000.0;
const DEAR_MOST: f32 = 2.0;

pub struct Budget {
    least: f32,
    /// The share of a frame's time the GPU may take.
    room: f32,
    load: f32,
    /// When the last frame was drawn.
    last: Option<Instant>,
    /// The clock's frame at the last call and at the last change, and the
    /// frame of the last reading taken.
    now: u64,
    changed: u64,
    seen: u64,
    /// Frames since a reading was taken or the load changed.
    unread: u64,
    /// Late frames in a row.
    late: u32,
    /// The second being counted (ms so far), and its late frames and
    /// frames on time.
    second: f32,
    late_n: u32,
    on_n: u32,
    /// Time (ms) with room for a step up, and the step the GPU's clock has
    /// shown room for since the last change (0: none).
    calm: f32,
    shown: f32,
    /// The lowest load whose frames ran late lately, how much longer (ms)
    /// the load stays under it, and how long the next one holds.
    ceiling: f32,
    held: f32,
    hold: f32,
    used: Option<f32>,
    /// The cheapest frame the GPU's clock read (ms), the reading lately
    /// dearest beyond it for its load (ms and load), and how much of that
    /// is remembered (forgotten by half in `DEAR_HALF`).
    low: f32,
    dear: (f32, f32),
    fade: f32,
}

impl Budget {
    /// A budget for work that can be cut down to `least` of the whole (above
    /// 0, at most 1). It begins there. The GPU may take 0.8 of a frame's
    /// time ([`Budget::set_room`]).
    pub fn new(least: f32) -> Budget {
        let least = if least > 0.0 { least.min(1.0) } else { 1.0 };
        Budget {
            least,
            room: 0.8,
            load: least,
            last: None,
            now: 0,
            changed: 0,
            seen: 0,
            unread: 0,
            late: 0,
            second: 0.0,
            late_n: 0,
            on_n: 0,
            calm: 0.0,
            shown: 0.0,
            ceiling: f32::INFINITY,
            held: 0.0,
            hold: HOLD_FIRST,
            used: None,
            low: f32::INFINITY,
            dear: (0.0, 1.0),
            fade: 0.0,
        }
    }

    /// The share of the whole work to draw: `least` to 1.
    pub fn load(&self) -> f32 {
        self.load
    }

    /// The share of a frame's time the GPU took in the last frame it read
    /// back (over 1: longer than a frame). None without a GPU clock.
    pub fn used(&self) -> Option<f32> {
        self.used
    }

    /// The share of a frame's time the GPU may take (0.1 to 1; a player's
    /// choice between a smooth picture and a sharp one; a share that is
    /// not a number leaves it as it is). Ceilings learnt under the old
    /// share are forgotten.
    pub fn set_room(&mut self, room: f32) {
        if !room.is_nan() {
            self.room = room.clamp(0.1, 1.0);
        }
        (self.ceiling, self.held, self.hold) = (f32::INFINITY, 0.0, HOLD_FIRST);
    }

    /// Draws `load` of the whole from the next frame (the player asked for
    /// a sharper or a smoother picture); the budget goes on from there.
    pub fn set_load(&mut self, load: f32) {
        self.change(load);
    }

    /// Once for each frame drawn (not for an update that draws nothing),
    /// before it is drawn: the load to draw it at. `now` is when the frame
    /// began ([`window::Ctx::now`]) and `period` the time a frame has
    /// ([`window::Ctx::budget`]). The budget keeps the time between frames
    /// itself, as long as it really was: a game's own frame time may be
    /// capped (`window::MAX_DT`) and would hide a frame longer than that.
    ///
    /// In a scripted run ([`window::scripted`]) the GPU's clock is not read:
    /// the budget goes by the run's own time alone (its frames are a 60th
    /// of a second each), so two runs of one script draw the same frames.
    pub fn frame(&mut self, clock: &FrameClock, now: Instant, period: Duration) -> f32 {
        let wall = self.wall(now);
        let (timed, reading) = if window::scripted() {
            (false, None)
        } else {
            (clock.timed(), clock.reading())
        };
        self.step(
            clock.frame(),
            timed,
            reading,
            wall.as_secs_f32() * 1000.0,
            period.as_secs_f32() * 1000.0,
        )
    }

    /// The time since the last frame drawn (none before the first).
    fn wall(&mut self, now: Instant) -> Duration {
        let last = self.last.replace(now);
        last.map_or(Duration::ZERO, |l| now.saturating_duration_since(l))
    }

    /// [`Budget::frame`] in plain numbers, for a game keeping its own
    /// clocks or a model GPU in a test: `now` frames have been begun
    /// ([`FrameClock::frame`]), the device keeps time or not (`timed`), the
    /// clock's latest reading, the last frame's time on the wall and a
    /// frame's period (ms).
    pub fn step(
        &mut self,
        now: u64,
        timed: bool,
        reading: Option<Reading>,
        wall: f32,
        period: f32,
    ) -> f32 {
        self.now = now;
        self.fade *= (-wall / DEAR_HALF).exp2();
        self.held = (self.held - wall).max(0.0);
        if self.held <= 0.0 {
            self.ceiling = f32::INFINITY;
        }
        let fresh = reading.filter(|r| r.frame > self.changed && r.frame > self.seen);
        let target = self.room * period;
        self.unread += 1;
        if let Some(r) = fresh {
            (self.seen, self.unread) = (r.frame, 0);
            self.used = Some(r.ms / period);
            // A fresh reading is of a frame drawn at the load as it is.
            self.low = self.low.min(r.ms);
            if (r.ms - self.low) / self.load >= self.dear_rate() {
                (self.dear, self.fade) = ((r.ms, self.load), 1.0);
            }
            // Over its share by the GPU's clock: down at once, in proportion.
            if r.ms > target * 1.09 {
                self.change(self.load * target / r.ms);
                return self.load;
            }
            // Room for a step up shows only on the clock, and how much: a
            // frame's cost grows no faster than its load.
            if r.ms * STEP < target {
                self.shown = (1.0 + (target / r.ms - 1.0) * STEP_SHARE).min(STEP_MOST);
            } else {
                (self.shown, self.calm) = (0.0, 0.0);
            }
        }
        let late = wall > period * LATE;
        // Frames that hover about late: half of a second's or more. With a
        // GPU clock too: a reading over its share would have brought the
        // load down already and begun the second anew, so through this one
        // the clock explained none of them.
        self.second += wall;
        if late {
            self.late_n += 1;
        } else {
            self.on_n += 1;
        }
        if self.second >= CALM_MS {
            let hover = self.late_n >= LATE_RUN && self.late_n >= self.on_n;
            (self.second, self.late_n, self.on_n) = (0.0, 0, 0);
            if hover {
                self.lower();
                return self.load;
            }
        }
        if late {
            self.calm = 0.0;
            self.late += 1;
            // With a GPU clock, late frames bring the load down only when
            // the clock does not explain them: its reading of one of them
            // is within the share (or none comes). What it does explain it
            // has answered above, in proportion.
            let unexplained = fresh.is_some_and(|r| r.frame + u64::from(self.late) > now)
                || self.unread > CLOCK_WAIT;
            if self.late >= LATE_RUN && (unexplained || !timed) {
                self.lower();
            }
            return self.load;
        }
        self.late = 0;
        self.calm += wall;
        let step = if timed { self.shown } else { STEP };
        // No higher than the dearest view lately allows.
        let rate = self.dear_rate();
        let dearest = if rate > 0.0 {
            (DEAR_MOST * target - self.low) / rate
        } else {
            f32::INFINITY
        };
        let up = (self.load * step).min(dearest);
        if self.calm > CALM_MS && up > self.load && self.load * step < self.ceiling {
            self.change(up);
        }
        self.load
    }

    /// What the whole load costs beyond the cheapest frame, by the
    /// dearest reading lately (ms; 0: none).
    fn dear_rate(&self) -> f32 {
        let (ms, load) = self.dear;
        self.fade * (ms - self.low).max(0.0) / load
    }

    /// Late frames the GPU's clock does not explain: a fifth off, and the
    /// load they ran late at is a ceiling, held twice as long as the last.
    fn lower(&mut self) {
        (self.ceiling, self.held) = (self.load, self.hold);
        self.hold = (self.hold * 2.0).min(HOLD_MOST);
        self.change(self.load * 0.8);
    }

    /// The load is `load` from the frame after `now`: what was counted
    /// under the old load is forgotten. A load that is not a number (one
    /// asked for, or worked out from times that make no sense) is not
    /// taken: the load stays as it is.
    fn change(&mut self, load: f32) {
        let load = if load.is_nan() {
            self.load
        } else {
            load.clamp(self.least, 1.0)
        };
        (self.late, self.calm, self.shown, self.unread) = (0, 0.0, 0.0, 0);
        (self.second, self.late_n, self.on_n) = (0.0, 0, 0);
        if load != self.load {
            (self.load, self.changed) = (load, self.now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The time between frames is the real time between their beginnings,
    /// however long (a game's own frame time stops at 100 ms): none before
    /// the first, and none for a frame said to begin before the last. The
    /// instants are an origin and offsets from it; nothing waits.
    #[test]
    fn the_time_between_frames_is_kept_whole() {
        let t0 = Instant::now();
        let mut b = Budget::new(0.02);
        assert_eq!(b.wall(t0), Duration::ZERO);
        for i in 1..=40u32 {
            let wall = b.wall(t0 + Duration::from_millis(300) * i);
            assert_eq!(wall, Duration::from_millis(300));
        }
        assert_eq!(b.wall(t0), Duration::ZERO, "a frame from before the last");
        assert_eq!(
            b.wall(t0 + Duration::from_millis(7)),
            Duration::from_millis(7)
        );
    }
}
