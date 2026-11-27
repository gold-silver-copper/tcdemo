//! The loop without a window, on a clock the caller moves: tests and
//! headless runs drive the same [`Game`] the window runs.

use crate::game::{Canvas, Config, Core, Game, Out};
use crate::input::Input;
use std::time::{Duration, Instant};

pub struct Headless<G> {
    core: Core<G>,
    out: Out,
    now: Instant,
}

impl<G: Game> Headless<G> {
    /// Opens `game` on a canvas of `config.size` pixels, focused.
    pub fn new(config: &Config, game: G) -> Result<Headless<G>, String> {
        Headless::open(config, game, None)
    }

    /// Like [`Headless::new`], but the game's surface draws offscreen and
    /// saves the frames `offscreen` asks for ([`crate::script`]).
    pub fn offscreen(
        config: &Config,
        game: G,
        offscreen: crate::Offscreen,
    ) -> Result<Headless<G>, String> {
        Headless::open(config, game, Some(offscreen))
    }

    fn open(
        config: &Config,
        game: G,
        offscreen: Option<crate::Offscreen>,
    ) -> Result<Headless<G>, String> {
        let size = config.size.map(|v| v.max(0.0).round() as u32);
        let mut h = Headless {
            core: Core::new(config, game),
            out: Out::Headless(Canvas {
                size,
                title: config.title.clone(),
                offscreen,
            }),
            now: Instant::now(),
        };
        h.core.input(|i| {
            i.size = size;
            i.scale = 1.0;
        });
        h.core.focus(&mut h.out, true);
        h.core.open(&mut h.out, h.now)?;
        Ok(h)
    }

    /// What the player does before the next frame (`Input::press`, `cursor`,
    /// `text`, ...). It reaches the frame and the steps alike.
    pub fn input(&mut self, f: impl Fn(&mut Input)) {
        self.core.input(f);
    }

    /// The input the next frame will see.
    pub fn peek(&self) -> &Input {
        self.core.peek()
    }

    /// The window gains or loses focus: losing it lets go of everything held.
    pub fn focus(&mut self, on: bool) {
        self.core.focus(&mut self.out, on);
    }

    /// The window goes out of sight or comes back: while hidden, frames and
    /// steps go on and nothing is drawn.
    pub fn hide(&mut self, hidden: bool) {
        self.core.state.pacer.hidden(hidden);
    }

    /// Moves the clock on by `elapsed` and runs one frame.
    pub fn frame(&mut self, elapsed: Duration) -> Result<(), String> {
        self.now += elapsed;
        self.core.tick(&mut self.out, self.now)
    }

    /// The game must end (a quit signal): asked to close once, then exited whatever it answers.
    pub fn quit(&mut self) {
        self.core.quit(&mut self.out, self.now);
    }

    /// The game asked to exit ([`crate::Ctx::exit`]).
    pub fn exited(&self) -> bool {
        self.core.state.exit
    }

    pub fn now(&self) -> Instant {
        self.now
    }

    pub fn title(&self) -> &str {
        match &self.out {
            Out::Headless(c) => &c.title,
            Out::Window(s) => &s.title,
        }
    }

    pub fn game(&self) -> &G {
        &self.core.game
    }

    pub fn game_mut(&mut self) -> &mut G {
        &mut self.core.game
    }
}
