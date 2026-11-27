//! A game run by a script: what each command does to the game and what it
//! answers, one command at a time ([`Script`]) and as a whole run ([`script`]).
// Tests may panic: that is how they fail.
#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use window::{
    Button, Capture, Clock, Config, Ctx, Game, Input, KeyCode, MouseButton, Script, script,
};

/// What the game's surface does when a frame is presented offscreen.
#[derive(Default, PartialEq)]
enum Surface {
    /// The game draws nothing.
    #[default]
    None,
    /// Saves the frame asked for.
    Saves,
    /// Cannot save.
    Fails,
}

/// A game for scripts to play: it writes down what each frame saw.
#[derive(Default)]
struct Bot {
    frames: Vec<(f32, Input)>,
    steps: u32,
    /// The steps that saw W held.
    w_steps: u32,
    renders: u32,
    /// Counted outside the game too, for runs that own it.
    ran: Arc<AtomicU32>,
    closed: Arc<AtomicU32>,
    exit_on_frame: Option<usize>,
    fail_on_render: Option<u32>,
    /// Asked for when the game opens.
    hold: Capture,
    surface: Surface,
    /// The first frames the game does not present.
    skips: u32,
    /// What the surface was asked to save, each time it presented.
    asked: Vec<Option<PathBuf>>,
    /// Report this render's GPU wait: its number, in milliseconds, in two parts.
    waits: bool,
    status: String,
    /// The status says `ready` once this many frames have run.
    ready_from: Option<usize>,
}

impl Game for Bot {
    fn open(&mut self, ctx: &mut Ctx) -> Result<(), String> {
        ctx.capture(self.hold);
        Ok(())
    }

    fn frame(&mut self, ctx: &mut Ctx, input: &mut Input, dt: f32) {
        self.frames.push((dt, input.clone()));
        self.ran.fetch_add(1, Ordering::SeqCst);
        if Some(self.frames.len()) == self.exit_on_frame {
            ctx.exit();
        }
    }

    fn step(&mut self, _ctx: &mut Ctx, input: &mut Input, _dt: f32) {
        self.steps += 1;
        self.w_steps += u32::from(input.key(KeyCode::KeyW));
    }

    fn render(&mut self, ctx: &mut Ctx, _blend: f32) -> Result<(), String> {
        self.renders += 1;
        if Some(self.renders) == self.fail_on_render {
            return Err("the surface is gone".into());
        }
        let Some(o) = ctx.offscreen() else {
            return Ok(());
        };
        if self.renders <= self.skips {
            return Ok(());
        }
        if self.surface != Surface::None {
            let wanted = o.wanted();
            self.asked.push(wanted.clone());
            if let Some(path) = wanted {
                o.saved(match self.surface {
                    Surface::Fails => Err("disk full".into()),
                    _ => Ok(path),
                });
            }
        }
        if self.waits {
            o.waited(f64::from(self.renders) - 0.25);
            o.waited(0.25);
        }
        Ok(())
    }

    fn close(&mut self, ctx: &mut Ctx) {
        self.closed.fetch_add(1, Ordering::SeqCst);
        ctx.exit();
    }

    fn status(&self) -> String {
        match self.ready_from {
            Some(n) if self.frames.len() >= n => "ready".into(),
            _ => self.status.clone(),
        }
    }
}

fn start(bot: Bot, pictures: bool) -> Script<Bot> {
    Script::new(&Config::new("bot"), || Ok(bot), [64, 48], pictures).expect("the bot opens")
}

/// The answer to one command that must have one.
fn say(s: &mut Script<Bot>, line: &str) -> String {
    s.command(line, &|| false)
        .expect("the game draws")
        .unwrap_or_else(|| panic!("no answer to {line:?}"))
}

/// The three numbers after `word` in a `frames` answer: p50, p95, max.
fn times(answer: &str, word: &str) -> [f64; 3] {
    let words: Vec<&str> = answer.split_whitespace().collect();
    let at = words
        .iter()
        .position(|w| *w == word)
        .unwrap_or_else(|| panic!("no {word} in {answer:?}"));
    let part = &words[at + 1..at + 7];
    assert_eq!(
        [part[0], part[2], part[4]],
        ["p50", "p95", "max"],
        "{answer}"
    );
    [part[1], part[3], part[5]].map(|n| n.parse().expect("a number"))
}

/// What the last frame saw.
fn last(s: &Script<Bot>) -> &Input {
    &s.game().frames.last().expect("a frame ran").1
}

/// Blank lines and `#` comments are skipped: no answer, and nothing runs.
#[test]
fn blank_lines_and_comments_get_no_answer_and_run_nothing() {
    let mut s = start(Bot::default(), false);
    for line in ["", "   ", "\t", "# frames 3", "#frames 3", "  # a note"] {
        assert_eq!(s.command(line, &|| false), Ok(None), "{line:?}");
    }
    assert!(s.game().frames.is_empty());
}

/// `frames N` runs N frames of a 60th of a second each and answers with how
/// many ran and how long they took.
#[test]
fn frames_runs_that_many_sixtieths_and_says_how_long_they_took() {
    let mut s = start(Bot::default(), false);
    let answer = say(&mut s, "frames 5");
    assert!(answer.starts_with("ok frames 5 ms p50 "), "{answer}");
    let [p50, p95, max] = times(&answer, "ms");
    assert!(
        0.0 <= p50 && p50 <= p95 && p95 <= max && max.is_finite(),
        "{answer}"
    );
    assert!(
        !answer.contains("cpu") && !answer.contains("gpu"),
        "{answer}"
    );
    let dts: Vec<f32> = s.game().frames.iter().map(|(dt, _)| *dt).collect();
    assert_eq!(dts.len(), 5);
    for dt in dts {
        assert!((dt - 1.0 / 60.0).abs() < 1e-5, "a frame of {dt} s");
    }
    assert_eq!(s.game().renders, 5);
    let answer = say(&mut s, "  frames \t 1  ");
    assert!(answer.starts_with("ok frames 1 ms p50 "), "{answer}");
    assert_eq!(s.game().frames.len(), 6);
}

/// A frame count that is not 1 or more is refused and runs nothing.
#[test]
fn a_frame_count_must_be_one_or_more() {
    let mut s = start(Bot::default(), false);
    for n in ["0", "-1", "1.5", "many", "99999999999"] {
        let answer = say(&mut s, &format!("frames {n}"));
        assert!(answer.starts_with("err "), "{answer}");
        assert!(
            answer.ends_with(n),
            "the answer names what was sent: {answer}"
        );
    }
    assert!(s.game().frames.is_empty());
}

/// `key down` holds a key until `key up`; the game sees one press.
#[test]
fn a_key_is_held_from_down_to_up() {
    let w = Button::Key(KeyCode::KeyW);
    let mut s = start(Bot::default(), false);
    assert_eq!(say(&mut s, "key down KeyW"), "ok down");
    say(&mut s, "frames 3");
    assert_eq!(say(&mut s, "key up KeyW"), "ok up");
    say(&mut s, "frames 1");
    let held: Vec<bool> = s.game().frames.iter().map(|(_, i)| i.held(w)).collect();
    let pressed: Vec<bool> = s.game().frames.iter().map(|(_, i)| i.pressed(w)).collect();
    assert_eq!(held, [true, true, true, false]);
    assert_eq!(pressed, [true, false, false, false]);
}

/// A tap is down now and up after the next frame, whichever command runs
/// that frame.
#[test]
fn a_tap_is_down_for_exactly_the_next_frame() {
    let space = Button::Key(KeyCode::Space);
    let left = Button::Mouse(MouseButton::Left);
    let mut s = start(Bot::default(), false);
    assert_eq!(say(&mut s, "key tap Space"), "ok tap");
    assert_eq!(say(&mut s, "mouse tap left"), "ok tap");
    say(&mut s, "frames 2");
    assert_eq!(say(&mut s, "key tap Space"), "ok tap");
    say(&mut s, "shot tap.png");
    say(&mut s, "frames 1");
    for b in [space, left] {
        let held: Vec<bool> = s.game().frames.iter().map(|(_, i)| i.held(b)).collect();
        let pressed: Vec<bool> = s.game().frames.iter().map(|(_, i)| i.pressed(b)).collect();
        let again = b == space;
        assert_eq!(held, [true, false, again, false], "{b:?}");
        assert_eq!(pressed, [true, false, again, false], "{b:?}");
    }
}

/// Every key name a script may use is the key of that name, and anything
/// else is refused with the name in the answer.
#[test]
fn a_key_is_named_by_its_code_and_other_names_are_refused() {
    let mut names: Vec<String> = ('A'..='Z').map(|c| format!("Key{c}")).collect();
    names.extend((0..=9).map(|n| format!("Digit{n}")));
    names.extend((1..=12).map(|n| format!("F{n}")));
    let more = [
        "Space",
        "Enter",
        "Escape",
        "Tab",
        "Backspace",
        "ArrowUp",
        "ArrowDown",
        "ArrowLeft",
        "ArrowRight",
        "ShiftLeft",
        "ShiftRight",
        "ControlLeft",
        "AltLeft",
        // The keys scripts once lacked.
        "ControlRight",
        "AltRight",
        "SuperLeft",
        "Delete",
        "Home",
        "PageUp",
        "Minus",
        "Comma",
        "F13",
        "F24",
        "Numpad1",
        "NumpadEnter",
    ];
    names.extend(more.map(String::from));
    let mut s = start(Bot::default(), false);
    for name in &names {
        assert_eq!(
            say(&mut s, &format!("key down {name}")),
            "ok down",
            "{name}"
        );
        say(&mut s, "frames 1");
        let held: Vec<String> = last(&s).held_all().map(|b| format!("{b:?}")).collect();
        assert_eq!(held, [format!("Key({name})")]);
        assert_eq!(say(&mut s, &format!("key up {name}")), "ok up");
    }

    let frames = s.game().frames.len();
    for name in [
        "W", "keyW", "Keyw", "KeyWW", "Key", "Key1", "Key@", "Key[", "KeyÉ", "Digit", "DigitA",
        "Digit10", "Digit/", "F0", "F25", "F", "Fx", "space", "Return", "Shift", "Numpad", "Meta",
    ] {
        let answer = say(&mut s, &format!("key down {name}"));
        assert_eq!(answer, format!("err unknown key {name}"));
    }
    say(&mut s, "frames 1");
    assert_eq!(s.game().frames.len(), frames + 1);
    assert_eq!(
        last(&s).held_all().count(),
        0,
        "a refused key holds nothing"
    );
}

/// A function key is named exactly as its code is: a number written some
/// other way is not a key name.
#[test]
fn a_function_key_is_named_exactly() {
    let mut s = start(Bot::default(), false);
    for name in ["F+1", "F01", "F012", "F+12", "F001"] {
        let answer = say(&mut s, &format!("key down {name}"));
        assert_eq!(answer, format!("err unknown key {name}"));
    }
    say(&mut s, "frames 1");
    assert_eq!(
        last(&s).held_all().count(),
        0,
        "a refused key holds nothing"
    );
}

/// A held modifier key sets the modifiers as the system would, either
/// side; letting go (or the end of a tap) clears it.
#[test]
fn a_held_modifier_key_sets_the_modifiers() {
    let mut s = start(Bot::default(), false);
    say(&mut s, "key down ShiftRight");
    say(&mut s, "key down ControlLeft");
    say(&mut s, "frames 1");
    let m = last(&s).mods;
    assert!(m.shift && m.ctrl && !m.alt && !m.logo, "{m:?}");
    say(&mut s, "key up ShiftRight");
    say(&mut s, "key tap AltRight");
    say(&mut s, "key tap SuperLeft");
    say(&mut s, "frames 1");
    let m = last(&s).mods;
    assert!(!m.shift && m.ctrl && m.alt && m.logo, "{m:?}");
    say(&mut s, "key up ControlLeft");
    say(&mut s, "frames 1");
    assert_eq!(last(&s).mods, window::Mods::default());
}

/// `type TEXT` types the rest of the line as written, spaces and all, as
/// text and as logical keys, seen by the next frame only.
#[test]
fn type_types_the_rest_of_the_line() {
    let mut s = start(Bot::default(), false);
    assert_eq!(say(&mut s, "type  hello, world é"), "ok type");
    say(&mut s, "frames 1");
    assert_eq!(last(&s).text, " hello, world é");
    let typed: String = last(&s)
        .typed
        .iter()
        .map(|k| match k {
            window::winit::keyboard::Key::Character(c) => c.to_string(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(typed, " hello, world é");
    say(&mut s, "frames 1");
    assert!(last(&s).text.is_empty() && last(&s).typed.is_empty());
}

/// `wheel DX DY` turns the wheel, in lines, for the next frame; numbers
/// that are not finite or within a million are refused.
#[test]
fn wheel_turns_the_wheel_for_the_next_frame() {
    let mut s = start(Bot::default(), false);
    assert_eq!(say(&mut s, "wheel 0 2"), "ok wheel");
    assert_eq!(say(&mut s, "wheel 0.5 -3"), "ok wheel");
    say(&mut s, "frames 1");
    assert_eq!(last(&s).wheel, [0.5, -1.0]);
    say(&mut s, "frames 1");
    assert_eq!(last(&s).wheel, [0.0, 0.0]);
    for line in ["wheel NaN 1", "wheel 1 inf", "wheel 2e6 0", "wheel x 1"] {
        assert!(say(&mut s, line).starts_with("err "), "{line}");
    }
}

/// `wait TEXT [N]` runs frames until the game's status holds TEXT and
/// says how many it took (none when it holds already); at most N (600 by
/// default), then an error with the status as it is.
#[test]
fn wait_runs_frames_until_the_status_holds_the_text() {
    let ran = |s: &Script<Bot>| s.game().frames.len();
    let bot = Bot {
        status: "loading".into(),
        ready_from: Some(5),
        ..Bot::default()
    };
    let mut s = start(bot, false);
    assert_eq!(say(&mut s, "wait load"), "ok wait 0");
    assert_eq!(ran(&s), 0, "no frame ran");
    assert_eq!(
        say(&mut s, "wait ready 3"),
        "err wait ready: not in the status after 3 frames: loading"
    );
    assert_eq!(ran(&s), 3);
    assert_eq!(say(&mut s, "wait ready"), "ok wait 2");
    assert_eq!(ran(&s), 5);
    assert_eq!(say(&mut s, "wait ready 1"), "ok wait 0");
    // Asked to stop (a quit signal) between frames: said, not an error.
    let answer = s.command("wait never 100", &|| true).unwrap();
    assert_eq!(answer.as_deref(), Some("ok wait stopped after 0 frames"));
    assert_eq!(ran(&s), 5, "no frame ran");
    for line in ["wait ready 0", "wait ready -1", "wait ready x"] {
        assert!(
            say(&mut s, line).starts_with("err not a frame count"),
            "{line}"
        );
    }
    assert_eq!(ran(&s), 5);

    let bot = Bot {
        status: "loading".into(),
        ..Bot::default()
    };
    let mut s = start(bot, false);
    assert_eq!(
        say(&mut s, "wait ready"),
        "err wait ready: not in the status after 600 frames: loading"
    );
    assert_eq!(ran(&s), 600);
}

/// The three mouse buttons go down, up and tap like keys.
#[test]
fn mouse_buttons_are_left_right_and_middle() {
    let mut s = start(Bot::default(), false);
    for (name, button) in [
        ("left", MouseButton::Left),
        ("right", MouseButton::Right),
        ("middle", MouseButton::Middle),
    ] {
        assert_eq!(say(&mut s, &format!("mouse down {name}")), "ok down");
        say(&mut s, "frames 1");
        assert_eq!(last(&s).pressed_all(), [Button::Mouse(button)]);
        assert_eq!(say(&mut s, &format!("mouse up {name}")), "ok up");
        say(&mut s, "frames 1");
        assert_eq!(last(&s).held_all().count(), 0);
    }
    assert_eq!(
        say(&mut s, "mouse down Left"),
        "err unknown mouse button Left"
    );
    assert_eq!(say(&mut s, "mouse down 4"), "err unknown mouse button 4");
}

/// Only down, up and tap are ways to press; anything else is refused and
/// presses nothing.
#[test]
fn a_press_is_down_up_or_tap() {
    let mut s = start(Bot::default(), false);
    for line in ["key press KeyW", "key Down KeyW", "mouse click left"] {
        let answer = say(&mut s, line);
        assert!(answer.starts_with("err "), "{line}: {answer}");
        assert!(answer.contains("down, up or tap"), "{answer}");
    }
    say(&mut s, "frames 1");
    assert_eq!(last(&s).held_all().count(), 0);
}

/// Raw motion counts only while the game holds the pointer; otherwise the
/// answer says it was ignored and the game sees none.
#[test]
fn raw_motion_counts_only_while_the_game_holds_the_pointer() {
    let mut s = start(Bot::default(), false);
    say(&mut s, "frames 1");
    let answer = say(&mut s, "move 30 -4");
    assert!(answer.starts_with("ok move ignored"), "{answer}");
    say(&mut s, "frames 1");
    assert_eq!(last(&s).look, [0.0, 0.0]);

    for hold in [Capture::Locked, Capture::Confined] {
        let bot = Bot {
            hold,
            ..Bot::default()
        };
        let mut s = start(bot, false);
        say(&mut s, "frames 1");
        assert_eq!(say(&mut s, "move 30 -4"), "ok move");
        assert_eq!(say(&mut s, "move 0.5 1"), "ok move");
        say(&mut s, "frames 1");
        assert_eq!(last(&s).look, [30.5, -3.0]);
        assert_eq!(last(&s).cursor_delta, [0.0, 0.0]);
        say(&mut s, "frames 1");
        assert_eq!(last(&s).look, [0.0, 0.0], "motion is seen once");
    }
}

/// `cursor` places the pointer; over a free pointer the move is the
/// cursor's motion (never look), as in a window.
#[test]
fn cursor_places_the_pointer_and_moves_a_free_one() {
    let mut s = start(Bot::default(), false);
    say(&mut s, "frames 1");
    assert_eq!(last(&s).cursor, None);
    assert_eq!(say(&mut s, "cursor 10 20"), "ok cursor");
    say(&mut s, "frames 1");
    assert_eq!(last(&s).cursor, Some([10.0, 20.0]));
    assert_eq!(last(&s).cursor_delta, [0.0, 0.0], "arriving is not a move");
    say(&mut s, "cursor 13.5 18");
    say(&mut s, "frames 1");
    assert_eq!(last(&s).cursor, Some([13.5, 18.0]));
    assert_eq!(last(&s).cursor_delta, [3.5, -2.0]);
    assert_eq!(last(&s).look, [0.0, 0.0]);

    let bot = Bot {
        hold: Capture::Confined,
        ..Bot::default()
    };
    let mut s = start(bot, false);
    say(&mut s, "cursor 10 20");
    say(&mut s, "frames 1");
    say(&mut s, "cursor 50 60");
    say(&mut s, "frames 1");
    assert_eq!(last(&s).cursor, Some([50.0, 60.0]));
    assert_eq!(
        last(&s).cursor_delta,
        [0.0, 0.0],
        "a held pointer moves by raw motion"
    );
    assert_eq!(
        last(&s).look,
        [0.0, 0.0],
        "placing a held pointer is no look"
    );
}

/// A game that holds the pointer loses focus (the player went to another
/// window) and the free cursor crosses its window, as a pointer does over
/// a window without focus: the game's view turns not at all. Only the
/// cursor's motion says it moved. Focus back, raw motion looks again.
#[test]
fn a_free_cursor_crossing_the_window_turns_no_view() {
    let bot = Bot {
        hold: Capture::Locked,
        ..Bot::default()
    };
    let mut s = start(bot, false);
    say(&mut s, "frames 1");
    assert_eq!(last(&s).captured, Capture::Locked);
    assert_eq!(say(&mut s, "focus off"), "ok focus off");
    for line in ["cursor 0 0", "cursor 640 10", "cursor 30 470"] {
        say(&mut s, line);
    }
    say(&mut s, "frames 1");
    assert_eq!(last(&s).captured, Capture::Off);
    assert_eq!(last(&s).look, [0.0, 0.0], "a free cursor turned the view");
    assert_eq!(last(&s).cursor_delta, [30.0, 470.0]);
    assert_eq!(say(&mut s, "focus on"), "ok focus on");
    say(&mut s, "frames 1");
    assert_eq!(last(&s).captured, Capture::Locked);
    assert_eq!(say(&mut s, "move 4 -2"), "ok move");
    say(&mut s, "frames 1");
    assert_eq!(last(&s).look, [4.0, -2.0]);
    assert_eq!(
        say(&mut s, "focus maybe"),
        "err unknown command: focus maybe"
    );
}

/// Positions and motion must be numbers within a million pixels: NaN,
/// infinities and anything beyond are refused, so nothing the game adds up
/// can overflow.
#[test]
fn positions_and_motion_must_be_finite_and_within_a_million() {
    let bot = Bot {
        hold: Capture::Locked,
        ..Bot::default()
    };
    let mut s = start(bot, false);
    say(&mut s, "frames 1");
    for bad in [
        "NaN", "inf", "-inf", "1000001", "-1e7", "1e39", "ten", "1,5",
    ] {
        for line in [
            format!("move {bad} 1"),
            format!("move 1 {bad}"),
            format!("cursor {bad} 1"),
            format!("cursor 1 {bad}"),
        ] {
            let answer = say(&mut s, &line);
            assert!(answer.starts_with("err "), "{line}: {answer}");
            assert!(answer.contains(bad), "{answer}");
        }
    }
    say(&mut s, "frames 1");
    assert_eq!(last(&s).look, [0.0, 0.0]);
    assert_eq!(last(&s).cursor, None);

    assert_eq!(say(&mut s, "move 1000000 -1e6"), "ok move");
    assert_eq!(say(&mut s, "cursor -1000000 1e6"), "ok cursor");
    say(&mut s, "frames 1");
    assert_eq!(last(&s).look, [1e6, -1e6]);
    assert_eq!(last(&s).cursor, Some([-1e6, 1e6]));
}

/// `shot` runs one frame. A run without pictures says so; with pictures the
/// game's surface is asked once for that path and the answer is what it did.
#[test]
fn shot_runs_one_frame_and_answers_what_the_surface_did() {
    let mut s = start(Bot::default(), false);
    let answer = say(&mut s, "shot a.png");
    assert_eq!(answer, "err shot a.png: this run draws no pictures");
    assert_eq!(s.game().frames.len(), 1);

    let mut s = start(Bot::default(), true);
    let answer = say(&mut s, "shot a.png");
    assert!(
        answer.starts_with("err shot a.png: nothing was drawn"),
        "{answer}"
    );
    assert_eq!(s.game().frames.len(), 1);

    let bot = Bot {
        surface: Surface::Saves,
        ..Bot::default()
    };
    let mut s = start(bot, true);
    say(&mut s, "frames 1");
    assert_eq!(say(&mut s, "shot out/b.png"), "ok shot out/b.png");
    say(&mut s, "frames 1");
    assert_eq!(say(&mut s, "shot c.png"), "ok shot c.png");
    let asked = [None, Some("out/b.png"), None, Some("c.png")].map(|p| p.map(PathBuf::from));
    assert_eq!(s.game().asked, asked, "each shot is asked of one frame");

    let bot = Bot {
        surface: Surface::Fails,
        ..Bot::default()
    };
    let mut s = start(bot, true);
    assert_eq!(say(&mut s, "shot d.png"), "err shot d.png: disk full");
}

/// A shot the game never drew is not saved by a later frame.
#[test]
fn a_shot_nobody_drew_is_not_saved_by_a_later_frame() {
    let bot = Bot {
        surface: Surface::Saves,
        skips: 1,
        ..Bot::default()
    };
    let mut s = start(bot, true);
    let answer = say(&mut s, "shot late.png");
    assert!(
        answer.starts_with("err shot late.png: nothing was drawn"),
        "{answer}"
    );
    say(&mut s, "frames 1");
    assert_eq!(s.game().asked, [None]);
}

/// `status` answers with the game's own line and runs no frame.
#[test]
fn status_is_the_games_own_line_and_runs_no_frame() {
    let bot = Bot {
        status: "player 3 4 hp 10".into(),
        ..Bot::default()
    };
    let mut s = start(bot, false);
    assert_eq!(say(&mut s, "status"), "ok status player 3 4 hp 10");
    assert!(s.game().frames.is_empty());
    let mut s = start(Bot::default(), false);
    assert_eq!(
        say(&mut s, "status"),
        "ok status",
        "a game with nothing to say"
    );
}

/// Anything that is not a command is answered with an error naming the
/// line, and the run goes on.
#[test]
fn an_unknown_command_is_answered_with_an_error_and_the_run_goes_on() {
    let mut s = start(Bot::default(), false);
    for line in [
        "fames 3",
        "frames",
        "frames 1 2",
        "key down",
        "key KeyW",
        "move 1",
        "cursor 1 2 3",
        "shot",
        "status now",
        "Frames 1",
    ] {
        assert_eq!(say(&mut s, line), format!("err unknown command: {line}"));
    }
    assert!(s.game().frames.is_empty());
    assert!(say(&mut s, "frames 1").starts_with("ok frames 1 "));
}

/// `frames N` asks between frames whether to stop, and answers for the
/// frames that ran.
#[test]
fn frames_stops_between_frames_when_asked() {
    let mut s = start(Bot::default(), false);
    let asked = std::cell::Cell::new(0);
    let stop = || {
        asked.set(asked.get() + 1);
        asked.get() == 3
    };
    let answer = s.command("frames 100", &stop).unwrap().unwrap();
    assert!(answer.starts_with("ok frames 3 "), "{answer}");
    assert_eq!(s.game().frames.len(), 3);
    assert!(!s.exited());
}

/// When the game exits by itself the frames stop there.
#[test]
fn a_game_that_exits_ends_the_frames() {
    let bot = Bot {
        exit_on_frame: Some(4),
        ..Bot::default()
    };
    let mut s = start(bot, false);
    say(&mut s, "frames 2");
    assert!(!s.exited());
    say(&mut s, "frames 10");
    assert!(s.exited());
    assert_eq!(s.game().frames.len(), 4);
    say(&mut s, "frames 10");
    assert_eq!(s.game().frames.len(), 4, "an ended game runs no more");
}

/// A game that fails to draw fails the command with its error.
#[test]
fn a_game_that_fails_to_draw_fails_the_command() {
    for line in ["frames 5", "shot x.png"] {
        let bot = Bot {
            fail_on_render: Some(2),
            ..Bot::default()
        };
        let mut s = start(bot, false);
        say(&mut s, "frames 1");
        assert_eq!(
            s.command(line, &|| false),
            Err("the surface is gone".into())
        );
        assert_eq!(
            s.game().frames.len(),
            2,
            "{line} ended at the frame that failed"
        );
    }
}

/// A quit asks the game to close once and ends the run.
#[test]
fn quit_closes_the_game_and_ends_the_run() {
    let mut s = start(Bot::default(), false);
    say(&mut s, "frames 1");
    s.quit();
    assert!(s.exited());
    assert_eq!(s.game().closed.load(Ordering::SeqCst), 1);
}

/// When the game's surface says how long it waited for the GPU, the same
/// frames follow split into `cpu` and `gpu`; waits within one frame add up,
/// and the split is left out unless every frame was presented.
#[test]
fn frame_times_are_split_into_cpu_and_gpu_when_every_frame_was_presented() {
    let bot = Bot {
        waits: true,
        ..Bot::default()
    };
    let mut s = start(bot, true);
    let answer = say(&mut s, "frames 5");
    assert!(answer.starts_with("ok frames 5 ms p50 "), "{answer}");
    // The bot's waits are 1, 2, 3, 4, 5 ms: the middle one, the 95th
    // percentile (the last of five) and the largest.
    assert_eq!(times(&answer, "gpu"), [3.0, 5.0, 5.0], "{answer}");
    let whole = times(&answer, "ms");
    let cpu = times(&answer, "cpu");
    for (cpu, whole) in cpu.iter().zip(whole) {
        assert!(
            (0.0..=whole).contains(cpu),
            "cpu is part of the frame: {answer}"
        );
    }
    let order = ["ms", "cpu", "gpu"].map(|w| answer.find(w).expect("all three"));
    assert!(order[0] < order[1] && order[1] < order[2], "{answer}");
    // Each `frames` answers for its own frames only.
    assert_eq!(times(&say(&mut s, "frames 1"), "gpu"), [6.0; 3]);

    let mut s = start(Bot::default(), true);
    let answer = say(&mut s, "frames 5");
    assert!(!answer.contains("gpu"), "nothing was presented: {answer}");
    let bot = Bot {
        waits: true,
        ..Bot::default()
    };
    let mut s = start(bot, false);
    let answer = say(&mut s, "frames 5");
    assert!(!answer.contains("gpu"), "a run without pictures: {answer}");
}

/// A game with a 60 Hz world steps once a scripted frame, give or take the
/// one step the clocks' rounding can hold back.
#[test]
fn a_sixty_hertz_world_keeps_up_with_scripted_frames() {
    let config = Config {
        fixed: Some(Clock::new(60, 3)),
        ..Config::new("bot")
    };
    let mut s = Script::new(&config, || Ok(Bot::default()), [64, 48], false).unwrap();
    say(&mut s, "frames 600");
    let steps = s.game().steps;
    assert!((599..=600).contains(&steps), "{steps} steps in 600 frames");
}

/// A key a script holds is held for the world's steps too, and let go for
/// them when the script lets go.
#[test]
fn the_steps_of_a_scripted_run_see_a_held_key() {
    let config = Config {
        fixed: Some(Clock::new(60, 3)),
        ..Config::new("bot")
    };
    let mut s = Script::new(&config, || Ok(Bot::default()), [64, 48], false).unwrap();
    say(&mut s, "frames 10");
    assert_eq!(s.game().w_steps, 0);
    say(&mut s, "key down KeyW");
    say(&mut s, "frames 10");
    let (steps, held) = (s.game().steps, s.game().w_steps);
    // 20 frames run 19 or 20 steps; every step since the key went down saw it.
    assert!((19..=20).contains(&steps), "{steps} steps");
    assert_eq!(held, 10, "of {steps} steps");
    say(&mut s, "key up KeyW");
    say(&mut s, "frames 10");
    assert_eq!(s.game().w_steps, 10, "let go");
}

/// The run is `size` pixels whatever the config says.
#[test]
fn a_scripted_run_is_the_size_asked_for() {
    let mut s = start(Bot::default(), false);
    say(&mut s, "frames 1");
    assert_eq!(last(&s).size, [64, 48]);
    assert!(last(&s).focused);
}

// Whole runs.

/// Runs `text` as a script on `bot`: how the run ended and its answers.
fn play(bot: Bot, text: &str) -> (Result<(), String>, Vec<String>) {
    let mut answers = Vec::new();
    let commands = Cursor::new(text.as_bytes().to_vec());
    let ended = script(
        &Config::new("bot"),
        || Ok(bot),
        [64, 48],
        commands,
        &mut answers,
    );
    let answers = String::from_utf8(answers).expect("answers are text");
    assert!(answers.is_empty() || answers.ends_with('\n'), "{answers:?}");
    (ended, answers.lines().map(String::from).collect())
}

/// Every command is answered with one line, in order; blank lines and
/// comments with none; `quit` stops the run there. (The run then fails:
/// one command was answered `err`.)
#[test]
fn a_run_answers_each_command_with_one_line_until_quit() {
    let bot = Bot {
        status: "fine".into(),
        ..Bot::default()
    };
    let ran = bot.ran.clone();
    let text = "# a tour\n\nframes 2\nkey tap Enter\nbogus\nstatus\n  quit  \nframes 5\nstatus\n";
    let (ended, answers) = play(bot, text);
    assert!(ended.is_err(), "{ended:?}");
    assert_eq!(answers.len(), 5, "{answers:?}");
    assert!(answers[0].starts_with("ok frames 2 ms "), "{answers:?}");
    assert_eq!(
        answers[1..],
        [
            "ok tap",
            "err unknown command: bogus",
            "ok status fine",
            "ok quit"
        ]
    );
    assert_eq!(ran.load(Ordering::SeqCst), 2, "nothing runs after quit");
}

/// A run in which any command was answered `err` (a typo, a key with no
/// name) goes on to its end, and then fails, naming how many and the
/// first: a script that went wrong never passes for one that worked.
#[test]
fn a_run_with_a_command_answered_err_fails_at_its_end() {
    let bot = Bot::default();
    let ran = bot.ran.clone();
    let (ended, answers) = play(
        bot,
        "frames 1
fram 2
key tap KeyWW
frames 1
",
    );
    assert_eq!(answers.len(), 4, "{answers:?}");
    assert_eq!(answers[1], "err unknown command: fram 2");
    assert_eq!(ran.load(Ordering::SeqCst), 2, "the run went on");
    assert_eq!(
        ended,
        Err("2 commands were answered err, the first: err unknown command: fram 2".into())
    );
    let (ended, _) = play(
        Bot::default(),
        "bogus
quit
",
    );
    assert_eq!(
        ended,
        Err("1 command was answered err, the first: err unknown command: bogus".into())
    );
    assert_eq!(
        play(
            Bot::default(),
            "frames 1
quit
"
        )
        .0,
        Ok(())
    );
}

/// A script that just ends, ends the run: every command was answered.
#[test]
fn a_run_ends_with_its_script() {
    let bot = Bot::default();
    let (ran, closed) = (bot.ran.clone(), bot.closed.clone());
    let (ended, answers) = play(bot, "frames 1\nframes 2");
    assert_eq!(ended, Ok(()));
    assert_eq!(answers.len(), 2);
    assert!(answers[1].starts_with("ok frames 2 "), "{answers:?}");
    assert_eq!(ran.load(Ordering::SeqCst), 3);
    assert_eq!(closed.load(Ordering::SeqCst), 0, "no quit signal, no close");
    assert_eq!(play(Bot::default(), ""), (Ok(()), vec![]));
}

/// When the game exits by itself the answer is `exit` and the run is over.
#[test]
fn a_run_whose_game_exits_answers_exit() {
    let bot = Bot {
        exit_on_frame: Some(3),
        ..Bot::default()
    };
    let ran = bot.ran.clone();
    let (ended, answers) = play(bot, "frames 2\nframes 10\nstatus\nframes 1\n");
    assert_eq!(ended, Ok(()));
    assert_eq!(answers.len(), 2, "{answers:?}");
    assert_eq!(answers[1], "exit");
    assert_eq!(ran.load(Ordering::SeqCst), 3);
}

/// When the game fails to draw the answer is `err frame: ...` and the run
/// ends with that error.
#[test]
fn a_run_whose_game_fails_to_draw_says_so_and_fails() {
    let bot = Bot {
        fail_on_render: Some(2),
        ..Bot::default()
    };
    let (ended, answers) = play(bot, "frames 1\nframes 3\nstatus\n");
    assert_eq!(ended, Err("the surface is gone".into()));
    assert_eq!(answers.len(), 2, "{answers:?}");
    assert_eq!(answers[1], "err frame: the surface is gone");
}

/// A run draws pictures: a game with no offscreen surface is told nothing
/// was drawn, one with a surface gets its shot.
#[test]
fn a_run_takes_shots_through_the_games_surface() {
    let bot = Bot {
        surface: Surface::Saves,
        ..Bot::default()
    };
    let (ended, answers) = play(bot, "shot one.png\nquit\n");
    assert_eq!(ended, Ok(()));
    assert_eq!(answers, ["ok shot one.png", "ok quit"]);
    let (_, answers) = play(Bot::default(), "shot one.png\n");
    assert!(
        answers[0].starts_with("err shot one.png: nothing was drawn"),
        "{answers:?}"
    );
}
