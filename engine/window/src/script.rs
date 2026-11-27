//! A game run by a script instead of a person: no window, a virtual clock at
//! 60 frames a second, input from text lines, pictures saved on request.
//! Any game can offer it with one flag (`nightline --script`): its
//! [`gpu::Surface`](../gpu) draws into an offscreen picture when there is no
//! window, so the game's own drawing code runs unchanged.
//!
//! One command a line; each is answered with one line (`ok ...` or
//! `err ...`) before the next is read, so a program on the other end of a
//! pipe can play in lockstep (read a picture, decide, send keys). Input goes
//! through the same rules as a window's: a pointer move is motion over a free
//! pointer, raw motion counts only while the pointer is held; a held
//! modifier key (Shift, Control, Alt, Super, either side) sets
//! [`Input::mods`] as the system would. Not sent: [`Game::event`] (a game
//! that needs it adds it here first). The game is made inside the run, where
//! [`crate::data_dir`] has nothing, on any thread: a script never reads or
//! writes the player's settings or saves. (`SCRIPT_DATA_HOME`, an absolute
//! folder of the script's own, stands in for them: run a script twice with
//! the same one to test what a game keeps between runs.)
//!
//! ```text
//! frames N            run N >= 1 frames (1/60 s each)  -> ok frames N ms p50 A p95 B max C
//!                                                         [cpu p50 D p95 E max F gpu p50 G p95 H max I]
//! key down|up|tap K   a key by its code name (KeyW, Space, Enter, Escape, ArrowLeft, ShiftLeft, ...:
//!                     crate::keys); tap = down now, up after the next frame
//! mouse down|up|tap B left | right | middle
//! move DX DY          raw pointer motion (Input::look; only while the game holds the pointer)
//! cursor X Y          pointer position, pixels from the top left (a free pointer's move is Input::cursor_delta)
//! wheel DX DY         the wheel, in lines; positive is up/away
//! focus on|off        the window gains or loses focus (losing it lets go of keys, buttons and the pointer)
//! type TEXT           TEXT typed, as written after `type ` (spaces kept)
//! wait TEXT [N]       frames until the game's status holds TEXT, at most N (600: ten seconds)
//!                                                       -> ok wait FRAMES (0: it held TEXT already;
//!                                                          `ok wait stopped after FRAMES frames` on a quit)
//! shot PATH           run one frame and save it as PNG  -> ok shot PATH
//! status              the game's own line on its state  -> ok status TEXT (Game::status; runs no frame)
//! quit                stop                              -> ok quit
//! ```
//!
//! A quit signal (SIGTERM, SIGINT, SIGHUP) asks the game to close and ends
//! the run (answer `exit`, status 0), as in a window.
//!
//! A run in which any command was answered `err` goes on to its end and
//! then fails ([`script`] returns the count and the first such answer), so a
//! script with a typo never passes for one that worked.
//!
//! Blank lines and `#` comments are skipped. When the game exits by itself
//! the answer is `exit`; when it fails to draw, `err frame: ...` and the run
//! ends with that error. Frame times are wall time per frame with the GPU
//! waited on (an offscreen frame is finished before the next starts), so
//! `p95`/`max` show spikes. When the game draws through an offscreen
//! surface, the same frames follow split in two: `cpu`, the frame until the
//! game handed its picture over (its update and its drawing calls), and
//! `gpu`, the wait from there until the GPU had finished it. The two add up
//! to the frame; a GPU that works while the game is still drawing shows
//! under `cpu` for that part. The first three numbers are where they always
//! were, so a reader of `p50`/`p95`/`max` takes the whole frame's.

use crate::data::Scripted;
use crate::game::{Config, Game};
use crate::headless::Headless;
use crate::input::{Button, Capture, Input, Mods};
use crate::pace::SIXTY_HZ;
use crate::quit::QuitSignals;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;
use winit::event::MouseButton;
use winit::keyboard::{Key, KeyCode};

/// Where a scripted run's pictures go: the runner asks for the next frame to
/// be saved, the game's offscreen surface saves it when it presents.
#[derive(Clone, Default)]
pub struct Offscreen {
    inner: Arc<Mutex<Shot>>,
}

#[derive(Default)]
struct Shot {
    wanted: Option<PathBuf>,
    done: Option<Result<PathBuf, String>>,
    /// How long the frame's surface waited for the GPU (ms), until taken.
    waited: Option<f64>,
}

impl Offscreen {
    /// The path the frame being presented should be saved to, if any (taken:
    /// asked once, saved once).
    pub fn wanted(&self) -> Option<PathBuf> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .wanted
            .take()
    }

    /// The surface saved the frame (or failed to).
    pub fn saved(&self, result: Result<PathBuf, String>) {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .done = Some(result);
    }

    /// The surface waited `ms` milliseconds for the GPU to finish the frame
    /// it presented (the `gpu` part of a scripted frame's time).
    pub fn waited(&self, ms: f64) {
        let mut s = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        s.waited = Some(s.waited.unwrap_or(0.0) + ms);
    }

    fn take_waited(&self) -> Option<f64> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .waited
            .take()
    }

    fn want(&self, path: PathBuf) {
        let mut s = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        s.wanted = Some(path);
        s.done = None;
    }

    fn result(&self) -> Option<Result<PathBuf, String>> {
        let mut s = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        s.wanted = None;
        s.done.take()
    }
}

/// A scripted run that the caller steps one command at a time, reading the
/// game between commands (a test watching what a script does to it). With
/// `pictures` off it needs no GPU: the game gets no offscreen surface, and
/// `shot` runs its frame and answers that nothing was saved.
pub struct Script<G> {
    h: Headless<G>,
    offscreen: Option<Offscreen>,
    times: Times,
    release: Vec<Button>,
    _scripted: Scripted,
}

impl<G: Game> Script<G> {
    /// The game `make` makes (made inside the run: it and every thread it
    /// starts read and write no player data), at `size` pixels. A game that
    /// cannot be made is the run's error.
    pub fn new(
        config: &Config,
        make: impl FnOnce() -> Result<G, String>,
        size: [u32; 2],
        pictures: bool,
    ) -> Result<Script<G>, String> {
        let scripted = Scripted::begin();
        let game = make()?;
        let config = Config {
            size: size.map(f64::from),
            ..config.clone()
        };
        let offscreen = pictures.then(Offscreen::default);
        let h = match &offscreen {
            Some(o) => Headless::offscreen(&config, game, o.clone())?,
            None => Headless::new(&config, game)?,
        };
        Ok(Script {
            h,
            offscreen,
            times: Times::default(),
            release: Vec::new(),
            _scripted: scripted,
        })
    }

    pub fn game(&self) -> &G {
        self.h.game()
    }

    /// The game ended itself.
    pub fn exited(&self) -> bool {
        self.h.exited()
    }

    /// A quit signal: the game may save, the loop ends.
    pub fn quit(&mut self) {
        self.h.quit();
    }

    /// Runs one command line (not `quit`, which is the caller's): its
    /// answer, None for a blank line or a comment, an error when the game
    /// fails to draw. `stop` is asked between the frames of `frames N`.
    pub fn command(
        &mut self,
        line: &str,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<String>, String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let h = &mut self.h;
        Ok(Some(match words.as_slice() {
            [] => return Ok(None),
            [w, ..] if w.starts_with('#') => return Ok(None),
            ["frames", n] => match n.parse::<u32>() {
                Ok(n) if n > 0 => {
                    self.times = Times::default();
                    for _ in 0..n {
                        frame(
                            h,
                            self.offscreen.as_ref(),
                            &mut self.times,
                            &mut self.release,
                        )?;
                        if h.exited() || stop() {
                            break;
                        }
                    }
                    self.times.answer()
                }
                _ => format!("err not a frame count (1 or more): {n}"),
            },
            ["key", how, name] => match crate::keys::by_name(name) {
                Some(k) => press(h, &mut self.release, how, Button::Key(k)),
                None => format!("err unknown key {name}"),
            },
            ["type", ..] => {
                // Everything after `type ` as it is written, spaces kept.
                let text = line.trim_start().get(5..).unwrap_or_default();
                h.input(|i| {
                    i.text.push_str(text);
                    i.typed
                        .extend(text.chars().map(|c| Key::Character(c.to_string().into())));
                });
                "ok type".into()
            }
            ["focus", how @ ("on" | "off")] => {
                h.focus(*how == "on");
                format!("ok focus {how}")
            }
            ["wheel", dx, dy] => match (number(dx), number(dy)) {
                (Some(dx), Some(dy)) => {
                    h.input(|i| {
                        i.wheel[0] += dx;
                        i.wheel[1] += dy;
                    });
                    "ok wheel".into()
                }
                _ => format!("err the wheel must be a number within {LIMIT}: {dx} {dy}"),
            },
            ["wait", text] => self.wait(text, WAIT, stop)?,
            ["wait", text, n] => match n.parse::<u32>() {
                Ok(n) if n > 0 => self.wait(text, n, stop)?,
                _ => format!("err not a frame count (1 or more): {n}"),
            },
            ["mouse", how, name] => match mouse(name) {
                Some(b) => press(h, &mut self.release, how, Button::Mouse(b)),
                None => format!("err unknown mouse button {name}"),
            },
            ["move", dx, dy] => match (number(dx), number(dy)) {
                (Some(dx), Some(dy)) => {
                    let i = h.peek();
                    if i.focused && i.captured != Capture::Off {
                        h.input(|i| i.raw_motion([dx, dy]));
                        "ok move".into()
                    } else {
                        "ok move ignored: the game does not hold the pointer (cursor X Y moves it)"
                            .into()
                    }
                }
                _ => format!("err motion must be a number within {LIMIT}: {dx} {dy}"),
            },
            ["cursor", x, y] => match (number(x), number(y)) {
                (Some(x), Some(y)) => {
                    h.input(|i| i.moved_to([x, y], i.captured == Capture::Off));
                    "ok cursor".into()
                }
                _ => format!("err a position must be a number within {LIMIT}: {x} {y}"),
            },
            ["shot", path] => {
                if let Some(o) = &self.offscreen {
                    o.want(PathBuf::from(path));
                }
                self.times = Times::default();
                frame(
                    h,
                    self.offscreen.as_ref(),
                    &mut self.times,
                    &mut self.release,
                )?;
                match self.offscreen.as_ref().map(Offscreen::result) {
                    Some(Some(Ok(p))) => format!("ok shot {}", p.display()),
                    Some(Some(Err(e))) => format!("err shot {path}: {e}"),
                    Some(None) => format!(
                        "err shot {path}: nothing was drawn (no offscreen surface, or the game skipped the frame)"
                    ),
                    None => format!("err shot {path}: this run draws no pictures"),
                }
            }
            ["status"] => format!("ok status {}", h.game().status())
                .trim_end()
                .to_owned(),
            _ => format!("err unknown command: {line}"),
        }))
    }

    /// `wait TEXT [N]`: frames until the game's status line holds `text`,
    /// at most `most` of them.
    fn wait(&mut self, text: &str, most: u32, stop: &dyn Fn() -> bool) -> Result<String, String> {
        self.times = Times::default();
        for n in 0..=most {
            if self.h.game().status().contains(text) {
                return Ok(format!("ok wait {n}"));
            }
            if n == most {
                break;
            }
            // Asked to stop (a quit signal) or the game ended: not a wait
            // that failed, as `frames N` stopped is not.
            if self.h.exited() || stop() {
                return Ok(format!("ok wait stopped after {n} frames"));
            }
            frame(
                &mut self.h,
                self.offscreen.as_ref(),
                &mut self.times,
                &mut self.release,
            )?;
        }
        Ok(format!(
            "err wait {text}: not in the status after {most} frames: {}",
            self.h.game().status()
        )
        .trim_end()
        .to_owned())
    }
}

/// How many frames `wait TEXT` runs at most when it does not say: ten
/// seconds of the run's time.
const WAIT: u32 = 600;

/// Runs the game `make` makes at `size` pixels from the `commands` script,
/// answering on `answers`, until `quit`, the end of the script, or the
/// game's exit.
pub fn script<G: Game>(
    config: &Config,
    make: impl FnOnce() -> Result<G, String>,
    size: [u32; 2],
    commands: impl BufRead + Send + 'static,
    mut answers: impl Write,
) -> Result<(), String> {
    let quit = QuitSignals::watch()?;
    let mut s = Script::new(config, make, size, true)?;
    // Commands arrive on their own thread, so a quit signal is noticed while
    // the run waits for the next one (a blocked read would never return).
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("script commands".into())
        .spawn(move || {
            for line in commands.lines() {
                if tx.send(line).is_err() {
                    return;
                }
            }
        })
        .map_err(|e| format!("script: {e}"))?;
    let mut errs = Errs::default();
    loop {
        if quit.requested() {
            s.quit();
            writeln!(answers, "exit").map_err(|e| e.to_string())?;
            return errs.end();
        }
        let line = match rx.recv_timeout(QUIT_CHECK) {
            Ok(line) => line.map_err(|e| format!("script: {e}"))?,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if line.split_whitespace().collect::<Vec<_>>() == ["quit"] {
            writeln!(answers, "ok quit").map_err(|e| e.to_string())?;
            return errs.end();
        }
        let answer = match s.command(&line, &|| quit.requested()) {
            Ok(Some(a)) => a,
            Ok(None) => continue,
            Err(e) => return failed(&mut answers, e),
        };
        if s.exited() {
            writeln!(answers, "exit").map_err(|e| e.to_string())?;
            return errs.end();
        }
        errs.count(&answer);
        writeln!(answers, "{answer}").map_err(|e| e.to_string())?;
        answers.flush().map_err(|e| e.to_string())?;
    }
    errs.end()
}

/// The commands of a run answered `err`: how many, and the first answer.
#[derive(Default)]
struct Errs {
    n: usize,
    first: Option<String>,
}

impl Errs {
    fn count(&mut self, answer: &str) {
        if answer.starts_with("err") {
            self.n += 1;
            self.first.get_or_insert_with(|| answer.to_owned());
        }
    }

    /// How the run ends: well only when no command was answered `err`.
    fn end(self) -> Result<(), String> {
        match (self.n, self.first) {
            (0, _) | (_, None) => Ok(()),
            (1, Some(first)) => Err(format!("1 command was answered err, the first: {first}")),
            (n, Some(first)) => Err(format!(
                "{n} commands were answered err, the first: {first}"
            )),
        }
    }
}

/// How often a run waiting for its next command checks for a quit signal.
const QUIT_CHECK: std::time::Duration = std::time::Duration::from_millis(50);

/// The largest position or motion a script may give, in pixels. Bounding
/// every number where it is read means no sum or difference the game makes
/// of them can overflow (and a screen is never this big).
const LIMIT: f32 = 1e6;

/// A number the game can take: NaN, infinities and anything beyond [`LIMIT`] are refused.
fn number(s: &str) -> Option<f32> {
    s.parse::<f32>().ok().filter(|v| v.abs() <= LIMIT)
}

/// The game failed to draw: say so on the protocol, then end the run with the error.
fn failed(answers: &mut impl Write, e: String) -> Result<(), String> {
    let _ = writeln!(answers, "err frame: {e}");
    let _ = answers.flush();
    Err(e)
}

/// The frames of one `frames N`, in milliseconds.
#[derive(Default)]
struct Times {
    /// Each frame, whole.
    frames: Vec<f64>,
    /// Each frame's wait for the GPU, for the frames whose surface said.
    gpu: Vec<f64>,
}

impl Times {
    /// `ok frames N ms p50 A p95 B max C`, then the same frames split into
    /// `cpu` and `gpu` when every one of them was presented offscreen.
    fn answer(&mut self) -> String {
        let mut cpu: Vec<f64> = if self.gpu.len() == self.frames.len() {
            let parts = self.frames.iter().zip(&self.gpu);
            parts.map(|(frame, gpu)| (frame - gpu).max(0.0)).collect()
        } else {
            Vec::new()
        };
        let mut answer = format!(
            "ok frames {} ms {}",
            self.frames.len(),
            summary(&mut self.frames)
        );
        if !cpu.is_empty() {
            answer += &format!(" cpu {} gpu {}", summary(&mut cpu), summary(&mut self.gpu));
        }
        answer
    }
}

/// One frame, timed; taps from before it come up after it.
fn frame<G: Game>(
    h: &mut Headless<G>,
    offscreen: Option<&Offscreen>,
    times: &mut Times,
    release: &mut Vec<Button>,
) -> Result<(), String> {
    let t0 = Instant::now();
    let r = h.frame(SIXTY_HZ);
    times.frames.push(t0.elapsed().as_secs_f64() * 1000.0);
    times.gpu.extend(offscreen.and_then(Offscreen::take_waited));
    for b in release.drain(..) {
        h.input(|i| {
            i.release(b);
            i.mods = held_mods(i);
        });
    }
    r
}

fn press<G: Game>(h: &mut Headless<G>, release: &mut Vec<Button>, how: &str, b: Button) -> String {
    match how {
        "down" => h.input(|i| i.press(b)),
        "up" => h.input(|i| i.release(b)),
        "tap" => {
            h.input(|i| i.press(b));
            release.push(b);
        }
        _ => return format!("err {how}: down, up or tap"),
    }
    h.input(|i| i.mods = held_mods(i));
    format!("ok {how}")
}

/// The modifiers the held keys make (a window hears them from the system;
/// a script holds the keys).
fn held_mods(i: &Input) -> Mods {
    let either = |a, b| i.key(a) || i.key(b);
    Mods {
        shift: either(KeyCode::ShiftLeft, KeyCode::ShiftRight),
        ctrl: either(KeyCode::ControlLeft, KeyCode::ControlRight),
        alt: either(KeyCode::AltLeft, KeyCode::AltRight),
        logo: either(KeyCode::SuperLeft, KeyCode::SuperRight),
    }
}

/// `p50 A p95 B max C` of the frame times (milliseconds), sorted in place.
fn summary(times: &mut [f64]) -> String {
    times.sort_by(f64::total_cmp);
    let at = |p: f64| {
        times
            .get(((times.len().saturating_sub(1)) as f64 * p).round() as usize)
            .copied()
            .unwrap_or(f64::NAN)
    };
    format!("p50 {:.2} p95 {:.2} max {:.2}", at(0.5), at(0.95), at(1.0))
}

fn mouse(name: &str) -> Option<MouseButton> {
    Some(match name {
        "left" => MouseButton::Left,
        "right" => MouseButton::Right,
        "middle" => MouseButton::Middle,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::Times;

    /// The split is each frame less its own wait for the GPU, summed up as
    /// the frames are: frames of 3, 5, 2, 10 and 12 ms that waited 2, 4, 1,
    /// 2 and 4 ms leave 1, 1, 1, 8 and 8 ms of `cpu`. Of five sorted
    /// numbers p50 is the third and p95 and max the last.
    #[test]
    fn the_cpu_part_is_each_frame_less_its_gpu_wait() {
        let mut times = Times {
            frames: vec![3.0, 5.0, 2.0, 10.0, 12.0],
            gpu: vec![2.0, 4.0, 1.0, 2.0, 4.0],
        };
        assert_eq!(
            times.answer(),
            "ok frames 5 ms p50 5.00 p95 12.00 max 12.00 \
             cpu p50 1.00 p95 8.00 max 8.00 gpu p50 2.00 p95 4.00 max 4.00"
        );
    }

    /// A wait longer than its frame (clocks read apart) leaves no `cpu`
    /// time, never less than none.
    #[test]
    fn a_wait_longer_than_its_frame_leaves_no_cpu_time() {
        let mut times = Times {
            frames: vec![1.0, 4.0, 6.0],
            gpu: vec![3.0, 1.0, 2.0],
        };
        assert_eq!(
            times.answer(),
            "ok frames 3 ms p50 4.00 p95 6.00 max 6.00 \
             cpu p50 3.00 p95 4.00 max 4.00 gpu p50 2.00 p95 3.00 max 3.00"
        );
    }

    /// Frames of which only some were presented are not split: a wait
    /// could not be told from the frame it belongs to.
    #[test]
    fn frames_only_partly_presented_are_not_split() {
        let mut times = Times {
            frames: vec![3.0, 5.0, 2.0],
            gpu: vec![2.0, 4.0],
        };
        assert_eq!(times.answer(), "ok frames 3 ms p50 3.00 p95 5.00 max 5.00");
        let mut none = Times {
            frames: vec![7.0],
            gpu: Vec::new(),
        };
        assert_eq!(none.answer(), "ok frames 1 ms p50 7.00 p95 7.00 max 7.00");
    }
}
