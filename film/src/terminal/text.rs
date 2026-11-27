//! What each scene's screens say, as scripts timed in beats: the host's
//! output, and a person typing on the sixteenths. Slot 18 holds the
//! badges' and nameplates' words (models.wgsl's `plate_text`).

use super::tty::{Ev, Tty, play};

const NAME: &str = "TERMINAL COLLECTIVE";

/// The badges' words, a row each (models.wgsl reads them by row).
const PLATES: [&str; 13] = [
    "VT100",
    "VT220",
    "LSI",
    "ADM",
    "IBM",
    "3278 2",
    "TEKTRONIX",
    "commodore",
    "PET",
    "2001 Series",
    "personal",
    "T E L E T Y P E",
    "computer",
];

fn plates() -> Tty {
    let mut t = Tty::new(40, PLATES.len());
    t.cursor = false;
    for (y, s) in PLATES.iter().enumerate() {
        t.at(0, y, s);
    }
    t
}

fn run(cols: usize, rows: usize, script: &[Ev], beat: f32, spb: f32) -> Tty {
    let mut t = Tty::new(cols, rows);
    play(&mut t, script, beat, spb);
    t
}

/// The name, centred on a line `cols` wide.
fn centred(s: &str, cols: usize) -> String {
    format!("{}{s}", " ".repeat(cols.saturating_sub(s.len()) / 2))
}

/// A banner's rows: `s` in letters seven characters tall, each dot of the
/// font a `#`, as banner(6) printed them, centred on `width` columns.
fn banner(s: &str, width: usize) -> Vec<String> {
    (0..7)
        .map(|row| {
            let line: String = s
                .chars()
                .map(|c| {
                    let g = window::font::glyph(c);
                    let dots: String = g.get(row).map(|l| l.chars().map(|d| if d == '#' { '#' } else { ' ' }).collect()).unwrap_or_default();
                    dots + " "
                })
                .collect();
            format!("{}{line}", " ".repeat(width.saturating_sub(line.len()) / 2))
        })
        .collect()
}

/// The Teletype prints the title (shots 00 and 01, and its paper in the
/// finale): TERMINAL a row every two beats, two line feeds on the fourth
/// bar, COLLECTIVE a row a beat, then a line feed a beat lifting it clear
/// of the hood.
fn asr_title() -> Vec<Ev> {
    let mut v = vec![Ev::Cursor(false)];
    for (r, row) in banner("TERMINAL", 72).into_iter().enumerate() {
        v.push(Ev::At(2.0 + 2.0 * r as f32));
        v.push(Ev::Out(row + "\n", 64.0));
    }
    v.push(Ev::At(16.0));
    v.push(Ev::Now("\n\n".into()));
    for (r, row) in banner("COLLECTIVE", 72).into_iter().enumerate() {
        v.push(Ev::At(18.0 + r as f32));
        v.push(Ev::Out(row + "\n", 96.0));
    }
    for b in 26..48 {
        v.push(Ev::At(b as f32));
        v.push(Ev::Now("\n".into()));
    }
    v
}

/// The VT100 logging in (scene 02).
fn vt100_login() -> Vec<Ev> {
    vec![
        Ev::At(1.0),
        Ev::Out("collective!login: ".into(), 24.0),
        Ev::Wait(0.5),
        Ev::Type("tc\n".into()),
        Ev::Out("Password:".into(), 24.0),
        Ev::Wait(1.0),
        Ev::Type("\n".into()),
        Ev::Out("Last login: Thu Nov 19 23:58 on ttyS0\n\n".into(), 64.0),
        Ev::Out("  welcome to the\n".into(), 32.0),
        Ev::Out("  \x02T E R M I N A L   C O L L E C T I V E\x02\n\n".into(), 32.0),
        Ev::Out("$ ".into(), 16.0),
        Ev::Wait(1.0),
        Ev::Type("who\n".into()),
        Ev::Out("tc       ttyS0    Nov 19 23:59\nada      ttyS1    Nov 19 21:02\nken      ttyS2    Nov 19 22:47\ndmr      ttyS3    Nov 19 22:48\n".into(), 64.0),
        Ev::Out("$ ".into(), 16.0),
        Ev::Wait(1.0),
        Ev::Type("write ada\n".into()),
        Ev::Type("see you on the wire\n".into()),
    ]
}

/// The ADM-3A (shot 03): the collective's members, in its upper case.
fn adm_members() -> Vec<Ev> {
    vec![
        Ev::Out("$ ".into(), 16.0),
        Ev::At(2.0),
        Ev::Type("CAT MEMBERS\n".into()),
        Ev::Out("\nTHE TERMINAL COLLECTIVE\n\n".into(), 32.0),
        Ev::Out("  ORHUN PARMAKSIZ\n".into(), 24.0),
        Ev::Out("  SAMUEL AKESSON\n".into(), 24.0),
        Ev::Out("  CORENTIN HUMBERT\n".into(), 24.0),
        Ev::Out("  STEPHEN KORZENIEWSKI\n".into(), 24.0),
        Ev::Out("\n$ ".into(), 16.0),
    ]
}

/// The PET boots to BASIC and runs a loop (shot 04).
fn pet_basic() -> Vec<Ev> {
    vec![
        Ev::Out("*** COMMODORE BASIC ***\n\n 7167 BYTES FREE\n\nREADY.\n".into(), 40.0),
        Ev::Wait(1.0),
        Ev::Type("10 PRINT \"TERMINAL COLLECTIVE \";\n".into()),
        Ev::Type("20 GOTO 10\n".into()),
        // RUN on the sixth bar: the name fills the screen as the camera arrives
        Ev::At(23.0),
        Ev::Type("RUN\n".into()),
        Ev::Out(LOOP.clone(), 48.0),
    ]
}

static LOOP: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| "TERMINAL COLLECTIVE ".repeat(60));

/// The IBM 3278 (shot 05): a grift program on the screen, run; the
/// screen repainted with what it prints, the name in letters seven rows
/// tall, a row at a time.
fn ibm_grift() -> Vec<Ev> {
    const PROGRAM: [&str; 14] = [
        "; banner.grift: a word in letters made of #, seven rows tall",
        "",
        "(define! font (read-font \"font-5x7.grift\"))",
        "",
        "(define! row-of",
        "  (lambda! (word row)",
        "    (apply join (map (lambda! (letter) (join (glyph font letter row) \" \"))",
        "                     (letters word)))))",
        "",
        "(define! banner",
        "  (lambda! (word)",
        "    (for-each (lambda! (row) (display (row-of word row) \"\\n\"))",
        "              (list 0 1 2 3 4 5 6))))",
        "",
    ];
    let mut v = vec![Ev::Cursor(false), Ev::At(0.5), Ev::Place(0, 23, "\x01 4 \x01 B          \x01 \x01".into())];
    v.push(Ev::Place(2, 0, "\x02EDIT\x02  BANNER GRIFT A1".into()));
    for (y, line) in PROGRAM.iter().enumerate() {
        v.push(Ev::At(1.0 + y as f32 * 0.5));
        v.push(Ev::Place(2, 2 + y, (*line).into()));
    }
    v.push(Ev::At(9.0));
    v.push(Ev::Place(2, 16, "(banner \"TERMINAL\")".into()));
    v.push(Ev::At(10.0));
    v.push(Ev::Place(2, 17, "(banner \"COLLECTIVE\")".into()));
    v.push(Ev::At(11.0));
    v.push(Ev::Place(2, 21, "===> grift banner.grift".into()));
    v.push(Ev::At(13.0));
    v.push(Ev::Place(0, 23, "\x01 4 \x01 B   X SYSTEM  \x01 \x01".into()));
    // the screen repainted with the output
    v.push(Ev::At(14.0));
    v.push(Ev::Now("\x0c\n\n".into()));
    v.push(Ev::Place(0, 23, "\x01 4 \x01 B          \x01 \x01".into()));
    for (r, row) in banner("TERMINAL", 80).into_iter().enumerate() {
        v.push(Ev::At(14.5 + r as f32 * 0.5));
        v.push(Ev::Place(0, 3 + r, row));
    }
    for (r, row) in banner("COLLECTIVE", 80).into_iter().enumerate() {
        v.push(Ev::At(18.5 + r as f32 * 0.5));
        v.push(Ev::Place(0, 12 + r, row));
    }
    v.push(Ev::At(23.0));
    v.push(Ev::Place(2, 21, "READY; T=0.01/0.02 23:59:12".into()));
    v
}

/// The VT220 (shot 07): its self-test's VT220 OK on the second bar, then
/// grift run at its prompt, the forms typed and their values printed.
fn vt220_grift() -> Vec<Ev> {
    let mut v = vec![
        Ev::Now("\n".into()),
        Ev::At(8.0),
        Ev::Out("VT220 OK\n\n".into(), 12.0),
        Ev::At(10.0),
        Ev::Out("$ ".into(), 16.0),
        Ev::Type("rlwrap grift\n".into()),
    ];
    let session: [(&str, &str); 6] = [
        ("(define! members (list \"orhun\" \"samuel\" \"corentin\" \"stephen\"))", "#inert"),
        ("(map byte-length members)", "(5 6 8 7)"),
        ("(define! hello (lambda! (name) (join \"hello, \" name)))", "#inert"),
        ("(for-each (lambda! (n) (display (hello n) \"\\n\")) members)", "hello, orhun\nhello, samuel\nhello, corentin\nhello, stephen\n#inert"),
        ("(define! quote! (vau! (x) #ignore x))", "#inert"),
        ("(quote! (terminal collective))", "(terminal collective)"),
    ];
    for (form, value) in session {
        v.push(Ev::Out(format!("{form}\n"), 48.0));
        v.push(Ev::Out(format!("{value}\n"), 64.0));
    }
    v
}



/// The screens of scene `which` at `t` seconds (a beat is `spb` seconds).
pub fn grids(which: u32, t: f32, spb: f32) -> Vec<(usize, Tty)> {
    let beat = t / spb;
    let mut out = vec![(18, plates())];
    match which {
        // the Teletype prints the title, close and then whole
        0 => out.push((0, run(72, 40, &asr_title(), beat, spb))),
        1 => out.push((0, run(72, 40, &asr_title(), beat + 32.0, spb))),
        // the Tek's alpha text in its top left corner, over the plot
        2 => out.push((0, run(74, 26, &[Ev::Cursor(false), Ev::At(4.0), Ev::Out("TERMINAL COLLECTIVE\nSURFACE PLOT  Z = COS(7R) EXP(-1.6R)".into(), 16.0)], beat, spb))),
        3 => out.push((0, run(80, 24, &adm_members(), beat, spb))),
        4 => out.push((0, run(40, 25, &pet_basic(), beat, spb))),
        5 => out.push((0, run(80, 24, &ibm_grift(), beat, spb))),
        // the VT100: logged in, then the name typed in letters three
        // times the size on the sixteenths as the camera slides with it
        6 => {
            if beat < 16.0 {
                out.push((0, run(80, 24, &vt100_login(), beat + 8.0, spb)));
            } else {
                let s = [Ev::Now("\n\n\n".into()), Ev::At(17.0), Ev::Out(format!("  {NAME}"), 4.0)];
                out.push((0, run(24, 8, &s, beat, spb)));
            }
        }
        7 => out.push((0, run(80, 24, &vt220_grift(), beat, spb))),
        // the keys' shot: no screen in frame
        8 => {}
        // all together: every screen says the name, the Teletype's paper
        // its banner
        9 => {
            let line = |cols: usize, rows: usize, at: f32| {
                let mut s = vec![Ev::At(at)];
                for _ in 0..rows / 2 - 1 {
                    s.push(Ev::Now("\n".into()));
                }
                s.push(Ev::Out(centred(NAME, cols), 12.0));
                s
            };
            out.push((0, run(40, 12, &line(40, 12, 0.0), beat + 8.0, spb)));
            out.push((1, run(40, 12, &line(40, 12, 0.0), beat + 8.0, spb)));
            out.push((2, run(40, 25, &line(40, 25, 0.0), beat + 8.0, spb)));
            out.push((3, run(40, 12, &line(40, 12, 0.0), beat + 8.0, spb)));
            out.push((4, run(40, 12, &line(40, 12, 0.0), beat + 8.0, spb)));
            out.push((7, run(72, 40, &asr_title(), beat + 48.0, spb)));
        }
        // the end: the name, where to find the collective, the cursor
        _ => {
            let s = [
                Ev::Now("\n\n\n".into()),
                Ev::Out(format!("{}\n\n\n", centred(NAME, 40)), 24.0),
                Ev::Out("   youtube.com/@TerminalCollectiveOrg\n\n".into(), 32.0),
                Ev::Out("     github.com/terminalcollective\n\n\n     ".into(), 32.0),
            ];
            out.push((0, run(40, 14, &s, beat, spb)));
        }
    }
    out
}
