//! Promises about the whole process: where a game's data folder is (it is
//! read from the environment), and what a quit signal does to a scripted
//! run. Each test starts this test program again as a child with its own
//! environment and folders, talks to it over pipes and waits for what it
//! says: nothing here reads the real data folder or waits on a clock.
#![cfg(unix)]
// Tests may panic: that is how they fail.
#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use window::{Config, Ctx, Game, Input, Launch, Script, Seeded, data_dir, launch, script};

/// Set in a child to what it should do.
const ROLE: &str = "WINDOW_TEST_CHILD";

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").unwrap();
    out.flush().unwrap();
}

fn folder(name: &str, dir: Option<PathBuf>) {
    let dir = dir.map_or("none".into(), |d| d.display().to_string());
    say(&format!("{name}={dir}"));
}

/// The data folder as a thread the game starts sees it (a game's worker
/// loading a save or a cache).
fn folder_on_a_thread(name: &str) {
    let dir = std::thread::spawn(|| data_dir("game")).join().unwrap();
    folder(name, dir);
}

/// The child's game: says where its data folder is whenever it is asked
/// something, and what happens to it when the run is told to quit.
struct Teller {
    role: String,
    frames: u32,
}

impl Game for Teller {
    fn open(&mut self, _ctx: &mut Ctx) -> Result<(), String> {
        folder("open", data_dir("game"));
        Ok(())
    }

    fn frame(&mut self, _ctx: &mut Ctx, _input: &mut Input, _dt: f32) {
        self.frames += 1;
        folder("frame", data_dir("game"));
        if (self.role == "folders" || self.role == "launch") && self.frames == 1 {
            folder_on_a_thread("frame-thread");
        }
        if self.role == "another-run" && self.frames == 1 {
            // A second scripted run starts and ends while this one goes on.
            let inner = std::thread::spawn(|| {
                let quiet = Teller {
                    role: "inner".into(),
                    frames: 0,
                };
                script(
                    &Config::new("inner"),
                    || Ok(quiet),
                    [8, 8],
                    std::io::empty(),
                    std::io::sink(),
                )
            });
            say(&format!("inner={:?}", inner.join().unwrap()));
        }
    }

    fn render(&mut self, _ctx: &mut Ctx, _blend: f32) -> Result<(), String> {
        Ok(())
    }

    fn close(&mut self, ctx: &mut Ctx) {
        say("closing");
        if self.role == "stubborn" {
            // Never done closing: only a second signal ends this.
            loop {
                std::thread::park();
            }
        }
        ctx.exit();
    }
}

/// Not a test of its own: what a child started by the tests below does.
#[test]
fn child() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    let teller = |role: &str| Teller {
        role: role.into(),
        frames: 0,
    };
    if role == "folders" {
        folder("before", data_dir("game"));
        let made = || {
            folder("make", data_dir("game"));
            folder_on_a_thread("make-thread");
            Ok(teller(&role))
        };
        let mut s = Script::new(&Config::new("teller"), made, [8, 8], false).unwrap();
        s.command("frames 1", &|| false).unwrap();
        drop(s);
        folder("after", data_dir("game"));
        return;
    }
    if role == "half-write" {
        // A megabyte to a kept file, written whole; the test runs this
        // child with a file size limit far under it, so the system kills
        // it part of the way through.
        let path = PathBuf::from(std::env::var_os("KEPT").unwrap());
        let ended = window::data::write_whole(&path, &vec![b'x'; 1 << 20]);
        say(&format!("ended={ended:?}"));
        return;
    }
    if role == "launch" {
        // As a game's main starts it: `--script WxH` on the command line,
        // commands on stdin, answers on stdout.
        folder("before", data_dir("game"));
        let args = Launch::parse(["--script".to_owned(), "8x8".to_owned()], Seeded::Yes).unwrap();
        let ended = launch(Config::new("teller"), &args, || {
            folder("make", data_dir("game"));
            folder_on_a_thread("make-thread");
            Ok(teller(&role))
        });
        folder("after", data_dir("game"));
        say(&format!("ended={ended:?}"));
        return;
    }
    let commands = BufReader::new(std::io::stdin());
    let made = || Ok(teller(&role));
    let ended = script(
        &Config::new("teller"),
        made,
        [8, 8],
        commands,
        std::io::stdout(),
    );
    say(&format!("ended={ended:?}"));
    if role == "afterwards" {
        say("idle");
        loop {
            std::thread::park();
        }
    }
}

/// A folder of this test's own, empty, beside the test's other build output.
fn scratch(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("window-process-{test}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// This program again, as `role`, working in `dir`, with none of the
/// variables a data folder is found by.
fn child_as(role: &str, dir: &Path) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "child", "--nocapture", "--test-threads", "1"])
        .env(ROLE, role)
        .env_remove("HOME")
        .env_remove("XDG_DATA_HOME")
        .env_remove("SCRIPT_DATA_HOME")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    c
}

/// Runs a `folders` child to its end: the folder it was given at each
/// moment, by name (`before` a scripted run, when the run `make`s the game,
/// when the game `open`s, in a `frame`, and `after` the run).
fn folders(c: &mut Command) -> impl Fn(&str) -> String + use<> {
    let out = c.output().unwrap();
    assert!(out.status.success(), "the child failed: {out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    move |name| {
        // The test harness's own "test child ... " comes before the first of them.
        let said = |l: &str| {
            l.split_once(&format!("{name}="))
                .map(|(_, dir)| dir.to_owned())
        };
        let line = text.lines().find_map(said);
        line.unwrap_or_else(|| panic!("no {name} in {text}"))
    }
}

/// Everything under `dir`, as paths from it, sorted.
fn tree(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for entry in std::fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            found.push(path.strip_prefix(dir).unwrap().display().to_string());
            if path.is_dir() {
                todo.push(path);
            }
        }
    }
    found.sort();
    found
}

/// A kept file whose writer is killed part of the way through (here by
/// the system, at a file size limit far under what it writes) is the file
/// it was before: never half of the new one.
#[test]
fn a_write_killed_half_way_leaves_the_old_file() {
    use std::os::unix::process::ExitStatusExt;
    let dir = scratch("half-write");
    let kept = dir.join("settings.txt");
    std::fs::write(&kept, "music 0.6\n").unwrap();
    // Sixteen blocks of 512 bytes at most, then SIGXFSZ.
    let out = Command::new("sh")
        .arg("-c")
        .arg("ulimit -f 16 && exec \"$0\" \"$@\"")
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture", "--test-threads", "1"])
        .env(ROLE, "half-write")
        .env("KEPT", &kept)
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(
        out.status.signal(),
        Some(25),
        "not killed by the file size limit: {out:?}"
    );
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), "music 0.6\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A game's data folder is `$XDG_DATA_HOME/<name>`, made when asked for.
#[test]
fn the_data_folder_is_under_xdg_data_home_and_is_created() {
    let dir = scratch("xdg");
    let said = folders(
        child_as("folders", &dir)
            .env("XDG_DATA_HOME", dir.join("xdg"))
            .env("HOME", dir.join("home")),
    );
    let want = dir.join("xdg/game").display().to_string();
    assert_eq!(said("before"), want);
    assert_eq!(said("after"), want);
    assert_eq!(tree(&dir), ["xdg", "xdg/game"], "and nothing under HOME");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Without `XDG_DATA_HOME`, or with a relative one (which the spec says to
/// ignore), the folder is `~/.local/share/<name>`.
#[test]
fn the_data_folder_falls_back_to_the_home_folder() {
    for (n, xdg) in [None, Some("relative/data"), Some("")]
        .into_iter()
        .enumerate()
    {
        let dir = scratch(&format!("home{n}"));
        let mut c = child_as("folders", &dir);
        c.env("HOME", dir.join("home"));
        if let Some(xdg) = xdg {
            c.env("XDG_DATA_HOME", xdg);
        }
        let said = folders(&mut c);
        let want = dir.join("home/.local/share/game");
        assert_eq!(
            said("before"),
            want.display().to_string(),
            "XDG_DATA_HOME={xdg:?}"
        );
        assert!(want.is_dir());
        assert!(
            !dir.join("relative").exists(),
            "nothing is made at a relative path"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// With neither variable there is no data folder, and none is made.
#[test]
fn there_is_no_data_folder_without_a_home() {
    let dir = scratch("nowhere");
    let said = folders(&mut child_as("folders", &dir));
    assert_eq!(said("before"), "none");
    assert_eq!(tree(&dir), [""; 0]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A scripted run never reads or writes the player's data: the game is made
/// and run with no data folder, on its own thread and on any thread it
/// starts, nothing is created, and the folder is back when the run is over.
#[test]
fn a_scripted_run_has_no_data_folder() {
    let dir = scratch("scripted");
    let mut c = child_as("folders", &dir);
    c.env("XDG_DATA_HOME", dir.join("xdg"))
        .env("HOME", dir.join("home"));
    // The player's folder exists already, with a save in it.
    std::fs::create_dir_all(dir.join("xdg/game")).unwrap();
    std::fs::write(dir.join("xdg/game/save"), "the player's").unwrap();
    let said = folders(&mut c);
    for moment in ["make", "make-thread", "open", "frame", "frame-thread"] {
        assert_eq!(said(moment), "none", "at {moment}");
    }
    assert_eq!(said("after"), dir.join("xdg/game").display().to_string());
    assert_eq!(tree(&dir), ["xdg", "xdg/game", "xdg/game/save"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Runs a `launch` child with `commands` on its stdin, to its end: what it
/// said, by name, as [`folders`] gives it.
fn launched(c: &mut Command, commands: &str) -> impl Fn(&str) -> String + use<> {
    let mut child = c.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(commands.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "the child failed: {out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    move |name| {
        let said = |l: &str| {
            l.split_once(&format!("{name}="))
                .map(|(_, dir)| dir.to_owned())
        };
        let line = text.lines().find_map(said);
        line.unwrap_or_else(|| panic!("no {name} in {text}"))
    }
}

/// A game started with `launch --script WxH` is made inside the run: it,
/// and every thread it starts, has no data folder from the moment it is
/// made, and the player's is back after the run. A run with every command
/// answered well ends well; one with a typo ends in an error (the game's
/// `main` then exits with a failure).
#[test]
fn a_launched_script_hides_the_data_folder_from_the_making_on() {
    let dir = scratch("launched");
    let mut c = child_as("launch", &dir);
    c.env("XDG_DATA_HOME", dir.join("xdg"));
    let player = dir.join("xdg/game").display().to_string();
    let said = launched(&mut c, "frames 1\nquit\n");
    for moment in ["make", "make-thread", "open", "frame", "frame-thread"] {
        assert_eq!(said(moment), "none", "at {moment}");
    }
    assert_eq!(said("before"), player);
    assert_eq!(said("after"), player);
    assert_eq!(said("ended"), "Ok(())");

    let said = launched(&mut c, "frames 1\nfram 1\nquit\n");
    assert_eq!(
        said("ended"),
        "Err(\"1 command was answered err, the first: err unknown command: fram 1\")"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `SCRIPT_DATA_HOME`, an absolute folder of the script's own, stands in
/// for the player's during a scripted run and only then; a relative one is
/// ignored.
#[test]
fn a_scripts_own_data_folder_stands_in_during_the_run_only() {
    let dir = scratch("own");
    let mut c = child_as("folders", &dir);
    c.env("XDG_DATA_HOME", dir.join("xdg"))
        .env("SCRIPT_DATA_HOME", dir.join("own"));
    let said = folders(&mut c);
    let (player, own) = (dir.join("xdg/game"), dir.join("own/game"));
    for moment in ["make", "make-thread", "open", "frame", "frame-thread"] {
        assert_eq!(said(moment), own.display().to_string(), "at {moment}");
    }
    assert_eq!(said("before"), player.display().to_string());
    assert_eq!(said("after"), player.display().to_string());
    assert!(own.is_dir(), "the script's folder is created");
    std::fs::remove_dir_all(&dir).unwrap();

    let dir = scratch("own-relative");
    let mut c = child_as("folders", &dir);
    c.env("XDG_DATA_HOME", dir.join("xdg"))
        .env("SCRIPT_DATA_HOME", "own");
    let said = folders(&mut c);
    for moment in ["make", "open", "frame"] {
        assert_eq!(said(moment), "none", "at {moment}");
    }
    assert_eq!(tree(&dir), ["xdg", "xdg/game"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

// Quit signals.

/// A scripted run in a child, its commands and answers on pipes.
struct Run {
    child: Child,
    answers: BufReader<ChildStdout>,
    dir: PathBuf,
}

impl Run {
    fn start(test: &str, role: &str) -> Run {
        let dir = scratch(test);
        let mut child = child_as(role, &dir).spawn().unwrap();
        let answers = BufReader::new(child.stdout.take().unwrap());
        Run {
            child,
            answers,
            dir,
        }
    }

    fn send(&mut self, command: &str) {
        let pipe = self.child.stdin.as_mut().unwrap();
        writeln!(pipe, "{command}").unwrap();
        pipe.flush().unwrap();
    }

    /// Reads on until a line starting with `start`: the lines before it, then it.
    fn until(&mut self, start: &str) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            let n = self.answers.read_line(&mut line).unwrap();
            assert!(
                n > 0,
                "the child ended before saying {start:?}; it said {lines:?}"
            );
            lines.push(line.trim_end().to_owned());
            if line.starts_with(start) {
                return lines;
            }
        }
    }

    fn signal(&self, name: &str) {
        let pid = self.child.id().to_string();
        let sent = Command::new("kill")
            .args(["-s", name, &pid])
            .status()
            .unwrap();
        assert!(sent.success(), "kill -s {name} {pid}");
    }

    /// Waits for the child to end: how it ended and what else it said.
    fn end(mut self) -> (ExitStatus, Vec<String>) {
        let mut rest = String::new();
        std::io::Read::read_to_string(&mut self.answers, &mut rest).unwrap();
        let status = self.child.wait().unwrap();
        (status, rest.lines().map(String::from).collect())
    }
}

/// However a test ends, its child and its folder do not outlive it.
impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A quit signal asks the game to close and ends the run cleanly: answer
/// `exit`, the run returns without an error, the process ends with status 0.
#[test]
fn a_quit_signal_closes_the_game_and_ends_the_run_cleanly() {
    for name in ["TERM", "INT", "HUP"] {
        let mut run = Run::start(&format!("quit-{name}"), "plain");
        run.send("frames 2");
        run.until("ok frames 2 ");
        run.signal(name);
        let lines = run.until("ended=");
        let said: Vec<&str> = lines.iter().map(String::as_str).collect();
        assert_eq!(said, ["closing", "exit", "ended=Ok(())"], "SIG{name}");
        let (status, _) = run.end();
        assert_eq!(status.code(), Some(0), "SIG{name}: {status:?}");
    }
}

/// A quit signal while the run waits for the game's status stops the wait
/// and ends the run cleanly, as it does `frames N`: no command was
/// answered `err`, the process ends with status 0.
#[test]
fn a_quit_signal_during_a_wait_ends_the_run_cleanly() {
    let mut run = Run::start("quit-wait", "plain");
    run.send("frames 1");
    run.until("ok frames 1 ");
    // The game's status is never `ready`: the wait runs until stopped.
    run.send("wait ready 4000000000");
    // A frame of the wait has run: the wait is going on.
    run.until("frame=");
    run.signal("TERM");
    let lines = run.until("ended=");
    let said: Vec<&str> = lines
        .iter()
        .map(String::as_str)
        .filter(|l| !l.starts_with("frame="))
        .collect();
    assert!(said.iter().all(|l| !l.starts_with("err")), "{said:?}");
    assert!(said[0].starts_with("ok wait stopped after "), "{said:?}");
    assert_eq!(said[1..], ["closing", "exit", "ended=Ok(())"], "{said:?}");
    let (status, _) = run.end();
    assert_eq!(status.code(), Some(0), "{status:?}");
}

/// A second signal while the first is still being handled ends the process
/// at once, with status 1.
#[test]
fn a_second_quit_signal_ends_the_process_at_once() {
    let mut run = Run::start("twice", "stubborn");
    run.send("frames 1");
    run.until("ok frames 1 ");
    run.signal("TERM");
    run.until("closing");
    run.signal("TERM");
    let (status, rest) = run.end();
    assert_eq!(status.code(), Some(1), "{status:?}");
    assert_eq!(rest, [""; 0], "the game never finished closing");
}

/// Once the run is over a signal does what it did before the run: its
/// default action, which ends the process by that signal.
#[test]
fn a_signal_after_the_run_takes_its_default_action() {
    use std::os::unix::process::ExitStatusExt;
    let mut run = Run::start("afterwards", "afterwards");
    run.send("quit");
    let lines = run.until("idle");
    assert!(lines.contains(&"ok quit".to_owned()) && lines.contains(&"ended=Ok(())".to_owned()));
    run.signal("TERM");
    let (status, _) = run.end();
    assert_eq!(
        status.signal(),
        Some(15),
        "ended by SIGTERM itself: {status:?}"
    );
    assert_eq!(status.code(), None);
}

/// Another run ending does not stop this one watching: its quit signal
/// still closes the game and ends the run cleanly.
#[test]
fn a_run_still_watches_for_signals_after_another_run_ended() {
    let mut run = Run::start("another", "another-run");
    run.send("frames 1");
    let lines = run.until("ok frames 1 ");
    assert!(lines.contains(&"inner=Ok(())".to_owned()), "{lines:?}");
    run.signal("TERM");
    let lines = run.until("ended=");
    let said: Vec<&str> = lines.iter().map(String::as_str).collect();
    assert_eq!(said, ["closing", "exit", "ended=Ok(())"]);
    let (status, _) = run.end();
    assert_eq!(status.code(), Some(0), "{status:?}");
}
