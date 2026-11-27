//! The output's promises, held on the stand-in device: a source runs on a
//! zeroed buffer until it says it is done; a lost device is opened again
//! with the same source, a bounded number of times; and what a device that
//! wants another rate or shape is fed stays the source's sound, in range,
//! from buffers set aside before the stream began.

use super::test_device::{Remote, stream, until};
use super::*;
use std::sync::atomic::AtomicUsize;

/// A source whose every frame is its own number (left) and minus it
/// (right), scaled by `scale`; it counts the frames it has made in `made`.
fn ramp(scale: f32, made: &Arc<AtomicUsize>) -> impl FnMut(&mut [f32]) -> bool + Send + 'static {
    let made = Arc::clone(made);
    move |out: &mut [f32]| {
        for frame in out.chunks_mut(2) {
            let n = made.fetch_add(1, Ordering::SeqCst) as f32 * scale;
            frame[0] += n;
            frame[1] -= n;
        }
        true
    }
}

fn feed(from: u32, source: Source) -> Feed {
    Feed {
        source,
        shared: Arc::new(Shared {
            state: AtomicU8::new(State::Playing as u8),
            broken: AtomicBool::new(false),
            done: AtomicBool::new(false),
            latency: AtomicU64::new(0),
        }),
        from: f64::from(from),
        to: f64::from(from),
        have: Vec::with_capacity(HAVE),
        at: 0.0,
    }
}

#[test]
fn a_source_plays_until_it_says_it_is_done_and_never_again() {
    let remote = Remote::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&calls);
    let out = stream(&remote, 44_100, move |buf: &mut [f32]| {
        assert!(buf.iter().all(|s| *s == 0.0), "the buffer comes zeroed");
        buf.fill(0.5);
        seen.fetch_add(1, Ordering::SeqCst) < 2
    })
    .expect("the stand-in device opens");
    assert_eq!(out.state(), State::Playing);
    assert_eq!(out.latency(), None, "the device has not said");
    assert_eq!(remote.opens(), 1);

    for _ in 0..3 {
        // Whatever the device's buffer held, the source starts on silence
        // (it asserts so above) and the device gets the source's sound.
        let mut dirty = [1.0f32; 32];
        remote.pull_into(&mut dirty);
        assert_eq!(dirty, [0.5; 32]);
    }
    // The third call returned false: its sound was the last, and what a
    // finished source leaves in the device's buffer is silence, not what
    // was there.
    let mut dirty = [1.0f32; 32];
    remote.pull_into(&mut dirty);
    assert_eq!(dirty, [0.0; 32]);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        3,
        "a finished source is left alone"
    );
    assert!(
        until(|| out.state() == State::Done),
        "the output says it is done"
    );
    assert_eq!(remote.pull(16), [0.0; 32]);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert_eq!(remote.opens(), 1);
    assert_eq!(
        out.clone().state(),
        State::Done,
        "a clone asks the same output"
    );
}

#[test]
fn a_device_that_refuses_gives_no_output_and_the_source_never_runs() {
    let remote = Remote::default();
    remote.refuse(true);
    let ran = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&ran);
    let out = stream(&remote, 44_100, move |_: &mut [f32]| {
        flag.store(true, Ordering::SeqCst);
        true
    });
    assert!(out.is_none());
    assert_eq!(remote.pull(8), [0.0; 16]);
    assert!(!ran.load(Ordering::SeqCst));
    assert_eq!(remote.opens(), 1, "opening is tried once, not again");
}

#[test]
fn a_lost_device_is_opened_again_with_the_same_source() {
    let remote = Remote::default();
    let made = Arc::new(AtomicUsize::new(0));
    let out = stream(&remote, 44_100, ramp(1.0, &made)).unwrap();
    assert_eq!(remote.pull(2), [0.0, 0.0, 1.0, -1.0]);

    remote.lose();
    assert!(until(|| remote.opens() == 2), "the device is opened again");
    assert!(
        until(|| out.state() == State::Playing),
        "the output plays again"
    );
    // The source goes on from where it was: nothing replayed, nothing new.
    assert_eq!(remote.pull(2), [2.0, -2.0, 3.0, -3.0]);
}

#[test]
fn a_device_that_stays_away_is_tried_a_bounded_number_of_times() {
    let remote = Remote::default();
    let made = Arc::new(AtomicUsize::new(0));
    let out = stream(&remote, 44_100, ramp(1.0, &made)).unwrap();
    remote.pull(4);
    remote.refuse(true);
    remote.lose();
    // On its way it says so: playing, being opened again, failed, in that
    // order and nothing else (a watcher that is starved may miss a state,
    // never see one out of turn).
    let mut seen = vec![out.state()];
    let failed = until(|| {
        let now = out.state();
        if seen.last() != Some(&now) {
            seen.push(now);
        }
        now == State::Failed
    });
    assert!(failed, "the output gives up");
    let order = [State::Playing, State::Reopening, State::Failed];
    let places: Vec<_> = seen
        .iter()
        .map(|s| order.iter().position(|o| o == s))
        .collect();
    assert!(places.iter().all(Option::is_some), "{seen:?}");
    assert!(places.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
    assert_eq!(remote.opens(), 1 + TRIES as usize);
    assert_eq!(remote.pull(4), [0.0; 8], "a failed output is silent");
    assert_eq!(made.load(Ordering::SeqCst), 4, "and its source is not run");

    // Failed is for good: a device that would open now is not asked.
    remote.refuse(false);
    remote.lose();
    assert_eq!(out.state(), State::Failed);
    assert_eq!(remote.opens(), 1 + TRIES as usize);
}

#[test]
fn a_device_that_comes_back_within_the_tries_plays_on() {
    let remote = Remote::default();
    let made = Arc::new(AtomicUsize::new(0));
    let out = stream(&remote, 44_100, ramp(1.0, &made)).unwrap();
    remote.pull(1);
    remote.refuse(true);
    remote.lose();
    assert!(until(|| remote.opens() >= 2), "a try has been refused");
    assert_ne!(out.state(), State::Playing);
    remote.refuse(false);
    assert!(
        until(|| out.state() == State::Playing),
        "the output plays again"
    );
    assert!(remote.opens() <= 1 + TRIES as usize);
    assert_eq!(remote.pull(1), [1.0, -1.0], "with the source it had");
}

#[test]
fn every_state_survives_the_number_it_is_kept_as() {
    for s in [State::Playing, State::Reopening, State::Failed, State::Done] {
        assert_eq!(State::from_u8(s as u8), s);
    }
}

#[test]
fn muted_there_is_no_output_and_the_source_never_runs() {
    // The gate and every automated run set GAMETA_MUTE; without it this
    // would open the machine's real device, which no test may do.
    if std::env::var_os("GAMETA_MUTE").is_none() {
        return;
    }
    let ran = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&ran);
    let out = super::stream(44_100, move |_: &mut [f32]| {
        flag.store(true, Ordering::SeqCst);
        true
    });
    assert!(out.is_none());
    assert!(!ran.load(Ordering::SeqCst));
}

#[test]
fn at_the_devices_own_rate_the_resampler_changes_nothing() {
    let made = Arc::new(AtomicUsize::new(0));
    let mut f = feed(48_000, Box::new(ramp(1e-4, &made)));
    f.restart(48_000);
    let mut n = 0usize;
    for frames in [1, 7, 256, 3, 1024, 0, 5] {
        let mut out = vec![9.0f32; frames * 2];
        f.fill(&mut out, 2);
        for frame in out.chunks(2) {
            let want = n as f32 * 1e-4;
            assert_eq!(frame, [want, -want], "frame {n}");
            n += 1;
        }
    }
}

#[test]
fn resampled_sound_is_the_sources_at_the_devices_rate() {
    // A ramp is a straight line, which linear resampling keeps exactly:
    // device frame n must be the source's value at n * from / to, across
    // callbacks of any size.
    let scale = 1e-5f32;
    for (from, to) in [
        (44_100, 48_000),
        (44_100, 96_000),
        (44_100, 22_050),
        (44_100, 8_000),
        (48_000, 44_100),
        (44_100, 192_000),
    ] {
        let made = Arc::new(AtomicUsize::new(0));
        let mut f = feed(from, Box::new(ramp(scale, &made)));
        f.restart(to);
        let step = f64::from(from) / f64::from(to);
        let (mut n, mut size) = (0usize, 1usize);
        while n < 6000 {
            let mut out = vec![9.0f32; size * 2];
            f.fill(&mut out, 2);
            for frame in out.chunks(2) {
                let want = (n as f64 * step) as f32 * scale;
                assert!(
                    (frame[0] - want).abs() < 2e-5 && (frame[1] + want).abs() < 2e-5,
                    "{from} -> {to}, frame {n}: {frame:?}, wanted {want}"
                );
                n += 1;
            }
            size = (size * 7 + 3) % 613;
        }
        // The source was asked for about what the device played, no more
        // than a callback's worth ahead.
        let used = (n as f64 * step) as usize;
        let rendered = made.load(Ordering::SeqCst);
        assert!(
            rendered >= used && rendered <= used + 613 * 5 + 4,
            "{from} -> {to}: {rendered} rendered for {used}"
        );
        assert_eq!(
            f.have.capacity(),
            HAVE,
            "the buffer set aside is the one used"
        );
    }
}

#[test]
fn every_shape_of_device_frame_gets_left_right_and_silence_past_them() {
    for channels in [1usize, 2, 3, 6] {
        let mut f = feed(
            44_100,
            Box::new(|out: &mut [f32]| {
                for frame in out.chunks_mut(2) {
                    frame[0] = 0.5;
                    frame[1] = -0.25;
                }
                true
            }),
        );
        f.restart(44_100);
        let mut out = vec![9.0f32; 64 * channels];
        f.fill(&mut out, channels);
        for frame in out.chunks(channels) {
            match frame {
                [mono] => assert_eq!(*mono, 0.125, "mono is the mean"),
                [l, r, rest @ ..] => {
                    assert_eq!((*l, *r), (0.5, -0.25));
                    assert!(
                        rest.iter().all(|s| *s == 0.0),
                        "{channels} channels: {frame:?}"
                    );
                }
                [] => panic!("a frame has a channel"),
            }
        }
    }
    // A device that says it has no channels is treated as mono, not divided by.
    let mut f = feed(44_100, Box::new(|_: &mut [f32]| true));
    f.fill(&mut [0.0f32; 4], 0);
}

#[test]
fn integer_devices_get_the_same_sound_in_their_own_numbers() {
    let source = || -> Source {
        Box::new(|out: &mut [f32]| {
            for frame in out.chunks_mut(2) {
                frame[0] = 1.0;
                frame[1] = -1.0;
            }
            true
        })
    };
    let mut f = feed(44_100, source());
    let mut signed = [1i16; 6];
    f.fill(&mut signed, 3);
    assert_eq!(signed[2], 0, "the third channel is silent");
    assert!(
        signed[0] >= i16::MAX - 1 && signed[1] <= i16::MIN + 1,
        "{signed:?}"
    );

    let mut f = feed(44_100, source());
    let mut unsigned = [1u16; 6];
    f.fill(&mut unsigned, 3);
    assert_eq!(unsigned[2], 32768, "unsigned silence is the middle");
    assert!(
        unsigned[0] >= u16::MAX - 1 && unsigned[1] <= 1,
        "{unsigned:?}"
    );
}

#[test]
fn what_reaches_a_resampled_device_is_within_full_scale() {
    let mut loud = 0u32;
    let mut f = feed(
        44_100,
        Box::new(move |out: &mut [f32]| {
            for s in out {
                loud = loud.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *s = (loud >> 8) as f32 / (1 << 24) as f32 * 40.0 - 20.0;
            }
            true
        }),
    );
    f.restart(48_000);
    let mut out = vec![0.0f32; 4096];
    f.fill(&mut out, 2);
    assert!(out.iter().all(|s| (-1.0..=1.0).contains(s)));
    assert!(out.contains(&1.0) && out.contains(&-1.0));
}

#[test]
fn a_finished_source_leaves_a_resampled_device_silent() {
    let mut calls = 0;
    let mut f = feed(
        44_100,
        Box::new(move |out: &mut [f32]| {
            out.fill(0.5);
            calls += 1;
            calls < 2
        }),
    );
    f.restart(48_000);
    let mut out = vec![0.0f32; 512];
    let mut silent = false;
    for _ in 0..8 {
        f.fill(&mut out, 2);
        silent = out.iter().all(|s| *s == 0.0);
    }
    assert!(
        silent,
        "once what it rendered has played, nothing more comes"
    );
    assert!(f.shared.done.load(Ordering::Relaxed));
}

#[test]
fn a_callback_larger_than_the_buffer_set_aside_neither_grows_it_nor_ends_the_sound() {
    let mut f = feed(
        44_100,
        Box::new(|out: &mut [f32]| {
            out.fill(0.5);
            true
        }),
    );
    f.restart(8_000);
    // 40,000 device frames at 8 kHz ask for 220,500 source frames: far more
    // than the 32,768 set aside. What does not fit is silence, not memory.
    let mut out = vec![0.0f32; 80_000];
    f.fill(&mut out, 2);
    assert_eq!(f.have.capacity(), HAVE);
    assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    assert_eq!(out[0], 0.5, "what fitted is played");
    // Ordinary callbacks afterwards find their way back to the sound.
    let mut small = vec![0.0f32; 512];
    let mut back = false;
    for _ in 0..64 {
        f.fill(&mut small, 2);
        assert_eq!(f.have.capacity(), HAVE);
        back = small.iter().all(|s| *s == 0.5);
        if back {
            break;
        }
    }
    assert!(back, "the sound came back");
}

#[test]
fn a_stream_dropped_before_it_plays_hands_its_feed_home() {
    let home = Home::new();
    let made = Arc::new(AtomicUsize::new(0));
    let mut held = home.hold(feed(44_100, Box::new(ramp(1.0, &made))));
    let mut out = [0.0f32; 4];
    held.run(&mut out);
    assert_eq!(out, [0.0, 0.0, 1.0, -1.0]);
    drop(held);
    let mut held = home.hold(home.back().expect("the feed came home"));
    held.run(&mut out);
    assert_eq!(out, [2.0, -2.0, 3.0, -3.0], "the same source goes on");
    // A callback whose feed is gone plays silence in any sample type.
    held.feed = None;
    let mut ints = [5i16; 4];
    held.fill(&mut ints, 2);
    assert_eq!(ints, [0; 4]);
    held.run(&mut out);
    assert_eq!(out, [0.0; 4]);
}
