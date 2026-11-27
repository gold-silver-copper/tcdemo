//! `Budget` against a model GPU and display, over every kind of machine:
//! GPUs from fast to forty times too slow, readings one to eight frames
//! late, displays of 30 to 144 Hz, with vsync and without. The model says
//! what load fits (`fits`), and the budget must find it. Every time is a
//! number passed to `Budget::step`: no clock is read.

use gpu::{Budget, Reading};

/// What the budget's docs say: a frame is late past 1.1 of its period, a
/// step up without a GPU clock is a tenth, and by the clock at most half
/// again.
const LATE: f32 = 1.1;
const STEP: f32 = 1.1;
const STEP_MOST: f32 = 1.5;

/// A model GPU: a frame at `load` costs `fixed + whole * load` ms.
#[derive(Clone, Copy, Debug)]
struct Model {
    fixed: f32,
    whole: f32,
    /// With a GPU clock, one frame is timed at a time and its reading
    /// lands this many frames later, as [`FrameClock`]'s do.
    lag: Option<u64>,
    /// The display holds a frame to a whole number of its periods.
    vsync: bool,
    period: f32,
}

struct Run {
    /// Each frame's load, GPU time and time on the wall.
    frames: Vec<(f32, f32, f32)>,
}

impl Run {
    fn late(&self, from: usize, period: f32) -> usize {
        let late = |f: &&(f32, f32, f32)| f.2 > period * LATE;
        self.frames.iter().skip(from).filter(late).count()
    }
    fn loads(&self, from: usize) -> (f32, f32) {
        let loads = self.frames.iter().skip(from).map(|f| f.0);
        loads.fold((f32::MAX, 0.0), |(lo, hi), l| (lo.min(l), hi.max(l)))
    }
}

/// `frames` frames of `model` under `budget`; `cost(i)` scales frame
/// `i`'s cost (a view that gets dearer, noise, a hitch on the wall).
fn run(budget: &mut Budget, m: Model, frames: u64, cost: impl Fn(u64) -> (f32, f32)) -> Run {
    let mut flight: Option<(u64, Reading)> = None;
    let mut reading = None;
    let mut wall = m.period;
    let mut out = Vec::new();
    for i in 1..=frames {
        if let Some((_, r)) = flight.take_if(|(lands, _)| *lands <= i) {
            reading = Some(r);
        }
        let load = budget.step(i - 1, m.lag.is_some(), reading, wall, m.period);
        let (dearer, hitch) = cost(i);
        let ms = (m.fixed + m.whole * load) * dearer;
        if let (Some(lag), None) = (m.lag, flight) {
            flight = Some((i + lag, Reading { frame: i, ms }));
        }
        wall = if m.vsync {
            (ms / m.period).ceil().max(1.0) * m.period
        } else {
            ms.max(m.period * 0.5)
        } + hitch;
        out.push((load, ms, wall));
    }
    Run { frames: out }
}

/// The frames `m`'s display shows in `s` seconds.
fn secs(m: Model, s: f32) -> u64 {
    (s * 1000.0 / m.period) as u64
}

fn plain(_: u64) -> (f32, f32) {
    (1.0, 0.0)
}

const PERIODS: [f32; 4] = [6.94, 16.67, 20.0, 33.33];

/// Every model GPU with a clock: fast to forty times too slow, its
/// readings one to eight frames late, on displays of 30 to 144 Hz.
fn clocked() -> impl Iterator<Item = Model> {
    let costs = [0.02, 0.3, 0.9, 2.5, 12.0, 40.0];
    PERIODS.into_iter().flat_map(move |period| {
        costs.into_iter().flat_map(move |k| {
            [1, 2, 4, 8].into_iter().flat_map(move |lag| {
                [false, true].map(|vsync| Model {
                    fixed: 0.05 * period,
                    whole: k * period,
                    lag: Some(lag),
                    vsync,
                    period,
                })
            })
        })
    })
}

const LEAST: f32 = 0.02;

/// The most load that keeps `m`'s GPU within 0.8 of a frame.
fn fits(m: Model) -> f32 {
    ((0.8 * m.period - m.fixed) / m.whole).clamp(LEAST, 1.0)
}

#[test]
fn it_begins_at_the_least_and_a_step_up_is_at_most_half_again() {
    for m in clocked() {
        let r = run(&mut Budget::new(LEAST), m, secs(m, 30.0), plain);
        assert_eq!(r.frames.first().map(|f| f.0), Some(LEAST), "{m:?}");
        for pair in r.frames.windows(2) {
            if let [a, b] = pair {
                assert!(b.0 <= a.0 * STEP_MOST * 1.001, "{m:?}: {} to {}", a.0, b.0);
            }
        }
    }
}

/// By the GPU's clock, whatever its readings' delay: the load settles
/// near the most that fits, stays there, and no frame's GPU time is
/// over its share by more than a step.
#[test]
fn with_a_gpu_clock_the_load_settles_at_what_fits_the_frame() {
    for m in clocked() {
        let r = run(&mut Budget::new(LEAST), m, secs(m, 60.0), plain);
        let (lo, hi) = r.loads(secs(m, 40.0) as usize);
        let fits = fits(m);
        assert!(
            lo >= fits * 0.8 && hi <= fits * 1.02,
            "{m:?}: {lo} to {hi}, {fits} fits"
        );
        let over = |f: &&(f32, f32, f32)| f.1 > 0.8 * m.period * 1.1 && f.0 > LEAST;
        assert_eq!(r.frames.iter().filter(over).count(), 0, "{m:?}");
    }
}

/// The bug of a control that takes the clock's latest reading on every
/// frame: a view that turns four times dearer is answered once for each
/// reading of a frame drawn since the last answer, so the load comes
/// down to what fits and not, reading by stale reading, far under it;
/// and within two readings' time (what of a frame's cost does not
/// shrink with the load takes a second answer).
#[test]
fn a_reading_from_before_a_change_is_not_acted_on() {
    for m in clocked().filter(|m| fits(*m) >= 4.0 * LEAST && fits(*m) < 1.0) {
        let turn = secs(m, 40.0);
        let dearer = |i| (if i > turn { 4.0 } else { 1.0 }, 0.0);
        let r = run(&mut Budget::new(LEAST), m, turn + 400, dearer);
        let turn = turn as usize;
        let before = r.loads(turn - 100).1;
        let (lo, _) = r.loads(turn);
        assert!(
            lo >= before / 4.0 * 0.45,
            "{m:?}: from {before} down to {lo}"
        );
        let lag = m.lag.unwrap_or(0) as usize;
        let over = |f: &&(f32, f32, f32)| f.1 > 0.8 * m.period * 1.1;
        let long = r.frames.iter().skip(turn).filter(over).count();
        assert!(long <= 4 * lag + 8, "{m:?}: {long} frames over");
    }
}

/// Without a GPU clock, under vsync or not, on any display: the load
/// climbs to near what holds the display's rate (a 50 Hz display's
/// frames are not late for being slower than 60), and late frames are
/// rare once it has.
#[test]
fn without_a_gpu_clock_the_load_probes_up_to_what_the_display_holds() {
    for period in PERIODS {
        for k in [0.02, 0.5, 0.9, 2.5, 12.0] {
            for vsync in [false, true] {
                let m = Model {
                    fixed: 0.05 * period,
                    whole: k * period,
                    lag: None,
                    vsync,
                    period,
                };
                let frames = (240_000.0 / period) as u64;
                let r = run(&mut Budget::new(LEAST), m, frames, plain);
                let from = frames as usize / 2;
                // On time is up to 1.1 periods without vsync, one with.
                let holds = ((if vsync { 1.0 } else { LATE } * period - m.fixed) / m.whole)
                    .clamp(LEAST, 1.0);
                let (lo, hi) = r.loads(from);
                assert!(
                    lo >= holds * 0.6 && hi <= holds * STEP * 1.01,
                    "{m:?}: {lo} to {hi}, {holds} holds"
                );
                let late = r.late(from, period);
                assert!(late * 50 <= frames as usize - from, "{m:?}: {late} late");
            }
        }
    }
}

/// A GPU clock that reads next to nothing (a driver's that times only
/// part of the work) cannot grow the load past what the frames hold.
#[test]
fn a_gpu_clock_reading_nothing_is_held_by_the_frames_time() {
    let m = Model {
        fixed: 1.0,
        whole: 40.0,
        lag: None,
        vsync: true,
        period: 16.67,
    };
    let mut budget = Budget::new(LEAST);
    let mut wall = m.period;
    let mut late = 0;
    for i in 1..=6000u64 {
        let nothing = Some(Reading {
            frame: i - 1,
            ms: 0.01,
        });
        let load = budget.step(i - 1, true, nothing, wall, m.period);
        wall = ((m.fixed + m.whole * load) / m.period).ceil() * m.period;
        late += u32::from(i > 3000 && wall > m.period * LATE);
    }
    assert!(
        budget.load() > 0.2 && budget.load() < 0.4,
        "{}",
        budget.load()
    );
    assert!(late < 60, "{late} late frames");
}

/// One slow frame (a shader compiling, a window dragged) is not the GPU
/// being slow.
#[test]
fn one_hitch_changes_nothing() {
    for lag in [None, Some(2)] {
        let m = Model {
            fixed: 1.0,
            whole: 6.0,
            lag,
            vsync: true,
            period: 16.67,
        };
        let hitch = |i| (1.0, if i % 600 == 0 { 300.0 } else { 0.0 });
        let r = run(&mut Budget::new(LEAST), m, 6000, hitch);
        assert_eq!(r.loads(4500), (1.0, 1.0), "{m:?}");
    }
}

/// A player's choice: less room for the GPU is a lower load, the load
/// asked for is drawn at once, and the budget goes on from it.
#[test]
fn room_and_load_can_be_set() {
    let m = Model {
        fixed: 1.0,
        whole: 30.0,
        lag: Some(2),
        vsync: false,
        period: 16.67,
    };
    let settled = |room: f32| {
        let mut b = Budget::new(LEAST);
        b.set_room(room);
        run(&mut b, m, 6000, plain);
        b.load()
    };
    assert!(settled(0.5) < settled(0.7) && settled(0.7) < settled(0.9));
    let mut b = Budget::new(LEAST);
    b.set_load(0.9);
    assert_eq!(b.load(), 0.9);
    let r = run(&mut b, m, 3000, plain);
    assert!(r.loads(1500).1 < 0.45, "{}", b.load());
    assert!(
        b.used().is_some_and(|u| u > 0.6 && u < 0.9),
        "{:?}",
        b.used()
    );
    assert_eq!(Budget::new(0.0).load(), 1.0, "no least: the whole");
}

/// A device that keeps time but whose clock is never begun (or reads
/// nothing back) says nothing: late frames still bring the load down,
/// once they have waited long enough for a reading.
#[test]
fn late_frames_count_when_the_gpu_clock_stands_still() {
    let mut b = Budget::new(LEAST);
    b.set_load(1.0);
    for _ in 0..600 {
        b.step(0, true, None, 50.0, 16.67);
    }
    assert!(b.load() < 0.5, "{}", b.load());
}

/// Frames 300 ms apart on a game's 200 ms timer are late (a game's own
/// frame time stops at 100 ms and would call them on time): the load comes
/// down, never up. (That `Budget::frame` passes the whole 300 ms on is
/// tried beside `Budget::wall`.)
#[test]
fn frames_longer_than_their_period_bring_the_load_down_and_never_up() {
    let mut b = Budget::new(LEAST);
    b.set_load(0.5);
    let mut loads = vec![b.step(0, false, None, 0.0, 200.0)];
    for _ in 0..40 {
        loads.push(b.step(0, false, None, 300.0, 200.0));
    }
    assert!(loads.is_sorted_by(|a, b| b <= a), "{loads:?}");
    assert!(b.load() < 0.5, "{}", b.load());
}

/// A step up leaves most of the room it was shown: the frame that
/// changes the load costs more than the ones after it. From 10.3 ms of
/// a 13.3 ms share (fractal surf's title on a GTX 1060) the first step
/// is under a tenth, where filling the room made that frame 18 ms.
#[test]
fn a_step_up_goes_a_quarter_of_the_way_into_the_room() {
    let mut b = Budget::new(0.1);
    let mut loads = vec![b.load()];
    for i in 1..=200u64 {
        let reading = Reading {
            frame: i,
            ms: 10.3 * b.load() / 0.1,
        };
        loads.push(b.step(i, true, Some(reading), 16.67, 16.67));
    }
    assert!(b.load() > 0.1, "it steps up");
    for w in loads.windows(2) {
        if let [a, b] = w {
            assert!(*b <= a * 1.08, "{a} to {b}");
        }
    }
}

/// Without a GPU clock, under vsync, frames that hover about late (one
/// late, one on time, never four late in a row) bring the load down,
/// on any display: once settled, late frames are rare, where counting
/// only late frames in a row left every other frame late for good.
#[test]
fn frames_that_hover_about_late_bring_the_load_down() {
    for period in PERIODS {
        let m = Model {
            fixed: 0.05 * period,
            whole: 2.5 * period,
            lag: None,
            vsync: true,
            period,
        };
        let hover = |i: u64| (if i.is_multiple_of(2) { 0.8 } else { 1.2 }, 0.0);
        let frames = secs(m, 240.0);
        let r = run(&mut Budget::new(LEAST), m, frames, hover);
        let from = frames as usize / 2;
        let late = r.late(from, period);
        assert!(late * 50 <= frames as usize - from, "{m:?}: {late} late");
        let (lo, _) = r.loads(from);
        let holds = (period / 1.2 - m.fixed) / m.whole;
        assert!(lo >= holds * 0.5, "{m:?}: down to {lo}, {holds} holds");
    }
}

/// With a GPU clock reading next to nothing, frames that hover about
/// late on the wall (every other one a period long again) bring the
/// load down too, as late frames in a row do: no reading explains them.
#[test]
fn frames_that_hover_about_late_count_with_a_gpu_clock_too() {
    for period in PERIODS {
        let m = Model {
            fixed: 0.01 * period,
            whole: 0.02 * period,
            lag: Some(2),
            vsync: true,
            period,
        };
        let mut budget = Budget::new(LEAST);
        budget.set_load(1.0);
        let hover = |i: u64| (1.0, if i.is_multiple_of(2) { period } else { 0.0 });
        let r = run(&mut budget, m, secs(m, 5.0), hover);
        let (lo, _) = r.loads(0);
        assert!(lo < 0.9, "{m:?}: the load stayed at {lo}");
    }
}

/// By the GPU's clock, under vsync: a view ten times dearer for 20 s,
/// five cheap seconds (where the load climbs, half again a second),
/// then the dear view again. The frames turning back cost at most three
/// times their share, where climbing freely made them four times (each
/// model's fixed cost is small: what makes a view dear is its work).
#[test]
fn turning_back_to_a_dear_view_is_no_long_frame() {
    let dear_fits = |m: Model| (0.8 * m.period - 10.0 * m.fixed) / (10.0 * m.whole);
    let models = clocked()
        .map(|m| Model {
            fixed: 0.01 * m.period,
            ..m
        })
        .filter(|m| m.vsync && dear_fits(*m) >= LEAST * 1.5 && dear_fits(*m) < 0.15);
    let mut seen = 0;
    for m in models {
        seen += 1;
        let (cheap, back) = (secs(m, 20.0), secs(m, 25.0));
        let view = |i| (if i > cheap && i <= back { 1.0 } else { 10.0 }, 0.0);
        let r = run(&mut Budget::new(LEAST), m, back + secs(m, 5.0), view);
        let (_, high) = r.loads(back as usize - secs(m, 1.0) as usize);
        assert!(high > dear_fits(m) * 2.0, "{m:?}: it climbs, to {high}");
        let back = back as usize;
        let worst = r.frames.iter().skip(back).fold(0.0f32, |w, f| w.max(f.1));
        let share = 0.8 * m.period;
        assert!(
            worst <= 3.0 * share,
            "{m:?}: {worst} ms of a {share} ms share"
        );
    }
    assert!(seen >= 12, "{seen} models");
}
