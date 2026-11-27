//! How a game starts: the engine's own flags off the command line, and the
//! game made in the mode they ask for.
//!
//! ```no_run
//! # struct Dot;
//! # impl window::Game for Dot {
//! #     fn render(&mut self, _: &mut window::Ctx, _: f32) -> Result<(), String> { Ok(()) }
//! # }
//! fn main() -> Result<(), String> {
//!     let launch = window::Launch::from_env(window::Seeded::Yes)?;
//!     if let Some(arg) = launch.args.first() {
//!         return Err(format!("unknown argument {arg:?}"));
//!     }
//!     let _seed: u32 = launch.seed()?.unwrap_or(1);
//!     window::launch(window::Config::new("dot"), &launch, || Ok(Dot))
//! }
//! ```

use crate::game::{Config, Game};

/// Whether a game makes its world from a seed. One that does not refuses
/// `--seed`: a seed given is never taken and then ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seeded {
    /// The game reads `--seed N` ([`Launch::seed`]).
    Yes,
    /// The game has no seed: `--seed` is an error.
    No,
}

/// What a game was started with: `--seed N` and `--script WxH` taken out
/// (the engine's), everything else left for the game, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    seed: Option<u64>,
    /// `--script WxH`: no window and no sound; commands on stdin, answers on
    /// stdout, frames drawn offscreen ([`crate::script`]).
    pub script: Option<[u32; 2]>,
    /// The game's own arguments.
    pub args: Vec<String>,
}

impl Launch {
    /// This process's arguments (after the program's name). One that is not
    /// UTF-8 is an error naming it.
    pub fn from_env(seeded: Seeded) -> Result<Launch, String> {
        let args = std::env::args_os().skip(1).map(|a| {
            a.into_string()
                .map_err(|a| format!("argument {:?} is not UTF-8", a.to_string_lossy()))
        });
        Launch::parse(args.collect::<Result<Vec<_>, _>>()?, seeded)
    }

    /// `args` with the engine's flags taken out. A flag with no value, or a
    /// value that is not one (`--script 1280`, `--seed -3`), is an error
    /// naming it; so is `--seed` for a game with no seed.
    pub fn parse(args: impl IntoIterator<Item = String>, seeded: Seeded) -> Result<Launch, String> {
        let mut launch = Launch::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--seed" if seeded == Seeded::No => {
                    return Err("--seed: this game makes nothing from a seed".into());
                }
                "--seed" => {
                    let n = args.next().ok_or("--seed needs a number")?;
                    let seed = n
                        .parse()
                        .map_err(|_| format!("--seed N (0 or more), not {n:?}"))?;
                    launch.seed = Some(seed);
                }
                "--script" => {
                    let size = args.next().ok_or("--script needs a size, like 1280x720")?;
                    let parsed = size
                        .split_once('x')
                        .and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))
                        .filter(|[w, h]: &[u32; 2]| *w > 0 && *h > 0);
                    launch.script =
                        Some(parsed.ok_or_else(|| format!("--script WxH, not {size:?}"))?);
                }
                _ => launch.args.push(arg),
            }
        }
        Ok(launch)
    }

    /// `--seed N` as the game's own seed type: an error naming the seed when
    /// it does not fit (`--seed 5000000000` for a `u32` seed).
    pub fn seed<T: TryFrom<u64>>(&self) -> Result<Option<T>, String> {
        self.seed
            .map(|n| T::try_from(n).map_err(|_| format!("--seed {n} is too big for this game")))
            .transpose()
    }
}

/// Makes the game with `make` and runs it: in a window, or, with
/// `--script WxH`, from commands on stdin with its frames drawn offscreen.
/// A scripted run is begun before `make` is called, for the whole process:
/// the game and every thread it starts get no data folder
/// ([`crate::data_dir`]) and see [`crate::scripted`]. A scripted run in which
/// a command was answered `err` ends in an error (a non-zero exit from
/// `main`).
pub fn launch<G: Game>(
    config: Config,
    launch: &Launch,
    make: impl FnOnce() -> Result<G, String>,
) -> Result<(), String> {
    match launch.script {
        Some(size) => crate::script(
            &config,
            make,
            size,
            std::io::BufReader::new(std::io::stdin()),
            std::io::stdout().lock(),
        ),
        None => crate::run(config, make()?).map(drop),
    }
}
