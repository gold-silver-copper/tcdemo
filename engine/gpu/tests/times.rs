//! `Times`: the middle, the slow end and the worst of each name's last
//! values, and the overlay line. Values are passed in; no clock is read.

mod dice;

use dice::Dice;
use gpu::{Stat, Times};

/// Nothing recorded: no numbers, no names, an empty line.
#[test]
fn a_recorder_with_nothing_in_it_says_nothing() {
    let times = Times::new(8);
    assert_eq!(times.stat("draw"), None);
    assert_eq!(times.stats().count(), 0);
    assert_eq!(times.line(), "");
}

/// One value is its own middle, slow end and worst.
#[test]
fn one_value_is_all_three_numbers() {
    let mut times = Times::new(8);
    times.push("draw", 2.5);
    let all = Stat {
        p50: 2.5,
        p95: 2.5,
        worst: 2.5,
    };
    assert_eq!(times.stat("draw"), Some(all));
    assert_eq!(times.stat("gpu"), None);
}

/// Of 1..=100 in any order the numbers are the nearest ranks: the middle
/// is the value half-way along the 99 steps of the sorted list (step 49.5,
/// rounded up to 50: the value 51), the slow end the one 0.95 of the way
/// (step 94.05, so 94: the value 95), the worst 100.
#[test]
fn the_numbers_of_one_to_a_hundred_are_the_middle_the_95th_and_the_last() {
    let mut times = Times::new(200);
    // 37 and 100 share no factor: every number from 1 to 100, shuffled.
    for i in 0..100u32 {
        times.push("frame", (i * 37 % 100 + 1) as f32);
    }
    let Some(s) = times.stat("frame") else {
        panic!("nothing under frame");
    };
    assert_eq!((s.p50, s.p95, s.worst), (51.0, 95.0, 100.0));
    // Of two values the middle is the larger (half a step rounds up).
    let mut two = Times::new(8);
    two.push("draw", 0.5);
    two.push("draw", 1.5);
    assert_eq!(two.line(), "ms p50/p95/worst: draw 1.50/1.50/1.50");
}

/// Whatever is pushed: each number is one of the values still kept, the
/// middle is no more than the slow end, which is no more than the worst,
/// and the worst is the largest kept. Only the last `window` values count.
#[test]
fn the_numbers_are_ordered_and_come_from_the_last_window_of_values() {
    let mut dice = Dice::seeded(21);
    for _ in 0..200 {
        let window = 1 + dice.below(40) as usize;
        let mut times = Times::new(window);
        let mut pushed = Vec::new();
        for _ in 0..1 + dice.below(120) {
            let ms = dice.between(0.0, 50.0);
            times.push("pass", ms);
            pushed.push(ms);
            let kept = &pushed[pushed.len().saturating_sub(window)..];
            let Some(s) = times.stat("pass") else {
                panic!("nothing under pass");
            };
            assert!(s.p50 <= s.p95 && s.p95 <= s.worst, "{s:?}");
            assert_eq!(s.worst, kept.iter().copied().fold(0.0, f32::max));
            assert!(
                kept.contains(&s.p50) && kept.contains(&s.p95),
                "{s:?} of {kept:?}"
            );
            // Half the values are no more than the middle, most no more
            // than the slow end.
            let within =
                |v: f32| kept.iter().filter(|k| **k <= v).count() as f32 / kept.len() as f32;
            assert!(within(s.p50) >= 0.5, "{s:?} of {kept:?}");
            assert!(within(s.p95) >= 0.9, "{s:?} of {kept:?}");
        }
    }
}

/// Values that repeat (and a NaN, which sorts past every number) come and
/// go: the numbers are always those of the last `window` values sorted.
#[test]
fn repeated_values_leave_the_window_one_at_a_time() {
    let mut dice = Dice::seeded(5);
    for window in [1, 2, 3, 7, 30] {
        let mut times = Times::new(window);
        let mut pushed = Vec::new();
        for k in 0..300 {
            let ms = if k % 37 == 36 {
                f32::NAN
            } else {
                dice.below(4) as f32
            };
            times.push("pass", ms);
            pushed.push(ms);
            let mut kept = pushed[pushed.len().saturating_sub(window)..].to_vec();
            kept.sort_by(f32::total_cmp);
            let at = |p: f32| kept[((kept.len() - 1) as f32 * p).round() as usize];
            let Some(s) = times.stat("pass") else {
                panic!("nothing under pass");
            };
            let same = |a: f32, b: f32| a == b || (a.is_nan() && b.is_nan());
            assert!(
                same(s.p50, at(0.5)) && same(s.p95, at(0.95)) && same(s.worst, at(1.0)),
                "{s:?} of {kept:?}"
            );
        }
    }
}

/// A slow frame leaves the window after `window` more values.
#[test]
fn a_spike_is_forgotten_once_it_leaves_the_window() {
    let mut times = Times::new(10);
    times.push("frame", 90.0);
    for i in 0..10 {
        assert_eq!(
            times.stat("frame").map(|s| s.worst),
            Some(90.0),
            "after {i}"
        );
        times.push("frame", 1.0);
    }
    assert_eq!(times.stat("frame").map(|s| s.worst), Some(1.0));
}

/// A window of none keeps one value: the last.
#[test]
fn a_window_of_none_keeps_the_last_value() {
    let mut times = Times::new(0);
    times.push("frame", 7.0);
    times.push("frame", 3.0);
    assert_eq!(
        times.stat("frame").map(|s| (s.p50, s.worst)),
        Some((3.0, 3.0))
    );
}

/// Names keep the order they first came in, each with its own values, and
/// the line shows every one to a hundredth of a millisecond.
#[test]
fn the_line_names_everything_in_the_order_it_first_came() {
    let mut times = Times::new(4);
    times.push("draw", 0.5);
    times.push("gpu", 3.0);
    times.push("draw", 0.25);
    times.push("march", 2.2);
    times.push("draw", 1.0);
    let names: Vec<_> = times.stats().map(|(name, _)| name).collect();
    assert_eq!(names, ["draw", "gpu", "march"]);
    assert_eq!(
        times.line(),
        "ms p50/p95/worst: draw 0.50/1.00/1.00  gpu 3.00/3.00/3.00  march 2.20/2.20/2.20"
    );
    // By hand: draw's three values in order are 0.25, 0.5, 1.0, so the
    // middle is 0.5 and the slow end and the worst are 1.0.
    let draw = Stat {
        p50: 0.5,
        p95: 1.0,
        worst: 1.0,
    };
    let all: Vec<_> = times.stats().collect();
    assert_eq!(all.first(), Some(&("draw", draw)));
    assert_eq!(times.stat("draw"), Some(draw));
    assert_eq!(
        times.stat("gpu").map(|s| (s.p50, s.p95, s.worst)),
        Some((3.0, 3.0, 3.0))
    );
}

/// `clear` forgets every name and value; what comes after starts afresh.
#[test]
fn clearing_forgets_every_name() {
    let mut times = Times::new(4);
    times.push("draw", 5.0);
    times.push("gpu", 6.0);
    times.clear();
    assert_eq!(times.line(), "");
    assert_eq!(times.stat("draw"), None);
    times.push("gpu", 1.0);
    assert_eq!(
        times.stats().map(|(n, s)| (n, s.worst)).collect::<Vec<_>>(),
        [("gpu", 1.0)]
    );
}
