//! When the next frame runs. Kept apart from winit so the rules are tested
//! on their own: the loop asks [`Pacer::next`] after every batch of events.

use std::time::{Duration, Instant};

/// How often a hidden or refused window is tried again, and how often a
/// window that allows no frames still updates its game.
pub const RETRY: Duration = Duration::from_millis(250);

/// bare's frame timer: 60 frames a second.
pub const SIXTY_HZ: Duration = Duration::from_micros(16_666);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pace {
    /// The game updates every `period`, hidden or not, so it (and its
    /// music) keeps running on another workspace (bare: [`SIXTY_HZ`]); each
    /// update is drawn when the window allows it. An update is due a period
    /// after the last was due, so one that starts late does not slow the
    /// rate; after a stall of a period or more the timer goes on from
    /// there, with no burst to catch up.
    Timer(Duration),
    /// The next frame is asked for as soon as one is drawn, and the
    /// compositor paces it (vsync); while it allows none (out of sight) the
    /// game updates every [`RETRY`] without drawing.
    Continuous,
    /// A frame only when something asks: an input event the game calls
    /// dirty, [`crate::Ctx::redraw`], or a deadline from [`crate::Ctx::wake_at`] (editors).
    OnDemand,
}

#[derive(Debug)]
pub(crate) struct Pacer {
    pace: Pace,
    /// The game's deadline: kept until it is reached or cancelled, whatever
    /// else happens in between.
    wake: Option<Instant>,
    redraw: bool,
    /// [`Pace::Timer`]: when the next frame is due.
    tick: Option<Instant>,
    /// The window is hidden, or the last frame could not be shown: try again then.
    retry: Option<Instant>,
    hidden: bool,
    /// A frame was asked of the window at this time and has not been
    /// allowed yet (Wayland holds it until the compositor wants a frame,
    /// never while the window is out of sight).
    asked: Option<Instant>,
}

impl Pacer {
    pub fn new(pace: Pace) -> Pacer {
        Pacer {
            pace,
            wake: None,
            redraw: true,
            tick: None,
            retry: None,
            hidden: false,
            asked: None,
        }
    }

    pub fn wake_at(&mut self, at: Instant) {
        self.wake = Some(self.wake.map_or(at, |w| w.min(at)));
    }

    pub fn cancel_wake(&mut self) {
        self.wake = None;
    }

    pub fn redraw(&mut self) {
        self.redraw = true;
    }

    /// The frame drawn at `now` could not be shown.
    pub fn retry_later(&mut self, now: Instant) {
        self.retry = Some(now + RETRY);
    }

    pub fn hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
        if !hidden {
            self.redraw = true;
        }
    }

    pub fn pace(&self) -> Pace {
        self.pace
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// A frame started at `start` has run (called before the game sees it,
    /// so what the game asks for during the frame stands).
    pub fn framed(&mut self, start: Instant) {
        self.redraw = false;
        self.retry = None;
        if let Pace::Timer(period) = self.pace {
            // A period after this frame was due, so starting late does not
            // slow the rate; from now when that has already passed.
            let due = self.tick.map_or(start, |t| t + period);
            self.tick = Some(if due > start { due } else { start + period });
        }
    }

    /// Called after the game drew the frame that started at `start`.
    pub fn drawn(&mut self, start: Instant) {
        if self.pace == Pace::Continuous && self.retry.is_none() {
            if self.hidden {
                self.retry = Some(start + RETRY);
            } else {
                self.redraw = true;
            }
        }
    }

    /// Whether a frame should run now. Uses up the redraw ask and any
    /// deadline or retry that has come.
    pub fn due(&mut self, now: Instant) -> bool {
        let redraw = std::mem::take(&mut self.redraw);
        let woke = self.wake.is_some_and(|w| w <= now);
        if woke {
            self.wake = None;
        }
        let retried = self.retry.is_some_and(|r| r <= now);
        if retried {
            self.retry = None;
        }
        match self.pace {
            Pace::Timer(_) => self.tick.is_none_or(|t| t <= now),
            Pace::Continuous | Pace::OnDemand => {
                woke || retried || (redraw && self.retry.is_none())
            }
        }
    }

    /// A frame was asked of the window at `now` (kept from the first ask
    /// until the window allows it).
    pub fn asked(&mut self, now: Instant) {
        self.asked.get_or_insert(now);
    }

    /// The window allowed the frame.
    pub fn allowed(&mut self) {
        self.asked = None;
    }

    /// The asked frame has waited [`RETRY`] without being allowed: the game
    /// updates without drawing (and again every [`RETRY`]), so a window out
    /// of sight keeps its game going. The timer updates by itself.
    pub fn stalled(&mut self, now: Instant) -> bool {
        let late =
            !matches!(self.pace, Pace::Timer(_)) && self.asked.is_some_and(|a| a + RETRY <= now);
        if late {
            self.asked = Some(now);
        }
        late
    }

    /// When the loop must wake by itself next; `None`: only for an event.
    pub fn until(&self) -> Option<Instant> {
        match self.pace {
            Pace::Timer(_) => self.tick,
            Pace::Continuous | Pace::OnDemand => {
                let stall = self.asked.map(|a| a + RETRY);
                [self.wake, self.retry, stall].into_iter().flatten().min()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);
    const PERIOD: Duration = Duration::from_millis(20);

    /// One turn of the loop at `now`: the frame runs if it is due.
    fn turn(p: &mut Pacer, now: Instant) -> bool {
        let due = p.due(now);
        if due {
            p.framed(now);
            p.drawn(now);
        }
        due
    }

    /// Whatever the pace, a window that just opened gets its first frame at once.
    #[test]
    fn the_first_frame_is_due_at_once() {
        let t = Instant::now();
        for pace in [Pace::Timer(PERIOD), Pace::Continuous, Pace::OnDemand] {
            let mut p = Pacer::new(pace);
            assert_eq!(p.pace(), pace);
            assert!(turn(&mut p, t), "{pace:?}");
        }
    }

    /// A timer's update is due a period after the last was due, so one that
    /// starts late does not slow the rate.
    #[test]
    fn a_timer_frame_that_starts_late_does_not_slow_the_rate() {
        let t = Instant::now();
        let mut p = Pacer::new(Pace::Timer(PERIOD));
        assert!(turn(&mut p, t));
        assert_eq!(p.until(), Some(t + PERIOD));
        assert!(!turn(&mut p, t + PERIOD - MS), "not before its time");
        assert!(turn(&mut p, t + PERIOD + 7 * MS), "7 ms late");
        assert_eq!(
            p.until(),
            Some(t + 2 * PERIOD),
            "the next is not late for it"
        );
        assert!(turn(&mut p, t + 2 * PERIOD));
        assert_eq!(p.until(), Some(t + 3 * PERIOD));
    }

    /// After a stall of a period or more the timer goes on from there: one
    /// frame, not a burst to catch up.
    #[test]
    fn a_timer_does_not_catch_up_after_a_stall() {
        let t = Instant::now();
        let mut p = Pacer::new(Pace::Timer(PERIOD));
        assert!(turn(&mut p, t));
        let late = t + 10 * PERIOD + 3 * MS;
        assert!(turn(&mut p, late));
        assert!(!turn(&mut p, late), "one frame for the whole stall");
        assert_eq!(p.until(), Some(late + PERIOD));
        assert!(turn(&mut p, late + PERIOD));
    }

    /// A timer keeps its rate hidden or not, and whatever else is asked of it.
    #[test]
    fn a_timer_updates_every_period_hidden_or_not() {
        let t = Instant::now();
        let mut p = Pacer::new(Pace::Timer(PERIOD));
        p.hidden(true);
        assert!(p.is_hidden());
        for n in 0..5 {
            assert!(turn(&mut p, t + n * PERIOD), "frame {n} while hidden");
            p.redraw();
            p.retry_later(t + n * PERIOD);
            assert!(!turn(&mut p, t + n * PERIOD + PERIOD / 2));
            p.asked(t + n * PERIOD);
            assert!(
                !p.stalled(t + n * PERIOD + RETRY),
                "a timer updates by itself"
            );
        }
    }

    /// A continuous window asks for the next frame as soon as one is drawn.
    #[test]
    fn a_continuous_window_wants_a_frame_after_every_frame() {
        let t = Instant::now();
        let mut p = Pacer::new(Pace::Continuous);
        for n in 0..5 {
            assert!(turn(&mut p, t + n * MS));
        }
        assert_eq!(p.until(), None, "nothing to wake for: the window paces it");
    }

    /// A continuous window out of sight updates every `RETRY` without drawing.
    #[test]
    fn a_hidden_continuous_window_is_tried_again_every_retry() {
        let t = Instant::now();
        let mut p = Pacer::new(Pace::Continuous);
        p.hidden(true);
        assert!(turn(&mut p, t));
        assert_eq!(p.until(), Some(t + RETRY));
        assert!(!turn(&mut p, t + RETRY - MS));
        assert!(turn(&mut p, t + RETRY));
        assert_eq!(p.until(), Some(t + 2 * RETRY));
        p.hidden(false);
        assert!(!p.is_hidden());
        assert!(turn(&mut p, t + 2 * RETRY));
        assert!(
            turn(&mut p, t + 2 * RETRY + MS),
            "in sight again: frame after frame"
        );
    }

    /// An on-demand window draws only when something asks, once per ask.
    #[test]
    fn an_on_demand_window_draws_only_when_asked() {
        let t = Instant::now();
        let mut p = Pacer::new(Pace::OnDemand);
        assert!(turn(&mut p, t));
        assert!(!turn(&mut p, t + MS));
        assert!(!turn(&mut p, t + 10 * RETRY));
        assert_eq!(p.until(), None, "it sleeps until an event");
        p.redraw();
        p.redraw();
        assert!(turn(&mut p, t + 2 * MS));
        assert!(!turn(&mut p, t + 3 * MS), "two asks, one frame");
        p.hidden(true);
        assert!(!turn(&mut p, t + 4 * MS));
        p.hidden(false);
        assert!(turn(&mut p, t + 5 * MS), "coming back into sight draws");
    }

    /// A deadline holds until it is reached, whatever frames come first;
    /// then it draws one frame and is gone.
    #[test]
    fn a_deadline_holds_until_it_is_reached() {
        let t = Instant::now();
        let mut p = Pacer::new(Pace::OnDemand);
        assert!(turn(&mut p, t));
        p.wake_at(t + 100 * MS);
        assert_eq!(p.until(), Some(t + 100 * MS));
        p.redraw();
        assert!(
            turn(&mut p, t + 10 * MS),
            "an earlier frame for something else"
        );
        assert!(!turn(&mut p, t + 99 * MS));
        assert_eq!(p.until(), Some(t + 100 * MS), "the deadline stands");
        assert!(turn(&mut p, t + 100 * MS));
        assert!(!turn(&mut p, t + 101 * MS));
        assert_eq!(p.until(), None);
    }

    /// With several deadlines the earliest wins, in whatever order they
    /// were set; a cancelled deadline never draws.
    #[test]
    fn the_earliest_deadline_wins_and_a_cancelled_one_never_draws() {
        let t = Instant::now();
        for (first, second) in [(50, 80), (80, 50)] {
            let mut p = Pacer::new(Pace::OnDemand);
            assert!(turn(&mut p, t));
            p.wake_at(t + first * MS);
            p.wake_at(t + second * MS);
            assert_eq!(p.until(), Some(t + 50 * MS));
            assert!(turn(&mut p, t + 50 * MS));
            assert!(!turn(&mut p, t + 80 * MS), "the later one went with it");
        }
        let mut p = Pacer::new(Pace::OnDemand);
        assert!(turn(&mut p, t));
        p.wake_at(t + 50 * MS);
        p.cancel_wake();
        assert_eq!(p.until(), None);
        assert!(!turn(&mut p, t + 60 * MS));
    }

    /// A frame that could not be shown is tried again after `RETRY`, not
    /// before, however often a redraw is asked in between.
    #[test]
    fn a_refused_frame_is_tried_again_after_a_pause() {
        let t = Instant::now();
        for pace in [Pace::Continuous, Pace::OnDemand] {
            let mut p = Pacer::new(pace);
            assert!(p.due(t));
            p.framed(t);
            p.retry_later(t);
            p.drawn(t);
            assert_eq!(p.until(), Some(t + RETRY), "{pace:?}");
            p.redraw();
            assert!(
                !turn(&mut p, t + RETRY - MS),
                "{pace:?}: no busy loop on a lost surface"
            );
            assert!(turn(&mut p, t + RETRY), "{pace:?}");
            assert_eq!(p.until(), None, "{pace:?}: shown, so no more retries");
        }
    }

    /// A frame asked of the window and not allowed for `RETRY` (the window
    /// is out of sight) lets the game update without drawing, and again
    /// every `RETRY`, counted from the first ask until the window allows it.
    #[test]
    fn a_window_that_allows_no_frame_still_updates_its_game() {
        let t = Instant::now();
        for pace in [Pace::Continuous, Pace::OnDemand] {
            let mut p = Pacer::new(pace);
            assert!(!p.stalled(t + RETRY), "nothing was asked");
            p.asked(t);
            p.asked(t + 100 * MS);
            assert_eq!(p.until(), Some(t + RETRY), "counted from the first ask");
            assert!(!p.stalled(t + RETRY - MS));
            assert!(p.stalled(t + RETRY));
            assert!(!p.stalled(t + RETRY + MS), "once a retry");
            assert_eq!(p.until(), Some(t + 2 * RETRY));
            assert!(p.stalled(t + 2 * RETRY));
            p.allowed();
            assert!(!p.stalled(t + 10 * RETRY), "the window allowed the frame");
            assert_eq!(p.until(), None);
        }
    }
}
