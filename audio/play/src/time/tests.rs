//! The clock is two numbers anyone may read; marks arrive in order, each
//! only once the device has passed it, and a full ring refuses, not waits.

use super::*;

#[test]
fn a_clock_says_what_it_was_last_told_to_every_holder() {
    let clock = Clock::new();
    assert_eq!((clock.now(), clock.rendering()), (0, 0));
    let other = clock.clone();
    clock.tell_now(7);
    clock.tell_rendering(u64::MAX);
    assert_eq!((other.now(), other.rendering()), (7, u64::MAX));
    other.tell_now(3);
    assert_eq!(clock.now(), 3, "the last said holds, earlier or not");
    assert_eq!(clock.rendering(), u64::MAX, "each number is its own");
}

#[test]
fn marks_are_taken_in_order_and_only_once_the_frame_is_past_them() {
    let (mut marker, mut marks) = marks::<&str>(8);
    assert_eq!(marks.next(), None);
    assert_eq!(marks.before(u64::MAX), None);
    for (frame, what) in [(10, "a"), (10, "b"), (25, "c")] {
        assert!(marker.mark(frame, what));
    }
    assert_eq!(marks.next(), Some(10));
    assert_eq!(
        marks.before(10),
        None,
        "a mark at the frame is not before it"
    );
    assert_eq!(marks.next(), Some(10), "looking takes nothing");
    assert_eq!(marks.before(11), Some((10, "a")));
    assert_eq!(marks.before(11), Some((10, "b")));
    assert_eq!(marks.before(11), None);
    assert_eq!(marks.next(), Some(25));
    assert_eq!(marks.before(u64::MAX), Some((25, "c")));
    assert_eq!(marks.next(), None);
}

#[test]
fn a_mark_with_no_room_is_refused_and_the_ones_written_are_kept() {
    let (mut marker, mut marks) = marks::<u32>(3);
    let taken: Vec<bool> = (0..5).map(|i| marker.mark(i, i as u32)).collect();
    assert_eq!(taken, [true, true, true, false, false]);
    assert_eq!(marks.before(100), Some((0, 0)));
    assert!(marker.mark(9, 9), "room again once one is taken");
    let rest: Vec<_> = std::iter::from_fn(|| marks.before(100)).collect();
    assert_eq!(rest, [(1, 1), (2, 2), (9, 9)]);
}

#[test]
fn a_mark_for_a_reader_that_is_gone_is_refused() {
    let (mut marker, marks) = marks::<u8>(4);
    drop(marks);
    assert!(!marker.mark(1, 1));
}

#[test]
fn marks_cross_threads_whole_and_in_order() {
    let (mut marker, mut marks) = marks::<u64>(16);
    let writer = std::thread::spawn(move || {
        let mut frame = 0u64;
        while frame < 2000 {
            if marker.mark(frame, frame * 3) {
                frame += 1;
            } else {
                std::thread::yield_now();
            }
        }
    });
    let mut want = 0u64;
    while want < 2000 {
        match marks.before(u64::MAX) {
            Some((frame, what)) => {
                assert_eq!((frame, what), (want, want * 3));
                want += 1;
            }
            None => std::thread::yield_now(),
        }
    }
    writer.join().unwrap();
    assert_eq!(marks.next(), None);
}
