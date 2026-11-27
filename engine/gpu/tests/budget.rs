//! `Budget`, driven by `Budget::step` with every time passed in as a
//! number: a model GPU and a model display, no clock read and no waiting.

mod dice;

use dice::Dice;
use gpu::{Budget, Reading};

/// A 60 Hz frame (ms), and a frame that long that is plainly late.
const PERIOD: f32 = 1000.0 / 60.0;
const LATE: f32 = PERIOD * 1.5;

/// A budget, the frames it has been asked about and a model GPU: each
/// frame's cost is kept, and read back two frames later when the model
/// keeps time.
struct Run {
    budget: Budget,
    timed: bool,
    frame: u64,
    /// Time passed (ms).
    at: f32,
    /// What each frame cost the model GPU (ms), from frame 1.
    costs: Vec<f32>,
}

impl Run {
    fn new(least: f32, timed: bool) -> Run {
        Run {
            budget: Budget::new(least),
            timed,
            frame: 0,
            at: 0.0,
            costs: Vec::new(),
        }
    }

    /// The next frame: the last one took `wall` of a `period`, and this one
    /// costs the GPU `cost(load)`. Returns the load it is drawn at.
    fn next(&mut self, wall: f32, period: f32, cost: impl Fn(f32) -> f32) -> f32 {
        self.frame += 1;
        self.at += wall;
        let read = self.frame.checked_sub(2).filter(|f| *f > 0 && self.timed);
        let reading = read.and_then(|frame| {
            let ms = *self.costs.get(frame as usize - 1)?;
            Some(Reading { frame, ms })
        });
        let load = self
            .budget
            .step(self.frame, self.timed, reading, wall, period);
        assert_eq!(load, self.budget.load());
        self.costs.push(cost(load));
        load
    }

    /// The next frame on time, costing the GPU nothing worth reading.
    fn on_time(&mut self) -> f32 {
        self.next(PERIOD, PERIOD, |_| 0.0)
    }

    fn late(&mut self) -> f32 {
        self.next(LATE, PERIOD, |_| 0.0)
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-4 * b.abs().max(1.0)
}

/// A budget begins at the least it was given, before anything is measured;
/// a least that is no share at all (zero, negative, over the whole, not a
/// number) means the whole.
#[test]
fn a_budget_begins_at_its_least() {
    for least in [0.07, 0.25, 1.0] {
        let mut b = Budget::new(least);
        assert_eq!(b.load(), least);
        assert_eq!(b.used(), None);
        assert_eq!(b.step(1, false, None, 0.0, PERIOD), least);
        assert_eq!(b.step(2, true, None, PERIOD, PERIOD), least);
    }
    for least in [0.0, -1.0, 7.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(Budget::new(least).load(), 1.0, "{least}");
    }
}

/// Without a GPU clock, frames on time are room: the load grows a tenth at
/// a time, never sooner than a second after the last step, up to the whole
/// and no further.
#[test]
fn without_a_clock_frames_on_time_grow_the_load_a_tenth_a_second() {
    let mut run = Run::new(0.1, false);
    let (mut load, mut changed_at, mut steps) = (0.1, 0.0, 0);
    for _ in 0..2000 {
        let next = run.on_time();
        if next != load {
            assert!(next > load, "{next} after {load}");
            assert!(near(next, load * 1.1) || next == 1.0, "{load} to {next}");
            // (A second, less the rounding of a sum of frames.)
            assert!(
                run.at - changed_at > 999.0,
                "a step after {}",
                run.at - changed_at
            );
            assert!(
                run.at - changed_at < 1100.0,
                "a step after {}",
                run.at - changed_at
            );
            (load, changed_at, steps) = (next, run.at, steps + 1);
        }
    }
    assert_eq!(load, 1.0);
    // 0.1 to 1 in steps of a tenth: 25 of them.
    assert_eq!(steps, 25);
}

/// Without a GPU clock, a few late frames in a row take a fifth off and
/// set a ceiling; the load stays under it for 8 s and then tries again, and
/// each ceiling after is held twice as long, up to a minute.
#[test]
fn late_frames_in_a_row_take_a_fifth_off_and_hold_a_ceiling_twice_as_long_each_time() {
    let mut run = Run::new(0.1, false);
    run.budget.set_load(1.0);
    for hold in [8000.0, 16_000.0, 32_000.0, 60_000.0, 60_000.0] {
        for _ in 0..3 {
            assert_eq!(run.late(), 1.0, "three late frames are not yet a run");
        }
        assert!(near(run.late(), 0.8));
        let lowered_at = run.at;
        let back = loop {
            let load = run.on_time();
            let since = run.at - lowered_at;
            if load >= 1.0 {
                break since;
            }
            assert!(load >= 0.8 - 1e-4, "{load}: frames on time took more off");
            assert!(since < hold + 4000.0, "held {since} ms, for {hold}");
        };
        // (`at` is a sum of some thousand frames: a few ms of rounding.)
        assert!(
            back >= hold - 50.0,
            "tried again after {back} ms, not {hold}"
        );
    }
}

/// One slow frame (a shader compiling) changes nothing: the load never
/// comes down for it and goes on growing.
#[test]
fn one_slow_frame_now_and_then_takes_nothing_off() {
    let mut run = Run::new(0.1, false);
    run.budget.set_load(0.5);
    let mut load = 0.5;
    for frame in 0..1500 {
        let next = if frame % 150 == 149 {
            run.next(400.0, PERIOD, |_| 0.0)
        } else {
            run.on_time()
        };
        assert!(next >= load, "{next} after {load} at frame {frame}");
        load = next;
    }
    assert!(load > 0.7, "the load stopped growing: {load}");
}

/// Frames that hover about late (two of three, never four in a row) take a
/// fifth off after a second of it; fewer late than on time take nothing.
#[test]
fn half_a_seconds_frames_late_take_a_fifth_off_without_four_in_a_row() {
    let mut run = Run::new(0.1, false);
    run.budget.set_load(1.0);
    let mut lowered_at = None;
    for frame in 0..120 {
        let load = if frame % 3 == 2 {
            run.on_time()
        } else {
            run.late()
        };
        if load < 1.0 && lowered_at.is_none() {
            assert!(near(load, 0.8));
            lowered_at = Some(run.at);
        }
    }
    let Some(at) = lowered_at else {
        panic!("two frames of three late for 2.5 s took nothing off");
    };
    assert!((999.0..1100.0).contains(&at), "lowered after {at} ms");

    let mut run = Run::new(0.1, false);
    run.budget.set_load(0.5);
    for frame in 0..1200 {
        let load = if frame % 3 == 1 {
            run.late()
        } else {
            run.on_time()
        };
        assert!(
            load >= 0.5,
            "one late frame of three took the load to {load}"
        );
    }
}

/// Late and on time are against the frame's own period: 12 ms is late at
/// 120 Hz and on time at 60 Hz.
#[test]
fn a_frame_is_late_against_its_own_period_whatever_the_displays_rate() {
    let mut fast = Run::new(0.1, false);
    fast.budget.set_load(0.5);
    let mut slow = Run::new(0.1, false);
    slow.budget.set_load(0.5);
    for _ in 0..4 {
        fast.next(12.0, 1000.0 / 120.0, |_| 0.0);
        slow.next(12.0, PERIOD, |_| 0.0);
    }
    assert!(near(fast.budget.load(), 0.4));
    assert_eq!(slow.budget.load(), 0.5);
    for _ in 0..200 {
        slow.next(12.0, PERIOD, |_| 0.0);
    }
    assert!(slow.budget.load() > 0.5, "frames on time at 60 Hz are room");
}

/// By the GPU's clock a frame over its share brings the load down at once,
/// in proportion, to no less than the least; a reading of a frame drawn
/// before the last change says nothing of the new load and is left alone,
/// and so is one within the share.
#[test]
fn a_reading_over_its_share_brings_the_load_down_in_proportion_once() {
    let share = 0.8 * PERIOD;
    let read = |frame, ms| Some(Reading { frame, ms });
    let mut b = Budget::new(0.05);
    b.set_load(1.0);
    assert_eq!(b.step(1, true, None, PERIOD, PERIOD), 1.0);
    assert_eq!(b.used(), None);
    // Frame 1 took twice its share: half the load.
    assert!(near(
        b.step(2, true, read(1, 2.0 * share), PERIOD, PERIOD),
        0.5
    ));
    assert!(near(b.used().unwrap_or(0.0), 1.6));
    // The same reading again, and one of frame 2, begun before the change
    // could show: neither is of the new load.
    assert!(near(
        b.step(3, true, read(1, 2.0 * share), PERIOD, PERIOD),
        0.5
    ));
    assert!(near(
        b.step(4, true, read(2, 2.0 * share), PERIOD, PERIOD),
        0.5
    ));
    // Frame 3 was drawn at half and still took four times its share.
    assert!(near(
        b.step(5, true, read(3, 4.0 * share), PERIOD, PERIOD),
        0.125
    ));
    // Within the share: left alone, and `used` says how much of the frame.
    assert!(near(
        b.step(7, true, read(6, 1.05 * share), PERIOD, PERIOD),
        0.125
    ));
    assert!(near(b.used().unwrap_or(0.0), 1.05 * 0.8));
    // Far over: the least, not nothing.
    assert_eq!(
        b.step(9, true, read(8, 1000.0 * share), PERIOD, PERIOD),
        0.05
    );
}

/// By the GPU's clock the load grows a step a second, a quarter of the way
/// into the room the clock shows and at most half again, so on a GPU whose
/// cost grows with the load no step makes a frame over its share.
#[test]
fn by_the_clock_the_load_grows_into_the_room_shown_and_never_over_the_share() {
    let share = 0.8 * PERIOD;
    // The whole work costs twice the share: half of it fits.
    let cost = |load: f32| 2.0 * share * load;
    let mut run = Run::new(0.1, true);
    let (mut load, mut changed_at, mut steps) = (0.1, 0.0, 0);
    for _ in 0..1800 {
        let next = run.next(PERIOD, PERIOD, cost);
        if next != load {
            assert!(
                next > load,
                "{next} after {load}: a step up made a frame late"
            );
            assert!(
                next <= load * 1.5 + 1e-4,
                "{load} to {next}: over half again"
            );
            assert!(
                cost(next) <= share,
                "{next} costs {} of {share}",
                cost(next)
            );
            let room = share / cost(load) - 1.0;
            assert!(
                next <= load * (1.0 + room * 0.26),
                "{load} to {next}: past a quarter of the room"
            );
            // (A second, less the rounding of a sum of frames.)
            assert!(
                run.at - changed_at > 999.0,
                "a step after {}",
                run.at - changed_at
            );
            (load, changed_at, steps) = (next, run.at, steps + 1);
        }
    }
    assert!(steps >= 5, "{steps} steps in 30 s");
    assert!((0.4..=0.5).contains(&load), "settled at {load}, half fits");
}

/// A device that keeps time shows room only through its clock: with no
/// reading the load stays where it is.
#[test]
fn a_clock_that_has_read_nothing_shows_no_room() {
    let mut b = Budget::new(0.2);
    for frame in 1..=600 {
        assert_eq!(b.step(frame, true, None, PERIOD, PERIOD), 0.2);
    }
    assert_eq!(b.used(), None);
}

/// Late frames count with a GPU clock too: one that reads next to nothing
/// cannot grow the load past what the frames hold.
#[test]
fn a_clock_that_reads_next_to_nothing_cannot_grow_the_load_past_what_the_frames_hold() {
    // The display holds a load of 0.3: over it every frame is late, and
    // the GPU's clock says each took a hundredth of a millisecond.
    let holds = 0.3;
    let mut run = Run::new(0.1, true);
    let (mut load, mut most, mut late, mut lowered) = (0.1f32, 0.1f32, 0, 0);
    for _ in 0..3600 {
        let wall = if load > holds { LATE } else { PERIOD };
        late += usize::from(load > holds);
        let next = run.next(wall, PERIOD, |_| 0.01);
        lowered += usize::from(next < load);
        (load, most) = (next, most.max(next));
    }
    assert!(
        most > holds,
        "the load never tried past what the frames hold"
    );
    assert!(most <= holds * 1.5 + 1e-4, "the load grew to {most}");
    assert!(lowered >= 1, "late frames never brought the load down");
    assert!(late <= 3600 / 30, "{late} of 3600 frames late");
}

/// Late frames the GPU's clock never reads back are not explained by it:
/// they bring the load down, after a wait for the reading that may yet come.
#[test]
fn late_frames_a_clock_never_reads_back_bring_the_load_down_after_a_wait() {
    // 240 Hz, so the wait is well inside a second.
    let (period, wall) = (1000.0 / 240.0, 1.3 * 1000.0 / 240.0);
    let mut b = Budget::new(0.1);
    b.set_load(1.0);
    let mut lowered = None;
    for frame in 1..=150 {
        if b.step(frame, true, None, wall, period) < 1.0 {
            lowered = Some(frame);
            break;
        }
    }
    let Some(frame) = lowered else {
        panic!("150 late frames with no reading took nothing off");
    };
    assert!(
        frame > 20,
        "lowered at frame {frame}, before the clock could answer"
    );
    assert!(near(b.load(), 0.8));
}

/// The share of a frame the GPU may take is kept between 0.1 and 1, and a
/// reading is over it or not by the share as it is now.
#[test]
fn the_room_is_kept_between_a_tenth_and_the_whole_frame() {
    let read = |frame, ms| Some(Reading { frame, ms });
    let mut b = Budget::new(0.05);
    b.set_load(1.0);
    // Half a frame is within the 0.8 a budget begins with.
    assert_eq!(b.step(2, true, read(1, 0.5 * PERIOD), PERIOD, PERIOD), 1.0);
    b.set_room(0.25);
    assert!(near(
        b.step(3, true, read(2, 0.5 * PERIOD), PERIOD, PERIOD),
        0.5
    ));
    // No room at all is a tenth.
    b.set_room(0.0);
    b.set_load(1.0);
    assert!(near(
        b.step(5, true, read(4, 0.2 * PERIOD), PERIOD, PERIOD),
        0.5
    ));
    // More than the frame is the frame.
    b.set_room(9.0);
    b.set_load(1.0);
    assert_eq!(b.step(7, true, read(6, 1.05 * PERIOD), PERIOD, PERIOD), 1.0);
    assert!(near(
        b.step(9, true, read(8, 2.0 * PERIOD), PERIOD, PERIOD),
        0.5
    ));
}

/// A new share forgets the ceilings learnt under the old one: the load
/// climbs straight back instead of waiting out the hold.
#[test]
fn a_new_room_forgets_the_ceiling_learnt_under_the_old() {
    let mut run = Run::new(0.1, false);
    run.budget.set_load(1.0);
    for _ in 0..4 {
        run.late();
    }
    assert!(near(run.budget.load(), 0.8));
    run.budget.set_room(0.8);
    let lowered_at = run.at;
    while run.on_time() < 1.0 {
        assert!(run.at - lowered_at < 4000.0, "still held after 4 s");
    }
}

/// `set_load` draws that much from the next frame, kept between the least
/// and the whole, and the budget goes on from there.
#[test]
fn a_load_asked_for_is_kept_between_the_least_and_the_whole() {
    let mut b = Budget::new(0.2);
    for (asked, got) in [(0.5, 0.5), (0.0, 0.2), (-3.0, 0.2), (1.0, 1.0), (40.0, 1.0)] {
        b.set_load(asked);
        assert_eq!(b.load(), got, "asked for {asked}");
        assert_eq!(b.step(1, false, None, PERIOD, PERIOD), got);
    }
    b.set_load(f32::INFINITY);
    assert_eq!(b.load(), 1.0);
    b.set_load(f32::NEG_INFINITY);
    assert_eq!(b.load(), 0.2);
}

/// A load or a room that is not a number is not taken: the load stays a
/// share between the least and the whole, and the clock is still heeded.
#[test]
fn a_load_or_a_room_that_is_not_a_number_is_not_taken() {
    let mut b = Budget::new(0.2);
    b.set_load(0.5);
    b.set_load(f32::NAN);
    assert_eq!(b.load(), 0.5);
    assert_eq!(b.step(1, false, None, PERIOD, PERIOD), 0.5);

    let mut b = Budget::new(0.05);
    b.set_load(1.0);
    b.set_room(f32::NAN);
    // Frame 1 took two whole frames: over any share there is.
    let over = Some(Reading {
        frame: 1,
        ms: 2.0 * PERIOD,
    });
    assert!(
        b.step(2, true, over, PERIOD, PERIOD) < 1.0,
        "the reading was not heeded"
    );
}

/// By the GPU's clock the budget remembers the dearest view lately, fading
/// by half every 10 s: after a dear view, a cheap one does not step the
/// load up to where a frame of the dear view would cost over twice its
/// share; turning back, the load comes down at once.
#[test]
fn a_cheap_view_after_a_dear_one_does_not_step_up_to_a_long_dear_frame() {
    let (period, share) = (10.0, 8.0);
    // The cheap view costs a millisecond whatever the load; the dear view
    // 20 ms more for the whole work.
    let cheap = |_: f32| 1.0;
    let dear = |load: f32| 1.0 + 20.0 * load;
    let mut run = Run::new(0.05, true);
    for _ in 0..2000 {
        let load = run.next(period, period, dear);
        assert!(
            dear(load) <= share * 1.09,
            "{load}: a dear frame over its share"
        );
    }
    let settled = run.budget.load();
    assert!(
        (0.25..=0.35).contains(&settled),
        "the dear view settled at {settled}"
    );

    // The cheap view. The dear view's last reading lands two frames in.
    run.next(period, period, cheap);
    run.next(period, period, cheap);
    let turned_at = run.at;
    let mut held = false;
    for _ in 0..1000 {
        let load = run.next(period, period, cheap);
        let faded = 20.0 * load * (-(run.at - turned_at) / 10_000.0).exp2();
        if load > settled {
            assert!(
                1.0 + faded <= 2.0 * share * 1.02,
                "at {load} the dear view would cost {faded}"
            );
        }
        // Without the memory three steps of half again reach the whole.
        held |= run.at - turned_at > 3500.0 && load < 1.0;
    }
    assert!(
        held,
        "the load reached the whole within 3.5 s of a dear view"
    );
    assert_eq!(
        run.budget.load(),
        1.0,
        "the dear view is forgotten in the end"
    );

    // Back to the dear view at the whole load: down in proportion as soon
    // as the first reading of it lands.
    for _ in 0..3 {
        run.next(period, period, dear);
    }
    let load = run.next(period, period, dear);
    assert!(near(load, share / dear(1.0)), "{load}");
}

/// Whatever numbers come in (no time, negative, infinite, not a number,
/// readings of frames not yet drawn), the load stays a share between the
/// least and the whole and `step` answers with it.
#[test]
fn no_numbers_take_the_load_out_of_its_range() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        0.0,
        -1.0,
        1e-30,
        1e30,
        f32::MAX,
    ];
    let mut dice = Dice::seeded(31);
    for round in 0..300 {
        let least = [0.05, 0.3, 1.0][round % 3];
        let mut b = Budget::new(least);
        let mut frame = 0;
        let number = |dice: &mut Dice, usual: f32| {
            if dice.once_in(5) {
                odd[dice.below(odd.len() as u64) as usize]
            } else {
                usual * dice.between(0.0, 3.0)
            }
        };
        for _ in 0..200 {
            frame += dice.below(3);
            let reading = (!dice.once_in(3)).then(|| Reading {
                frame: (frame + dice.below(5)).saturating_sub(3),
                ms: number(&mut dice, PERIOD),
            });
            match dice.below(12) {
                0 => b.set_load(number(&mut dice, 1.0)),
                1 => b.set_room(number(&mut dice, 1.0)),
                _ => {}
            }
            let (wall, period) = (number(&mut dice, PERIOD), number(&mut dice, PERIOD));
            let load = b.step(frame, dice.once_in(2), reading, wall, period);
            assert!((least..=1.0).contains(&load), "{load} of {least}..1");
            assert_eq!(load, b.load());
        }
    }
}
