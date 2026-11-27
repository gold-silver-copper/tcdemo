//! The window layer every gameta game stands on: a winit window and its
//! loop, input (keys, mouse with capture, wheel, typing, gamepads) and a
//! fixed-step clock. Pixels reach the window only through wgpu: a game
//! makes its surface from [`Ctx::window`] with engine/gpu
//! (`gpu::Surface`).
//!
//! Feature `pads` (default): gilrs gamepads; without access to the devices
//! pads stay silent. Pads
//! are read when a frame runs, so an idle [`Pace::OnDemand`] window sees a
//! pad press at its next frame, not at once.
//!
//! # A game
//!
//! ```no_run
//! use window::{Clock, Config, Ctx, Game, Input, KeyCode, Pace, SIXTY_HZ, run};
//!
//! struct Dot { x: f32 }
//!
//! impl Game for Dot {
//!     // Once a frame: menus, camera, anything that isn't the simulation.
//!     fn frame(&mut self, ctx: &mut Ctx, input: &mut Input, _dt: f32) {
//!         if input.key_pressed(KeyCode::Escape) { ctx.exit() }
//!     }
//!     // At the clock's fixed rate.
//!     fn step(&mut self, _ctx: &mut Ctx, input: &mut Input, dt: f32) {
//!         self.x += input.axis(KeyCode::ArrowRight, KeyCode::ArrowLeft) * 200.0 * dt;
//!     }
//!     // Draw `self.x` with engine/gpu here.
//!     fn render(&mut self, _ctx: &mut Ctx, _blend: f32) -> Result<(), String> {
//!         Ok(())
//!     }
//! }
//!
//! let config = Config { fixed: Some(Clock::new(60, 3)), pace: Pace::Timer(SIXTY_HZ), ..Config::new("dot") };
//! run(config, Dot { x: 0.0 }).map(drop)
//! # ;
//! ```
//!
//! # The rules
//!
//! - **Order each frame**: [`Game::frame`] once (real `dt`, at most
//!   [`MAX_DT`]), [`Game::step`] as often as the [`Clock`] says (never
//!   without [`Config::fixed`]), then [`Game::render`] with the blend.
//! - **Input**: the frame sees what happened since the last frame; the steps
//!   see what happened since the last step, so a press is kept until a step
//!   reads it. [`Input::take`] uses a press up (for the steps too, when the
//!   frame takes it). Presses ignore key repeat; [`Input::typed`] and
//!   [`Input::text`] keep repeats. A press the system makes up as focus
//!   comes back is dropped. Losing focus lets go of every key and
//!   button; a pad that disconnects lets go of its own.
//! - **Drawing** waits for the window: [`Game::render`] runs when the window
//!   allows a frame (on Wayland never while it is out of sight, so a GPU
//!   present never waits on a hidden window) and never while it is known to
//!   be hidden. Updates never wait for drawing.
//! - **Pacing** ([`Pace`]): a frame timer (bare's [`SIXTY_HZ`], keeps updating
//!   while hidden), continuous (the compositor paces it; a window out of
//!   sight still updates every [`RETRY`]), or on demand: a
//!   frame for input the game calls dirty ([`Game::event`]), for
//!   [`Ctx::redraw`], or at a [`Ctx::wake_at`] deadline that holds until it
//!   is reached or [`Ctx::cancel_wake`]ed. Count deadlines from [`Ctx::now`].
//! - **Pointer** ([`Capture`]): `Locked` (raw motion, mouse look) falls back
//!   to `Confined` where the platform can't lock (X11). Focus loss lets go;
//!   focus coming back holds again and drops the motion that arrives
//!   before the first frame back (a pointer warped in reads as one big jump).
//!   Motion comes in two fields: [`Input::look`], raw motion only while the
//!   pointer is held (what turns a view), and [`Input::cursor_delta`], a free
//!   cursor's motion (what moves a hover). A cursor crossing the window
//!   turns nothing.
//! - **Window**: the title is sent only when it changes ([`Ctx::set_title`]);
//!   [`Config::app_id`] names the app to the compositor; frames are physical pixels.
//! - [`Headless`] runs the same game without a window, on a clock the caller moves.
//! - [`script`] runs it from text commands with its frames drawn offscreen
//!   and saved as PNG on request: a game offers it with one flag, and tours,
//!   bots and frame-time checks need no display.
//! - [`launch`] starts a game from its command line: `--seed N` and
//!   `--script WxH` are the engine's ([`Launch`]), and a scripted game is
//!   made inside its run. [`keys`] names keys for scripts and menus.

mod clock;
pub mod data;
pub mod font;
mod game;
mod headless;
mod input;
pub mod keys;
mod launch;
mod pace;
pub mod png;
mod quit;
mod run;
mod script;

pub use clock::Clock;
pub use data::{cache_dir, data_dir, scripted};
pub use game::{Config, Ctx, Game, MAX_DT};
#[cfg(feature = "pads")]
pub use gilrs;
pub use headless::Headless;
pub use input::{Button, Capture, DEAD_ZONE, Input, Mods, deadzone};
#[cfg(feature = "pads")]
pub use input::{Pad, PadId};
pub use launch::{Launch, Seeded, launch};
pub use pace::{Pace, RETRY, SIXTY_HZ};
pub use run::run;
pub use script::{Offscreen, Script, script};
pub use winit;
pub use winit::event::MouseButton;
pub use winit::keyboard::KeyCode;
