//! The loop's rules, on the headless runner: the fixed-step clock, what an
//! input remembers, and the order and input of frames, steps and drawing.
// Tests may panic: that is how they fail.
#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

use std::time::{Duration, Instant};
use window::winit::event::WindowEvent;
use window::winit::keyboard::{Key, NamedKey, NativeKeyCode, PhysicalKey};
use window::{
    Button, Capture, Clock, Config, Ctx, DEAD_ZONE, Game, Headless, Input, KeyCode, MAX_DT, Mods,
    MouseButton, Pace, SIXTY_HZ, deadzone,
};

const MS: Duration = Duration::from_millis(1);
const W: Button = Button::Key(KeyCode::KeyW);
const SPACE: Button = Button::Key(KeyCode::Space);
const LEFT: Button = Button::Mouse(MouseButton::Left);

/// Frame lengths from a seed, 0 to 20 ms.
fn lengths(seed: u64, n: usize) -> Vec<Duration> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            Duration::from_micros((s >> 33) % 20_000)
        })
        .collect()
}

// The clock.

/// The world steps at the clock's rate whatever the frame rate: over any run
/// of frames short enough to drop nothing, the steps are the whole steps
/// that fit in the time passed.
#[test]
fn a_clock_steps_at_its_rate_whatever_the_frame_rate() {
    // A step is a second over the rate, in whole nanoseconds, by hand:
    // 1e9 / 30, / 60, / 144, / 300.
    let rates = [
        (30, 33_333_333u64),
        (60, 16_666_666),
        (144, 6_944_444),
        (300, 3_333_333),
    ];
    for (rate, step) in rates {
        let seed = u64::from(rate);
        let mut clock = Clock::new(rate, 1000);
        assert_eq!(clock.step(), Duration::from_nanos(step));
        let (mut total, mut steps) = (Duration::ZERO, 0u128);
        for elapsed in lengths(seed, 500) {
            total += elapsed;
            steps += u128::from(clock.advance(elapsed));
            assert_eq!(
                steps,
                total.as_nanos() / u128::from(step),
                "{rate} Hz after {total:?}"
            );
        }
    }
}

/// A frame runs at most `most` steps, and time owed past them is dropped: a
/// stall slows the game instead of leaving it further and further behind.
#[test]
fn a_stall_runs_at_most_the_allowed_steps_and_drops_the_rest() {
    let mut clock = Clock::new(60, 3);
    assert_eq!(clock.advance(Duration::from_secs(10)), 3);
    assert_eq!(clock.blend(), 0.0, "nothing is owed after the stall");
    assert_eq!(clock.advance(Duration::ZERO), 0, "the rest was dropped");
    assert_eq!(clock.advance(Duration::MAX), 3, "any time at all is taken");
    assert_eq!(clock.blend(), 0.0);
    // One 60th of a second, rounded up to the next nanosecond.
    assert_eq!(clock.advance(Duration::from_nanos(16_666_667)), 1);
}

/// `blend` is how far the frame lies between the last step and the next.
#[test]
fn blend_is_the_part_of_a_step_still_owed() {
    let mut clock = Clock::new(100, 5);
    assert_eq!(clock.blend(), 0.0);
    assert_eq!(clock.advance(25 * MS), 2);
    assert!((clock.blend() - 0.5).abs() < 1e-6, "{}", clock.blend());
    assert_eq!(clock.advance(5 * MS), 1);
    assert_eq!(clock.blend(), 0.0);
    let mut clock = Clock::new(144, 4);
    for elapsed in lengths(9, 500) {
        clock.advance(elapsed);
        assert!((0.0..=1.0).contains(&clock.blend()), "{}", clock.blend());
    }
}

/// After a pause or a replay the clock owes nothing.
#[test]
fn reset_forgets_owed_time() {
    let mut clock = Clock::new(100, 5);
    assert_eq!(clock.advance(9 * MS), 0);
    clock.reset();
    assert_eq!(clock.blend(), 0.0);
    assert_eq!(
        clock.advance(9 * MS),
        0,
        "the 9 ms before the reset are gone"
    );
    assert_eq!(clock.advance(MS), 1);
}

/// A clock made with a rate or a limit of 0 still runs (1 a second, 1 a frame).
#[test]
fn a_clock_of_zero_rate_or_zero_steps_still_runs() {
    let mut clock = Clock::new(0, 0);
    assert_eq!(clock.step(), Duration::from_secs(1));
    assert_eq!(clock.advance(Duration::from_secs(5)), 1);
    assert!(clock.blend().is_finite());
}

// Input.

/// A press is held until released and counts as pressed once, however
/// often the key repeats; letting go before anyone looked loses nothing.
#[test]
fn a_tap_is_never_lost_and_a_repeat_never_presses_again() {
    let mut i = Input::default();
    i.press(W);
    i.press(W);
    assert!(i.held(W) && i.key(KeyCode::KeyW) && i.pressed(W) && i.key_pressed(KeyCode::KeyW));
    assert_eq!(i.pressed_all(), [W]);
    i.release(W);
    assert!(!i.held(W), "let go");
    assert!(i.pressed(W), "the tap is still there to be read");
    i.seen();
    assert!(!i.pressed(W));
    assert_eq!(i.held_all().count(), 0);
}

/// Presses come in the order they were made.
#[test]
fn presses_are_listed_in_order() {
    let mut i = Input::default();
    for b in [SPACE, LEFT, W] {
        i.press(b);
    }
    assert_eq!(i.pressed_all(), [SPACE, LEFT, W]);
    assert_eq!(i.held_all().count(), 3);
}

/// `take` uses a press up: nothing read after it sees the press, and the
/// button is still held.
#[test]
fn a_taken_press_is_used_up() {
    let mut i = Input::default();
    i.press(SPACE);
    i.press(W);
    assert!(i.take(SPACE));
    assert!(!i.take(SPACE), "taken once");
    assert!(!i.pressed(SPACE) && i.held(SPACE));
    assert_eq!(i.pressed_all(), [W], "other presses stay");
    assert!(!i.take(LEFT), "never pressed");
}

/// Its reader saw the input: one-shots go, what is held and where things
/// are stays.
#[test]
fn seen_drops_the_one_shots_and_keeps_what_is_held() {
    let mut i = Input::default();
    i.press(W);
    i.moved_to([10.0, 20.0], true);
    i.moved_to([13.0, 24.0], true);
    i.raw_motion([1.0, 1.0]);
    i.wheel = [1.0, -2.0];
    i.text.push_str("hi");
    i.typed.push(Key::Named(NamedKey::Enter));
    i.mods = Mods {
        shift: true,
        ..Mods::default()
    };
    i.seen();
    assert!(i.held(W) && !i.pressed(W));
    assert_eq!(i.cursor_delta, [0.0; 2]);
    assert_eq!(i.look, [0.0; 2]);
    assert_eq!(i.wheel, [0.0; 2]);
    assert!(i.text.is_empty() && i.typed.is_empty());
    assert_eq!(i.cursor, Some([13.0, 24.0]));
    assert!(i.mods.shift);
}

/// Two keys make an axis: 1, -1, or 0 with both or neither.
#[test]
fn two_keys_make_an_axis() {
    let (right, left) = (KeyCode::ArrowRight, KeyCode::ArrowLeft);
    let mut i = Input::default();
    assert_eq!(i.axis(right, left), 0.0);
    i.press(Button::Key(right));
    assert_eq!(i.axis(right, left), 1.0);
    assert_eq!(i.axis(left, right), -1.0);
    i.press(Button::Key(left));
    assert_eq!(i.axis(right, left), 0.0);
}

/// A free pointer's moves are the cursor's motion and never look; a held
/// pointer's moves only place the cursor, and its look is the raw motion
/// it is given.
#[test]
fn a_free_pointer_moves_the_cursor_and_a_held_one_looks() {
    let mut i = Input::default();
    i.moved_to([100.0, 100.0], true);
    assert_eq!(i.cursor_delta, [0.0; 2], "the first place is not a move");
    i.moved_to([104.0, 97.0], true);
    i.moved_to([105.0, 99.0], true);
    assert_eq!(i.cursor_delta, [5.0, -1.0]);
    assert_eq!(i.look, [0.0; 2], "a free cursor turns nothing");
    assert_eq!(i.cursor, Some([105.0, 99.0]));
    i.seen();
    i.moved_to([300.0, 300.0], false);
    assert_eq!(
        i.cursor_delta, [0.0; 2],
        "a held pointer's place is not motion"
    );
    assert_eq!(i.cursor, Some([300.0, 300.0]));
    i.raw_motion([2.0, 3.0]);
    i.raw_motion([-0.5, 1.0]);
    assert_eq!(i.look, [1.5, 4.0]);
    assert_eq!(i.cursor_delta, [0.0; 2], "raw motion moves no cursor");
}

/// A key event drives held/pressed by where the key sits, and the typing
/// queues by what it means; repeats type again but never press again, and
/// control characters are not text.
#[test]
fn a_key_event_presses_once_and_types_every_repeat() {
    let a = PhysicalKey::Code(KeyCode::KeyA);
    let letter = Key::Character("a".into());
    let mut i = Input::default();
    i.key_event(a, &letter, Some("a"), true, false, false);
    i.key_event(a, &letter, Some("a"), true, true, false);
    i.key_event(a, &letter, Some("a"), true, true, false);
    assert_eq!(i.pressed_all(), [Button::Key(KeyCode::KeyA)]);
    assert_eq!(i.text, "aaa");
    assert_eq!(i.typed, vec![letter.clone(); 3]);
    i.key_event(a, &letter, None, false, false, false);
    assert!(!i.key(KeyCode::KeyA), "released");
    assert_eq!(i.typed.len(), 3, "a release types nothing");
    assert_eq!(i.text, "aaa");

    let enter = Key::Named(NamedKey::Enter);
    i.key_event(
        PhysicalKey::Code(KeyCode::Enter),
        &enter,
        Some("\r"),
        true,
        false,
        false,
    );
    assert_eq!(i.text, "aaa", "Enter's carriage return is not text");
    let up = Key::Named(NamedKey::ArrowUp);
    i.key_event(
        PhysicalKey::Code(KeyCode::ArrowUp),
        &up,
        None,
        true,
        false,
        false,
    );
    assert_eq!(i.text, "aaa", "a key with no text types none");
    assert!(i.key(KeyCode::ArrowUp));
    assert_eq!(
        i.typed,
        [letter.clone(), letter.clone(), letter.clone(), enter, up]
    );
    assert!(i.key(KeyCode::Enter));

    // A repeat of a key that is not held (focus arrived mid-press) holds nothing.
    let mut i = Input::default();
    i.key_event(a, &letter, Some("a"), true, true, false);
    assert_eq!(i.held_all().count(), 0);
    assert_eq!(i.text, "a");
    // A key the platform cannot place still types.
    let nowhere = PhysicalKey::Unidentified(NativeKeyCode::Unidentified);
    i.key_event(
        nowhere,
        &Key::Character("é".into()),
        Some("é"),
        true,
        false,
        false,
    );
    assert_eq!(i.held_all().count(), 0);
    assert_eq!(i.text, "aé");
}

/// A press the system makes up as focus comes back (keys it found held:
/// X11 sends them) is not the player's: nothing is held, pressed or typed.
/// A made-up release still lets go (focus loss has let go already).
#[test]
fn a_made_up_press_on_focus_is_not_a_press() {
    let w = PhysicalKey::Code(KeyCode::KeyW);
    let letter = Key::Character("w".into());
    let mut i = Input::default();
    i.key_event(w, &letter, Some("w"), true, false, true);
    assert_eq!(i.held_all().count(), 0);
    assert!(i.pressed_all().is_empty());
    assert!(i.typed.is_empty() && i.text.is_empty());
    i.key_event(w, &letter, Some("w"), true, false, false);
    assert!(i.key(KeyCode::KeyW));
    i.key_event(w, &letter, None, false, false, true);
    assert!(!i.key(KeyCode::KeyW), "a made-up release lets go");
}

/// Focus lost: releases elsewhere never arrive, so everything is let go.
#[test]
fn release_all_lets_go_of_everything() {
    let mut i = Input::default();
    for b in [W, SPACE, LEFT] {
        i.press(b);
    }
    i.release_all();
    assert_eq!(i.held_all().count(), 0);
    assert!(i.pressed_all().is_empty());
}

/// A pad that goes away lets go of its own buttons and nobody else's.
#[cfg(feature = "pads")]
#[test]
fn a_pad_that_disconnects_lets_go_of_its_own_buttons() {
    use window::gilrs::Button as B;
    use window::{Pad, PadId};
    let pad = |n: usize| Pad {
        id: PadId(n),
        left: [0.5, 0.0],
        right: [0.0; 2],
        triggers: [0.0; 2],
    };
    let (mine, theirs) = (
        Button::Pad(PadId(0), B::South),
        Button::Pad(PadId(1), B::South),
    );
    let held = |i: &Input| [mine, theirs, W].map(|b| i.held(b));

    let mut i = Input::default();
    i.set_pads(vec![pad(0), pad(1)]);
    for b in [mine, theirs, W] {
        i.press(b);
    }
    i.disconnect(PadId(0));
    assert_eq!(held(&i), [false, true, true]);
    assert!(!i.pressed(mine) && i.pressed(theirs));
    assert_eq!(i.pads, vec![pad(1)], "its sticks are forgotten");

    // The same when the pad is just missing from the next list.
    let mut i = Input::default();
    i.set_pads(vec![pad(0), pad(1)]);
    for b in [mine, theirs, W] {
        i.press(b);
    }
    i.set_pads(vec![pad(1)]);
    assert_eq!(held(&i), [false, true, true]);
    assert_eq!(i.pads, vec![pad(1)]);
    i.set_pads(vec![pad(1), pad(0)]);
    assert_eq!(
        held(&i),
        [false, true, true],
        "a pad coming back holds nothing"
    );
}

/// Stick travel under the dead zone reads 0 and the rest is stretched back
/// over the whole range: full travel is still 1, both ways alike, and
/// pushing further never reads less.
#[test]
fn the_dead_zone_reads_zero_and_the_rest_covers_the_whole_range() {
    for zone in [0.05, DEAD_ZONE, 0.5] {
        let mut last = -1.0f32;
        for n in -100..=100 {
            let v = n as f32 / 100.0;
            let out = deadzone(v, zone);
            if v.abs() < zone {
                assert_eq!(out, 0.0, "{v} is inside the zone {zone}");
            }
            assert!(out.abs() <= 1.000_001, "{v} reads {out}");
            assert!(out >= last - 1e-6, "{v} reads {out}, less than {last}");
            // The rule, worked out here: travel past the zone, over the
            // room past the zone, with the stick's sign.
            let want = if v.abs() < zone {
                0.0
            } else {
                v.signum() * (v.abs() - zone) / (1.0 - zone)
            };
            assert!((out - want).abs() < 1e-5, "{v} reads {out}, not {want}");
            last = out;
        }
        assert!((deadzone(1.0, zone) - 1.0).abs() < 1e-6);
        assert!((deadzone(-1.0, zone) + 1.0).abs() < 1e-6);
        assert!(
            deadzone(zone + 0.001, zone) < 0.01,
            "no jump at the zone's edge"
        );
    }
    // The zone games get: a stick resting a tenth off centre reads nothing.
    assert_eq!(deadzone(0.1, DEAD_ZONE), 0.0);
    assert_eq!(deadzone(-0.1, DEAD_ZONE), 0.0);
}

// The loop.

#[derive(Clone, Debug)]
enum Seen {
    Open,
    Frame(f32, Input),
    Step(f32, Input),
    Render(f32),
    Close,
}

/// What a game can read of its window, as one frame saw it.
#[derive(Clone, Debug, PartialEq)]
struct Facts {
    size: [u32; 2],
    scale: f64,
    now: Instant,
    budget: Duration,
    hidden: bool,
    window: bool,
    display: bool,
    offscreen: bool,
}

/// A game that writes down everything the loop does to it.
#[derive(Default)]
struct Probe {
    log: Vec<Seen>,
    facts: Vec<Facts>,
    /// Taken by the frame when pressed (a pause menu eating a key).
    take: Option<Button>,
    exit_in_frame: bool,
    exit_in_step: bool,
    /// Asked for in the next frame; what the window gave is in `got`.
    capture: Option<Capture>,
    got: Vec<Capture>,
    stay_open: bool,
    open_error: Option<String>,
    render_error: Option<String>,
    title: Option<String>,
}

impl Probe {
    /// The log as letters: Open, Frame, Step, Render, Close.
    fn order(&self) -> String {
        let letter = |s: &Seen| match s {
            Seen::Open => 'O',
            Seen::Frame(..) => 'F',
            Seen::Step(..) => 'S',
            Seen::Render(_) => 'R',
            Seen::Close => 'C',
        };
        self.log.iter().map(letter).collect()
    }

    fn frames(&self) -> Vec<(f32, Input)> {
        let frame = |s: &Seen| match s {
            Seen::Frame(dt, i) => Some((*dt, i.clone())),
            _ => None,
        };
        self.log.iter().filter_map(frame).collect()
    }

    fn steps(&self) -> Vec<(f32, Input)> {
        let step = |s: &Seen| match s {
            Seen::Step(dt, i) => Some((*dt, i.clone())),
            _ => None,
        };
        self.log.iter().filter_map(step).collect()
    }

    fn blends(&self) -> Vec<f32> {
        let blend = |s: &Seen| match s {
            Seen::Render(b) => Some(*b),
            _ => None,
        };
        self.log.iter().filter_map(blend).collect()
    }
}

impl Game for Probe {
    fn open(&mut self, _ctx: &mut Ctx) -> Result<(), String> {
        self.log.push(Seen::Open);
        self.open_error.clone().map_or(Ok(()), Err)
    }

    fn frame(&mut self, ctx: &mut Ctx, input: &mut Input, dt: f32) {
        self.log.push(Seen::Frame(dt, input.clone()));
        self.facts.push(Facts {
            size: ctx.size(),
            scale: ctx.scale(),
            now: ctx.now(),
            budget: ctx.budget(),
            hidden: ctx.hidden(),
            window: ctx.window().is_some(),
            display: ctx.display().is_some(),
            offscreen: ctx.offscreen().is_some(),
        });
        if let Some(b) = self.take {
            input.take(b);
        }
        if let Some(want) = self.capture.take() {
            self.got.push(ctx.capture(want));
        }
        if let Some(title) = self.title.take() {
            ctx.set_title(&title);
        }
        if self.exit_in_frame {
            ctx.exit();
        }
    }

    fn step(&mut self, ctx: &mut Ctx, input: &mut Input, dt: f32) {
        self.log.push(Seen::Step(dt, input.clone()));
        if self.exit_in_step {
            ctx.exit();
        }
    }

    fn render(&mut self, _ctx: &mut Ctx, blend: f32) -> Result<(), String> {
        self.log.push(Seen::Render(blend));
        self.render_error.clone().map_or(Ok(()), Err)
    }

    fn close(&mut self, ctx: &mut Ctx) {
        self.log.push(Seen::Close);
        if !self.stay_open {
            ctx.exit();
        }
    }
}

/// A game with a 100 Hz world (10 ms steps), at most 5 steps a frame.
fn stepped() -> Config {
    Config {
        fixed: Some(Clock::new(100, 5)),
        ..Config::new("probe")
    }
}

fn open(config: &Config, game: Probe) -> Headless<Probe> {
    Headless::new(config, game).expect("the probe opens")
}

/// Each frame runs `frame` once, the steps due, then `render` with the blend.
#[test]
fn a_frame_runs_frame_then_the_steps_due_then_render() {
    let mut h = open(&stepped(), Probe::default());
    assert_eq!(h.game().order(), "O", "opened once, nothing run yet");
    h.frame(25 * MS).unwrap();
    assert_eq!(h.game().order(), "OFSSR");
    h.frame(4 * MS).unwrap();
    assert_eq!(
        h.game().order(),
        "OFSSRFR",
        "a frame with no step due still draws"
    );
    h.frame(MS).unwrap();
    assert_eq!(h.game().order(), "OFSSRFRFSR");
    let blends = h.game().blends();
    for (got, want) in blends.iter().zip([0.5, 0.9, 0.0]) {
        assert!((got - want).abs() < 1e-5, "blends {blends:?}");
    }
    for (dt, _) in h.game().steps() {
        assert_eq!(dt, 0.01, "a step is the clock's step");
    }
}

/// Without a fixed step the game is never stepped and draws with blend 0.
#[test]
fn a_game_without_a_fixed_step_is_never_stepped() {
    let mut h = open(&Config::new("probe"), Probe::default());
    for elapsed in [MS, 50 * MS, Duration::from_secs(3)] {
        h.frame(elapsed).unwrap();
    }
    assert_eq!(h.game().order(), "OFRFRFR");
    assert_eq!(h.game().blends(), [0.0; 3]);
}

/// A frame's `dt` is the real time since the last frame, and never more
/// than `MAX_DT` however long the frame took; the stall runs at most the
/// clock's steps.
#[test]
fn a_frames_dt_is_the_time_passed_and_at_most_max_dt() {
    let mut h = open(&stepped(), Probe::default());
    for elapsed in [7 * MS, MAX_DT, Duration::from_secs(30), Duration::ZERO] {
        h.frame(elapsed).unwrap();
    }
    let dts: Vec<f32> = h.game().frames().iter().map(|(dt, _)| *dt).collect();
    assert_eq!(dts, [0.007, 0.1, 0.1, 0.0]);
    assert_eq!(h.game().order(), "OFR FSSSSSR FSSSSSR FR".replace(' ', ""));
}

/// A press reaches one frame and one step: it is kept until a step has
/// read it, so a tap on a frame with no step is not lost, and two steps in
/// one frame never both see it. What is held is the same for both.
#[test]
fn a_press_reaches_exactly_one_frame_and_one_step() {
    let mut h = open(&stepped(), Probe::default());
    h.input(|i| i.press(SPACE));
    h.frame(4 * MS).unwrap();
    h.frame(4 * MS).unwrap();
    assert!(h.game().steps().is_empty(), "8 ms: no step yet");
    h.input(|i| i.release(SPACE));
    h.frame(22 * MS).unwrap();

    let frames = h.game().frames();
    let pressed: Vec<bool> = frames.iter().map(|(_, i)| i.pressed(SPACE)).collect();
    let held: Vec<bool> = frames.iter().map(|(_, i)| i.held(SPACE)).collect();
    assert_eq!(pressed, [true, false, false], "one frame saw the press");
    assert_eq!(held, [true, true, false]);

    let steps = h.game().steps();
    let pressed: Vec<bool> = steps.iter().map(|(_, i)| i.pressed(SPACE)).collect();
    let held: Vec<bool> = steps.iter().map(|(_, i)| i.held(SPACE)).collect();
    assert_eq!(
        pressed,
        [true, false, false],
        "the first step due saw the tap"
    );
    assert_eq!(held, [false; 3], "it was let go before the steps ran");
}

/// The other one-shots (motion, wheel, text) follow the same rule: once for
/// the frame, once for the steps.
#[test]
fn motion_wheel_and_text_reach_the_frame_once_and_the_steps_once() {
    let mut h = open(&stepped(), Probe::default());
    h.frame(MS).unwrap();
    h.input(|i| {
        i.raw_motion([3.0, -1.0]);
        i.wheel[1] += 2.0;
        i.text.push_str("ok");
    });
    h.frame(MS).unwrap();
    h.input(|i| i.raw_motion([1.0, 1.0]));
    h.frame(20 * MS).unwrap();
    let frames = h.game().frames();
    let motion: Vec<[f32; 2]> = frames.iter().map(|(_, i)| i.look).collect();
    let text: Vec<&str> = frames.iter().map(|(_, i)| i.text.as_str()).collect();
    assert_eq!(motion, [[0.0, 0.0], [3.0, -1.0], [1.0, 1.0]]);
    assert_eq!(text, ["", "ok", ""]);
    let steps = h.game().steps();
    let motion: Vec<[f32; 2]> = steps.iter().map(|(_, i)| i.look).collect();
    let wheel: Vec<f32> = steps.iter().map(|(_, i)| i.wheel[1]).collect();
    let text: Vec<&str> = steps.iter().map(|(_, i)| i.text.as_str()).collect();
    assert_eq!(
        motion,
        [[4.0, 0.0], [0.0, 0.0]],
        "all of it, to the first step"
    );
    assert_eq!(wheel, [2.0, 0.0]);
    assert_eq!(text, ["ok", ""]);
}

/// A press the frame takes is gone for the steps too (a pause menu eating
/// Escape); the key is still held, and other presses still arrive.
#[test]
fn a_press_the_frame_takes_never_reaches_a_step() {
    let escape = Button::Key(KeyCode::Escape);
    let game = Probe {
        take: Some(escape),
        ..Probe::default()
    };
    let mut h = open(&stepped(), game);
    h.input(|i| {
        i.press(escape);
        i.press(SPACE);
    });
    h.frame(30 * MS).unwrap();
    let steps = h.game().steps();
    assert_eq!(steps.len(), 3);
    assert!(steps.iter().all(|(_, i)| !i.pressed(escape)));
    assert!(steps.iter().all(|(_, i)| i.held(escape)));
    assert!(steps[0].1.pressed(SPACE) && !steps[1].1.pressed(SPACE));
}

/// Losing focus lets go of every key and button, and the game can tell.
#[test]
fn losing_focus_lets_go_of_everything() {
    let mut h = open(&stepped(), Probe::default());
    h.input(|i| {
        i.press(W);
        i.press(LEFT);
    });
    h.frame(10 * MS).unwrap();
    h.focus(false);
    h.frame(10 * MS).unwrap();
    h.focus(true);
    h.frame(10 * MS).unwrap();
    for seen in [h.game().frames(), h.game().steps()] {
        let held: Vec<usize> = seen.iter().map(|(_, i)| i.held_all().count()).collect();
        let focused: Vec<bool> = seen.iter().map(|(_, i)| i.focused).collect();
        assert_eq!(held, [2, 0, 0], "nothing comes back with the focus");
        assert_eq!(focused, [true, false, true]);
    }
}

/// The pointer is held as asked while the window has focus: losing focus
/// lets go, getting it back holds again, and the motion that arrives before
/// the first frame back is dropped (a pointer warped in is one big jump).
#[test]
fn a_held_pointer_is_let_go_without_focus_and_held_again_with_it() {
    let mut h = open(&Config::new("probe"), Probe::default());
    assert_eq!(h.peek().captured, Capture::Off);
    h.game_mut().capture = Some(Capture::Locked);
    h.frame(SIXTY_HZ).unwrap();
    assert_eq!(h.game().got, [Capture::Locked]);
    assert_eq!(h.peek().captured, Capture::Locked);

    h.focus(false);
    assert_eq!(h.peek().captured, Capture::Off);
    h.focus(true);
    assert_eq!(h.peek().captured, Capture::Locked);
    h.input(|i| i.raw_motion([900.0, -700.0]));
    h.frame(SIXTY_HZ).unwrap();
    h.input(|i| i.raw_motion([2.0, 3.0]));
    h.frame(SIXTY_HZ).unwrap();
    let motion: Vec<[f32; 2]> = h.game().frames().iter().map(|(_, i)| i.look).collect();
    assert_eq!(motion, [[0.0, 0.0], [0.0, 0.0], [2.0, 3.0]]);
    let captured: Vec<Capture> = h.game().frames().iter().map(|(_, i)| i.captured).collect();
    assert_eq!(captured, [Capture::Off, Capture::Locked, Capture::Locked]);
}

/// A game that asks for the pointer while its window has no focus is told
/// it is not held, and holds it once focus comes.
#[test]
fn a_pointer_asked_for_without_focus_is_held_when_focus_comes() {
    let mut h = open(&Config::new("probe"), Probe::default());
    h.focus(false);
    h.game_mut().capture = Some(Capture::Confined);
    h.frame(SIXTY_HZ).unwrap();
    assert_eq!(h.game().got, [Capture::Off]);
    h.focus(true);
    assert_eq!(h.peek().captured, Capture::Confined);
    h.game_mut().capture = Some(Capture::Off);
    h.frame(SIXTY_HZ).unwrap();
    assert_eq!(h.peek().captured, Capture::Off, "let go when asked");
}

/// A hidden window keeps updating and is not drawn; back in sight it draws.
#[test]
fn a_hidden_window_updates_without_drawing() {
    let mut h = open(&stepped(), Probe::default());
    h.hide(true);
    h.frame(10 * MS).unwrap();
    h.frame(10 * MS).unwrap();
    assert_eq!(h.game().order(), "OFSFS");
    h.hide(false);
    h.frame(10 * MS).unwrap();
    assert_eq!(h.game().order(), "OFSFSFSR");
    let hidden: Vec<bool> = h.game().facts.iter().map(|f| f.hidden).collect();
    assert_eq!(hidden, [true, true, false]);
}

/// `exit` ends the loop after the callback that asked: no step, no drawing
/// and no later frame runs.
#[test]
fn a_game_that_exits_is_not_run_again() {
    let game = Probe {
        exit_in_frame: true,
        ..Probe::default()
    };
    let mut h = open(&stepped(), game);
    assert!(!h.exited());
    h.frame(30 * MS).unwrap();
    assert!(h.exited());
    h.frame(30 * MS).unwrap();
    assert_eq!(h.game().order(), "OF");

    let game = Probe {
        exit_in_step: true,
        ..Probe::default()
    };
    let mut h = open(&stepped(), game);
    h.frame(30 * MS).unwrap();
    assert!(h.exited());
    h.frame(30 * MS).unwrap();
    assert_eq!(h.game().order(), "OFS", "the other two steps due never ran");
}

/// A quit signal asks the game to close once and ends the loop whatever it
/// answers.
#[test]
fn quit_closes_the_game_once_and_ends_the_loop_whatever_it_answers() {
    for stay_open in [false, true] {
        let game = Probe {
            stay_open,
            ..Probe::default()
        };
        let mut h = open(&stepped(), game);
        h.frame(10 * MS).unwrap();
        h.quit();
        assert!(h.exited());
        h.frame(10 * MS).unwrap();
        assert_eq!(h.game().order(), "OFSRC");
    }
}

/// A game that only draws gets the defaults: it opens, is never asked to do
/// anything else, calls every event dirty, and closes when asked.
#[test]
fn a_game_that_only_draws_runs_and_closes_by_default() {
    struct Bare(u32);
    impl Game for Bare {
        fn render(&mut self, _ctx: &mut Ctx, _blend: f32) -> Result<(), String> {
            self.0 += 1;
            Ok(())
        }
    }
    /// Asks a bare game what the window loop would ask it.
    #[derive(Default)]
    struct Asks {
        dirty: Option<bool>,
        closed: Option<bool>,
    }
    impl Game for Asks {
        fn frame(&mut self, ctx: &mut Ctx, _input: &mut Input, _dt: f32) {
            let mut bare = Bare(0);
            bare.resized(ctx, [640, 480]);
            self.dirty = Some(bare.event(ctx, &WindowEvent::Focused(true)));
        }
        fn render(&mut self, _ctx: &mut Ctx, _blend: f32) -> Result<(), String> {
            Ok(())
        }
        fn close(&mut self, ctx: &mut Ctx) {
            Bare(0).close(ctx);
            self.closed = Some(true);
        }
    }

    let mut h = Headless::new(&stepped(), Bare(0)).unwrap();
    for _ in 0..3 {
        h.frame(10 * MS).unwrap();
    }
    assert_eq!(h.game().0, 3);
    assert_eq!(h.game().status(), "");
    assert!(!h.exited());
    h.quit();
    assert!(h.exited());

    let mut h = Headless::new(&Config::new("asks"), Asks::default()).unwrap();
    h.frame(MS).unwrap();
    assert_eq!(
        h.game().dirty,
        Some(true),
        "every event draws a frame by default"
    );
    assert!(!h.exited());
    h.quit();
    assert_eq!(h.game().closed, Some(true));
}

/// The canvas is `config.size` pixels at scale 1, focused, and has no
/// window, display or offscreen picture behind it.
#[test]
fn the_headless_canvas_is_the_configured_size_and_has_no_window() {
    let config = Config {
        size: [319.6, 200.2],
        ..Config::new("canvas")
    };
    let mut h = open(&config, Probe::default());
    h.frame(MS).unwrap();
    let (_, input) = &h.game().frames()[0];
    assert_eq!(input.size, [320, 200]);
    assert_eq!(input.scale, 1.0);
    assert!(input.focused);
    let facts = &h.game().facts[0];
    assert_eq!((facts.size, facts.scale), ([320, 200], 1.0));
    assert!(!facts.window && !facts.display && !facts.offscreen);

    // A size that makes no sense is no pixels, not a wrapped number.
    let config = Config {
        size: [-5.0, f64::NAN],
        ..Config::new("canvas")
    };
    let mut h = open(&config, Probe::default());
    h.frame(MS).unwrap();
    assert_eq!(h.game().facts[0].size, [0, 0]);

    // A scripted run's picture is there when the runner is opened with one.
    let mut h = Headless::offscreen(
        &Config::new("canvas"),
        Probe::default(),
        window::Offscreen::default(),
    )
    .unwrap();
    h.frame(MS).unwrap();
    assert!(h.game().facts[0].offscreen);
}

/// The defaults a game gets from `Config::new`.
#[test]
fn a_new_config_is_named_once_and_runs_continuously_without_steps() {
    let c = Config::new("dot");
    assert_eq!((c.title.as_str(), c.app_id.as_str()), ("dot", "dot"));
    assert_eq!(c.size, [1600.0, 900.0]);
    assert_eq!(c.min_size, None);
    assert_eq!(c.pace, Pace::Continuous);
    assert!(c.fixed.is_none());
}

/// The headless clock is the caller's: `now` moves by exactly what each
/// frame is given (even past `MAX_DT`), and the game reads the same time.
#[test]
fn the_headless_clock_moves_only_as_the_caller_says() {
    let mut h = open(&Config::new("probe"), Probe::default());
    let start = h.now();
    let mut total = Duration::ZERO;
    for elapsed in [3 * MS, Duration::ZERO, 250 * MS, SIXTY_HZ] {
        h.frame(elapsed).unwrap();
        total += elapsed;
        assert_eq!(h.now(), start + total);
        assert_eq!(h.game().facts.last().map(|f| f.now), Some(h.now()));
    }
}

/// A frame's budget is a 60th of a second without a display, or the game's
/// own timer period when that is longer.
#[test]
fn the_headless_budget_is_a_sixtieth_or_the_games_longer_timer() {
    for (pace, want) in [
        (Pace::Continuous, None),
        (Pace::OnDemand, None),
        (Pace::Timer(MS), None),
        (Pace::Timer(50 * MS), Some(50 * MS)),
    ] {
        let config = Config {
            pace,
            ..Config::new("probe")
        };
        let mut h = open(&config, Probe::default());
        h.frame(MS).unwrap();
        let budget = h.game().facts[0].budget;
        match want {
            Some(period) => assert_eq!(budget, period, "{pace:?}"),
            // A 60th of a second is 16.666... ms.
            None => assert!(
                (16_666..=16_667).contains(&budget.as_micros()),
                "{pace:?}: {budget:?}"
            ),
        }
    }
}

/// The title starts as the config's and is what the game last set.
#[test]
fn the_title_is_what_the_game_last_set() {
    let mut h = open(&Config::new("first"), Probe::default());
    assert_eq!(h.title(), "first");
    h.game_mut().title = Some("second".into());
    h.frame(MS).unwrap();
    assert_eq!(h.title(), "second");
    h.frame(MS).unwrap();
    assert_eq!(h.title(), "second");
}

/// A game that cannot open, or cannot draw, says why to the caller.
#[test]
fn a_game_that_fails_to_open_or_draw_says_why() {
    let game = Probe {
        open_error: Some("no GPU".into()),
        ..Probe::default()
    };
    assert_eq!(Headless::new(&stepped(), game).err(), Some("no GPU".into()));

    let mut h = open(&stepped(), Probe::default());
    h.frame(10 * MS).unwrap();
    h.game_mut().render_error = Some("surface lost".into());
    assert_eq!(h.frame(10 * MS), Err("surface lost".into()));
    h.game_mut().render_error = None;
    assert_eq!(
        h.frame(10 * MS),
        Ok(()),
        "the next frame is tried all the same"
    );
    assert_eq!(h.game().order(), "OFSRFSRFSR");
}
