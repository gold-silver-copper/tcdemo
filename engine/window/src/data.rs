//! Where a game keeps what it remembers between runs, and how: the data
//! folder ([`data_dir`]) and the cache ([`cache_dir`]); kept files as
//! `name value` lines ([`pairs`], [`number`]) written whole or not at all
//! ([`write_whole`]); and save slots, every file of a kind in one folder
//! ([`Slots`]).

use std::ffi::OsString;
use std::io::Write as _;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many [`crate::script`]ed runs are going on in this process.
static SCRIPTED: AtomicUsize = AtomicUsize::new(0);

/// While alive, the process is in a scripted run: [`data_dir`] has nothing
/// on every thread, the game's workers' included.
pub(crate) struct Scripted(());

impl Scripted {
    pub fn begin() -> Scripted {
        SCRIPTED.fetch_add(1, Ordering::SeqCst);
        Scripted(())
    }
}

impl Drop for Scripted {
    fn drop(&mut self) {
        SCRIPTED.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A [`crate::script`]ed run (or [`crate::launch`] with `--script`) is going
/// on in this process: no person is playing, time is the frames' own, and
/// what a game measures on the wall or the GPU's clock should not change
/// what it does (so two runs of one script are the same run).
pub fn scripted() -> bool {
    SCRIPTED.load(Ordering::SeqCst) > 0
}

/// `$XDG_DATA_HOME/<name>`, else `~/.local/share/<name>`, created. A relative
/// `XDG_DATA_HOME` is ignored, as the spec says. `None` with neither set.
///
/// During a [`crate::script`]ed run, on any thread, a script never reads or writes the
/// player's settings, saves or records (it writes only the files it names):
/// `None`, unless `SCRIPT_DATA_HOME` names an absolute folder of the
/// script's own, which then stands in for the player's, so that what a game
/// keeps between runs can be tested by running a script twice.
pub fn data_dir(name: &str) -> Option<PathBuf> {
    let base = base(
        scripted(),
        std::env::var_os("SCRIPT_DATA_HOME"),
        std::env::var_os("XDG_DATA_HOME"),
        std::env::var_os("HOME"),
    )?;
    let dir = base.join(name);
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// `$XDG_CACHE_HOME/<name>`, else `~/.cache/<name>`, created: where a game
/// keeps what it can make again (a baked world, fetched tiles). A relative
/// `XDG_CACHE_HOME` is ignored. A cache holds nothing of the player's, so
/// a scripted run has one too. `None` with neither set.
pub fn cache_dir(name: &str) -> Option<PathBuf> {
    let dir = cache_base(std::env::var_os("XDG_CACHE_HOME"), std::env::var_os("HOME"))?.join(name);
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// The folder games keep their caches under.
fn cache_base(xdg: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    xdg.map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| home.map(|h| PathBuf::from(h).join(".cache")))
}

/// The folder games keep their data under.
fn base(
    scripted: bool,
    script: Option<OsString>,
    xdg: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    if scripted {
        return script.map(PathBuf::from).filter(|p| p.is_absolute());
    }
    xdg.map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| home.map(|h| PathBuf::from(h).join(".local/share")))
}

/// A kept file's `name value` lines, in order: the name is a line's first
/// word, the value the rest of the line, trimmed (empty when there is
/// none). Blank lines and lines beginning with `#` are skipped.
pub fn pairs(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| match l.split_once(char::is_whitespace) {
            Some((name, value)) => (name, value.trim()),
            None => (l, ""),
        })
}

/// The number `text` says, if it is one within `range`: NaN, the
/// infinities and anything outside are refused (a kept setting that is not
/// a number never reaches the game).
pub fn number(text: &str, range: RangeInclusive<f32>) -> Option<f32> {
    text.trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && range.contains(v))
}

/// The text of the file at `path`; `None` when there is none. Any other
/// failure to read it is said on stderr (and is `None` too).
pub fn read(path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            eprintln!("cannot read {}: {e}", path.display());
            None
        }
    }
}

/// Writes `bytes` to `path` whole or not at all: to a part file beside it
/// (its folder made first), synced, then renamed over it. A write cut short
/// (a crash, a full disk, the process killed) leaves the file as it was.
/// Each write has a part file of its own (`<path>.<pid>-<n>.part`), so two
/// writers of one file, threads or programs, never write into each
/// other's: the last rename wins, whole.
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let n = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut part = path.as_os_str().to_owned();
    part.push(format!(".{}-{n}.part", std::process::id()));
    let part = PathBuf::from(part);
    let written = std::fs::File::create(&part).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    match written.and_then(|()| std::fs::rename(&part, path)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

/// A saved file: the name to show and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub name: String,
    pub path: PathBuf,
}

impl Slot {
    pub fn read(&self) -> Result<String, String> {
        std::fs::read_to_string(&self.path).map_err(|e| format!("{}: {e}", self.path.display()))
    }
}

/// How many names a save tries before giving up.
pub const TRIES: u32 = 1000;

/// Saves of one kind: every `*.<ext>` file in one folder, whatever its
/// name, so what an app saved before is listed with what it saves now.
#[derive(Clone, Debug)]
pub struct Slots {
    dir: Option<PathBuf>,
    ext: &'static str,
}

impl Slots {
    /// Saves in `dir` (none: nowhere to save, nothing to list).
    pub fn at(dir: Option<PathBuf>, ext: &'static str) -> Slots {
        Slots { dir, ext }
    }

    /// Writes `bytes` in a new file under the first free name of `name(1)`,
    /// `name(2)`, ... (up to [`TRIES`]), made safe for a file: lower case,
    /// words joined by `-` ("Fog Keep 4182 2" is `fog-keep-4182-2.<ext>`).
    /// A file already there is never opened, and a file that could not
    /// be written whole is taken away again.
    pub fn save(&self, name: impl Fn(u32) -> String, bytes: &[u8]) -> Result<Slot, String> {
        let dir = self
            .dir
            .as_ref()
            .ok_or("no data folder to save in (neither XDG_DATA_HOME nor HOME is set)")?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for n in 1..=TRIES {
            let path = dir.join(format!("{}.{}", slug(&name(n)), self.ext));
            // Made new or not at all: a file already there, even one that
            // came between a look and the write, is never written over.
            let made = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path);
            let mut file = match made {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("{}: {e}", path.display())),
            };
            let written = file.write_all(bytes).and_then(|()| file.sync_all());
            if let Err(e) = written {
                drop(file);
                let _ = std::fs::remove_file(&path);
                return Err(format!("{}: {e}", path.display()));
            }
            return Ok(slot(path));
        }
        Err(format!(
            "{}: {TRIES} saves named {:?} already",
            dir.display(),
            name(1)
        ))
    }

    /// Every save, newest first.
    pub fn list(&self) -> Vec<Slot> {
        let Some(read) = self.dir.as_ref().and_then(|d| std::fs::read_dir(d).ok()) else {
            return Vec::new();
        };
        let mut all: Vec<(std::time::SystemTime, Slot)> = read
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == self.ext))
            .map(|p| {
                let when = std::fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                (when, slot(p))
            })
            .collect();
        all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.path.cmp(&a.1.path)));
        all.into_iter().map(|(_, s)| s).collect()
    }
}

/// Lower case, the words joined by `-`.
fn slug(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// The save at `path`, named by its file name's words.
fn slot(path: PathBuf) -> Slot {
    let name = path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().replace('-', " "));
    Slot { name, path }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(text: &str) -> Option<OsString> {
        Some(text.into())
    }

    /// The player's folder: an absolute `XDG_DATA_HOME`, else
    /// `~/.local/share`, else none. A script's folder plays no part.
    #[test]
    fn the_players_folder_is_xdg_then_home() {
        let home = Some(PathBuf::from("/home/p/.local/share"));
        assert_eq!(
            base(false, None, s("/data"), s("/home/p")),
            Some("/data".into())
        );
        assert_eq!(base(false, None, s("data"), s("/home/p")), home);
        assert_eq!(base(false, None, s(""), s("/home/p")), home);
        assert_eq!(base(false, None, None, s("/home/p")), home);
        assert_eq!(base(false, None, None, None), None);
        assert_eq!(base(false, None, s("data"), None), None);
        assert_eq!(
            base(false, s("/script"), s("/data"), None),
            Some("/data".into())
        );
        assert_eq!(base(false, s("/script"), None, None), None);
    }

    /// The cache folder: an absolute `XDG_CACHE_HOME`, else `~/.cache`, else
    /// none, in a scripted run or not.
    #[test]
    fn the_cache_folder_is_xdg_then_home() {
        assert_eq!(cache_base(s("/c"), s("/home/p")), Some("/c".into()));
        let home = Some(PathBuf::from("/home/p/.cache"));
        assert_eq!(cache_base(s("c"), s("/home/p")), home);
        assert_eq!(cache_base(None, s("/home/p")), home);
        assert_eq!(cache_base(s(""), None), None);
        assert_eq!(cache_base(None, None), None);
    }

    /// In a scripted run only the script's own absolute folder counts:
    /// never the player's, whatever is set.
    #[test]
    fn a_scripted_run_gets_only_the_scripts_own_absolute_folder() {
        assert_eq!(base(true, None, s("/data"), s("/home/p")), None);
        assert_eq!(base(true, s("own"), s("/data"), s("/home/p")), None);
        assert_eq!(base(true, s(""), s("/data"), s("/home/p")), None);
        assert_eq!(
            base(true, s("/own"), s("/data"), s("/home/p")),
            Some("/own".into())
        );
        assert_eq!(base(true, s("/own"), None, None), Some("/own".into()));
    }

    /// A run inside a run (a game that scripts another): the outer run is
    /// still scripted when the inner one ends, and the process is free
    /// again when both have. The whole process is in the run, every thread.
    #[test]
    fn a_run_inside_a_run_does_not_end_the_outer_runs_guard() {
        assert!(!scripted());
        let outer = Scripted::begin();
        let inner = Scripted::begin();
        assert!(scripted());
        drop(inner);
        assert!(scripted(), "the outer run goes on");
        let elsewhere = std::thread::spawn(scripted).join();
        assert!(
            matches!(elsewhere, Ok(true)),
            "another thread is in the run"
        );
        drop(outer);
        assert!(!scripted());
    }
}
