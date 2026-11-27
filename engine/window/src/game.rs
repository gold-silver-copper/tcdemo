//! The game's side of the loop: the [`Game`] trait, what it can ask of its
//! window ([`Ctx`]), and the frame logic shared by the window and the
//! headless runner.

use crate::clock::Clock;
use crate::input::{Capture, Input};
use crate::pace::{Pace, Pacer, SIXTY_HZ};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::event::WindowEvent;
use winit::event_loop::OwnedDisplayHandle;
use winit::window::{CursorGrabMode, Window};

/// A frame's `dt` never exceeds this, however long the frame took.
pub const MAX_DT: Duration = Duration::from_millis(100);

/// A game on the loop. Each frame runs, in order:
///
/// 1. [`frame`](Game::frame) once, with the real time since the last frame
///    (at most [`MAX_DT`]) and the input since the last frame: menus, camera,
///    HUD, audio knobs.
/// 2. [`step`](Game::step) as many times as the [`Clock`] says are due (none
///    without [`Config::fixed`]), each with the fixed step and the input
///    since the last step. One-shots are kept until a step has read them, so
///    a tap on a frame with no step is not lost and two steps in one frame
///    never both see it. A press the frame [`take`](Input::take)s is gone for
///    the steps too (a pause menu eating Escape).
/// 3. [`render`](Game::render), `blend` of the way from the last step to the
///    next, when the window allows a frame (never while it is out of sight:
///    the game keeps updating, it just isn't drawn).
///
/// Held buttons, the cursor, focus, size and pads are the same in both inputs.
pub trait Game {
    /// The window is open (a GPU game makes its surface here).
    fn open(&mut self, _ctx: &mut Ctx) -> Result<(), String> {
        Ok(())
    }
    /// The window is now `size` physical pixels (never 0 wide or high).
    fn resized(&mut self, _ctx: &mut Ctx, _size: [u32; 2]) {}
    /// Every window event, before the loop reads it. With [`Pace::OnDemand`]
    /// an input event draws a frame only when this returns `true`
    /// (fusion skips cursor moves that change no hover).
    fn event(&mut self, _ctx: &mut Ctx, _event: &WindowEvent) -> bool {
        true
    }
    fn frame(&mut self, _ctx: &mut Ctx, _input: &mut Input, _dt: f32) {}
    fn step(&mut self, _ctx: &mut Ctx, _input: &mut Input, _dt: f32) {}
    fn render(&mut self, ctx: &mut Ctx, blend: f32) -> Result<(), String>;
    /// The window's close button: exits unless the game says otherwise.
    fn close(&mut self, ctx: &mut Ctx) {
        ctx.exit();
    }
    /// One line on the game's state for a script (`status` in
    /// [`crate::script`]): what a test needs to check play, such as where the
    /// player is. Empty by default.
    fn status(&self) -> String {
        String::new()
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub title: String,
    /// The Wayland app id and X11 class (each game its own name).
    pub app_id: String,
    /// Logical size the window opens at (the headless runner's physical size).
    pub size: [f64; 2],
    /// The smallest logical size the window may be made, if any.
    pub min_size: Option<[f64; 2]>,
    pub pace: Pace,
    /// The fixed step, if the game has one.
    pub fixed: Option<Clock>,
}

impl Config {
    /// `name` is the title and the app id; 1600 x 900, [`Pace::Continuous`], no fixed step.
    pub fn new(name: &str) -> Config {
        Config {
            title: name.into(),
            app_id: name.into(),
            size: [1600.0, 900.0],
            min_size: None,
            pace: Pace::Continuous,
            fixed: None,
        }
    }
}

/// The loop's own state that a game changes through [`Ctx`].
pub(crate) struct State {
    pub pacer: Pacer,
    pub exit: bool,
    pub focused: bool,
    /// What the game asked for, applied again whenever focus comes back.
    pub wanted: Capture,
    pub captured: Capture,
}

/// Where frames go.
pub(crate) enum Out {
    Window(Shown),
    Headless(Canvas),
}

pub(crate) struct Shown {
    pub window: Arc<Window>,
    pub display: OwnedDisplayHandle,
    pub title: String,
}

pub(crate) struct Canvas {
    pub size: [u32; 2],
    pub title: String,
    /// Set in a scripted run: the game's surface draws offscreen and saves the frames asked for.
    pub offscreen: Option<crate::Offscreen>,
}

impl Out {
    fn grab(&self, want: Capture) -> Capture {
        let Out::Window(s) = self else { return want };
        let w = &s.window;
        let got = match want {
            Capture::Locked if w.set_cursor_grab(CursorGrabMode::Locked).is_ok() => Capture::Locked,
            Capture::Locked | Capture::Confined
                if w.set_cursor_grab(CursorGrabMode::Confined).is_ok() =>
            {
                Capture::Confined
            }
            _ => Capture::Off,
        };
        if got == Capture::Off {
            // Letting go of a pointer that isn't held changes nothing.
            let _ = w.set_cursor_grab(CursorGrabMode::None);
        }
        w.set_cursor_visible(got == Capture::Off);
        got
    }

    pub fn size(&self) -> [u32; 2] {
        match self {
            Out::Window(s) => {
                let size = s.window.inner_size();
                [size.width, size.height]
            }
            Out::Headless(c) => c.size,
        }
    }

    pub fn scale(&self) -> f64 {
        match self {
            Out::Window(s) => s.window.scale_factor(),
            Out::Headless(_) => 1.0,
        }
    }
}

/// What a game can do to its window from inside the loop.
pub struct Ctx<'a> {
    pub(crate) out: &'a mut Out,
    pub(crate) state: &'a mut State,
    pub(crate) now: Instant,
}

impl Ctx<'_> {
    /// The window; `None` in the headless runner.
    pub fn window(&self) -> Option<&Arc<Window>> {
        match &*self.out {
            Out::Window(s) => Some(&s.window),
            Out::Headless(_) => None,
        }
    }

    /// In a [`script`](crate::script)ed run, where frames are drawn offscreen
    /// and which of them to save; `None` with a window and in plain headless runs.
    pub fn offscreen(&self) -> Option<&crate::Offscreen> {
        match &*self.out {
            Out::Headless(c) => c.offscreen.as_ref(),
            Out::Window(_) => None,
        }
    }

    /// For wgpu's GL backend on Wayland; `None` in the headless runner.
    pub fn display(&self) -> Option<OwnedDisplayHandle> {
        match &*self.out {
            Out::Window(s) => Some(s.display.clone()),
            Out::Headless(_) => None,
        }
    }

    /// The window's inner size in physical pixels.
    pub fn size(&self) -> [u32; 2] {
        self.out.size()
    }

    pub fn scale(&self) -> f64 {
        self.out.scale()
    }

    /// When this frame started: the time to count deadlines from (virtual in
    /// the headless runner).
    pub fn now(&self) -> Instant {
        self.now
    }

    /// The time a frame has: the display's period (a 60 Hz display's
    /// 16.7 ms, a 144 Hz one's 6.9 ms), or the game's own [`Pace::Timer`]
    /// period when that is longer. What a game's pace control counts late
    /// and on time against (`gpu::Budget`). 60 Hz in the headless runner
    /// (a script's frames are a 60th of a second) and for a display that
    /// does not say.
    pub fn budget(&self) -> Duration {
        let display = match &*self.out {
            Out::Window(s) => s
                .window
                .current_monitor()
                .and_then(|m| m.refresh_rate_millihertz())
                .filter(|mhz| *mhz > 0)
                .map(|mhz| Duration::from_secs(1000) / mhz),
            Out::Headless(_) => None,
        }
        .unwrap_or(SIXTY_HZ);
        match self.state.pacer.pace() {
            Pace::Timer(period) => display.max(period),
            Pace::Continuous | Pace::OnDemand => display,
        }
    }

    /// Ends the loop after this callback.
    pub fn exit(&mut self) {
        self.state.exit = true;
    }

    /// Draw another frame soon ([`Pace::OnDemand`]).
    pub fn redraw(&mut self) {
        self.state.pacer.redraw();
    }

    /// Draw a frame at `at` at the latest. The deadline holds until it is
    /// reached or cancelled, whatever frames or events come first; with
    /// several, the earliest wins.
    pub fn wake_at(&mut self, at: Instant) {
        self.state.pacer.wake_at(at);
    }

    pub fn cancel_wake(&mut self) {
        self.state.pacer.cancel_wake();
    }

    /// This frame could not be shown (a GPU surface refused it): try again after a pause.
    pub fn retry_later(&mut self) {
        self.state.pacer.retry_later(self.now);
    }

    /// The window is hidden; presenting is skipped while it is.
    pub fn hidden(&self) -> bool {
        self.state.pacer.is_hidden()
    }

    /// Holds the pointer as asked, as far as the platform allows, and says
    /// how it is held now. Losing focus lets go; getting it back holds again.
    /// Asking again for what was asked last changes nothing (the window is
    /// not told again: a game may ask every frame).
    pub fn capture(&mut self, want: Capture) -> Capture {
        if want == self.state.wanted {
            return self.state.captured;
        }
        self.state.wanted = want;
        self.state.captured = if self.state.focused {
            self.out.grab(want)
        } else {
            Capture::Off
        };
        self.state.captured
    }

    /// Sets the title; the window is told only when it changes.
    pub fn set_title(&mut self, title: &str) {
        match self.out {
            Out::Window(s) if s.title != title => {
                s.window.set_title(title);
                title.clone_into(&mut s.title);
            }
            Out::Window(_) => {}
            Out::Headless(c) => title.clone_into(&mut c.title),
        }
    }
}

/// The frame logic, the same for the window and the headless runner.
pub(crate) struct Core<G> {
    pub game: G,
    frame_in: Input,
    step_in: Input,
    clock: Option<Clock>,
    pub state: State,
    last: Option<Instant>,
    /// Focus just came back: motion before the next frame is dropped (a
    /// pointer warped in from elsewhere reads as one huge jump).
    skip_motion: bool,
}

impl<G: Game> Core<G> {
    pub fn new(config: &Config, game: G) -> Core<G> {
        Core {
            game,
            frame_in: Input::default(),
            step_in: Input::default(),
            clock: config.fixed,
            state: State {
                pacer: Pacer::new(config.pace),
                exit: false,
                focused: false,
                wanted: Capture::Off,
                captured: Capture::Off,
            },
            last: None,
            skip_motion: false,
        }
    }

    /// Changes both inputs the same way (what the player did reaches the
    /// frame and the steps alike).
    pub fn input(&mut self, f: impl Fn(&mut Input)) {
        f(&mut self.frame_in);
        f(&mut self.step_in);
    }

    /// The input the next frame will see.
    pub fn peek(&self) -> &Input {
        &self.frame_in
    }

    /// The game opens at `now`: the first frame's time counts from here.
    pub fn open(&mut self, out: &mut Out, now: Instant) -> Result<(), String> {
        self.last = Some(now);
        self.call(out, now, |g, ctx| g.open(ctx))
    }

    pub fn call<R>(
        &mut self,
        out: &mut Out,
        now: Instant,
        f: impl FnOnce(&mut G, &mut Ctx) -> R,
    ) -> R {
        let r = f(
            &mut self.game,
            &mut Ctx {
                out,
                state: &mut self.state,
                now,
            },
        );
        self.sync();
        r
    }

    fn sync(&mut self) {
        let captured = self.state.captured;
        self.input(|i| i.captured = captured);
    }

    pub fn focus(&mut self, out: &mut Out, on: bool) {
        self.state.focused = on;
        self.input(|i| {
            i.focused = on;
            if !on {
                i.release_all();
            }
        });
        self.state.captured = out.grab(if on { self.state.wanted } else { Capture::Off });
        self.skip_motion |= on;
        self.sync();
    }

    /// The game must end (a quit signal): it may still save from
    /// [`Game::close`], but the loop ends whatever it answers.
    pub fn quit(&mut self, out: &mut Out, now: Instant) {
        self.call(out, now, |g, ctx| g.close(ctx));
        self.state.exit = true;
    }

    /// One frame at `now`: frame, the steps due, render.
    pub fn tick(&mut self, out: &mut Out, now: Instant) -> Result<(), String> {
        self.update(out, now);
        self.render(out, now)
    }

    /// The game's side of a frame at `now`: frame, then the steps due.
    pub fn update(&mut self, out: &mut Out, now: Instant) {
        if self.state.exit {
            return;
        }
        self.state.pacer.framed(now);
        let elapsed = self
            .last
            .map_or(Duration::ZERO, |l| now.saturating_duration_since(l));
        self.last = Some(now);
        if std::mem::take(&mut self.skip_motion) {
            self.input(|i| {
                i.look = [0.0; 2];
                i.cursor_delta = [0.0; 2];
            });
        }
        let Core {
            game,
            frame_in,
            step_in,
            clock,
            state,
            ..
        } = self;
        let mut ctx = Ctx { out, state, now };

        let fresh = frame_in.pressed_all().to_vec();
        game.frame(&mut ctx, frame_in, elapsed.min(MAX_DT).as_secs_f32());
        for b in fresh.into_iter().filter(|b| !frame_in.pressed(*b)) {
            step_in.take(b);
        }
        frame_in.seen();
        step_in.captured = ctx.state.captured;

        if let Some(clock) = clock {
            let dt = clock.step().as_secs_f32();
            for _ in 0..clock.advance(elapsed) {
                if ctx.state.exit {
                    break;
                }
                game.step(&mut ctx, step_in, dt);
                step_in.seen();
            }
        } else {
            step_in.seen();
        }
        self.sync();
    }

    /// Draws the latest update, unless the window is known to be hidden
    /// (nothing would show, and a GPU present could wait for a frame the
    /// compositor never asks for).
    pub fn render(&mut self, out: &mut Out, now: Instant) -> Result<(), String> {
        if self.state.exit {
            return Ok(());
        }
        let drawn = if self.state.pacer.is_hidden() {
            Ok(())
        } else {
            let blend = self.clock.as_ref().map_or(0.0, Clock::blend);
            self.call(out, now, |g, ctx| g.render(ctx, blend))
        };
        self.state.pacer.drawn(now);
        drawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pace::RETRY;

    const SECOND: Duration = Duration::from_secs(1);

    /// A game that asks its window for one thing in each callback.
    #[derive(Default)]
    struct Asker {
        in_frame: Option<fn(&mut Ctx)>,
        in_render: Option<fn(&mut Ctx)>,
        /// Says no to closing (unsaved work) and counts the asks.
        refuses_close: bool,
        asked_to_close: u32,
    }

    impl Game for Asker {
        fn frame(&mut self, ctx: &mut Ctx, _input: &mut Input, _dt: f32) {
            if let Some(ask) = self.in_frame.take() {
                ask(ctx);
            }
        }
        fn render(&mut self, ctx: &mut Ctx, _blend: f32) -> Result<(), String> {
            if let Some(ask) = self.in_render.take() {
                ask(ctx);
            }
            Ok(())
        }
        fn close(&mut self, ctx: &mut Ctx) {
            self.asked_to_close += 1;
            if !self.refuses_close {
                ctx.exit();
            }
        }
    }

    /// A close request (the window's button) is the game's to refuse; a
    /// quit signal asks once more and ends the loop whatever it answers.
    #[test]
    fn a_close_the_game_refuses_leaves_it_running_and_a_quit_does_not() {
        let now = Instant::now();
        let game = Asker {
            refuses_close: true,
            ..Asker::default()
        };
        let (mut core, mut out) = idle(game, now);
        core.call(&mut out, now, |g, ctx| g.close(ctx));
        assert!(!core.state.exit, "the game said no");
        core.quit(&mut out, now);
        assert!(core.state.exit);
        assert_eq!(core.game.asked_to_close, 2);
    }

    /// An on-demand window with no pixels behind it, its first frame run at `now`.
    fn idle(game: Asker, now: Instant) -> (Core<Asker>, Out) {
        let config = Config {
            pace: Pace::OnDemand,
            ..Config::new("asker")
        };
        let mut out = Out::Headless(Canvas {
            size: [8, 8],
            title: String::new(),
            offscreen: None,
        });
        let mut core = Core::new(&config, game);
        assert!(core.state.pacer.due(now), "a new window draws at once");
        assert_eq!(core.tick(&mut out, now), Ok(()));
        (core, out)
    }

    /// What the game asks for during a frame stands when the frame is over:
    /// a redraw asked from `frame` draws another frame.
    #[test]
    fn a_redraw_asked_during_a_frame_draws_another() {
        let now = Instant::now();
        let (mut core, _) = idle(Asker::default(), now);
        assert!(
            !core.state.pacer.due(now),
            "nothing asked: an idle window sleeps"
        );
        let game = Asker {
            in_frame: Some(|ctx| ctx.redraw()),
            ..Asker::default()
        };
        let (mut core, mut out) = idle(game, now);
        assert!(core.state.pacer.due(now));
        assert_eq!(core.tick(&mut out, now), Ok(()));
        assert!(!core.state.pacer.due(now), "asked once, drawn once");
    }

    /// A deadline counted from `Ctx::now` wakes the loop then; a later frame
    /// can cancel it.
    #[test]
    fn a_deadline_set_during_a_frame_wakes_the_loop_until_cancelled() {
        let now = Instant::now();
        let game = Asker {
            in_frame: Some(|ctx| ctx.wake_at(ctx.now() + SECOND)),
            ..Asker::default()
        };
        let (mut core, mut out) = idle(game, now);
        assert_eq!(core.state.pacer.until(), Some(now + SECOND));
        assert!(!core.state.pacer.due(now + SECOND / 2));
        core.game.in_render = Some(|ctx| ctx.cancel_wake());
        assert_eq!(core.tick(&mut out, now + SECOND / 2), Ok(()));
        assert_eq!(core.state.pacer.until(), None);
        assert!(!core.state.pacer.due(now + SECOND));
    }

    /// A frame the game could not show is tried again a pause after the
    /// frame started, and not before.
    #[test]
    fn a_frame_the_game_could_not_show_is_tried_again_later() {
        let now = Instant::now();
        let game = Asker {
            in_render: Some(|ctx| ctx.retry_later()),
            ..Asker::default()
        };
        let (mut core, _) = idle(game, now);
        assert_eq!(core.state.pacer.until(), Some(now + RETRY));
        core.state.pacer.redraw();
        assert!(!core.state.pacer.due(now + RETRY / 2));
        assert!(core.state.pacer.due(now + RETRY));
    }
}
