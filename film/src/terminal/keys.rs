//! The keyboards' layouts, key by key, as REFERENCES.md has them, built
//! into a grid slot each for the shader (core.wgsl `kb_*`).
//!
//! A slot's rows 0..ROWS are the key rows, its column q (0..112) a quarter
//! of a key unit across: each word there is the key covering that quarter
//! (its index in the row, its first quarter, its width in quarters, its
//! colour) or `NONE`. Word 111 of a row is where the row starts, front to
//! back, in quarters. Rows 8.. hold the legends: a key's text from its
//! first quarter on.

use super::tty::{GRID_WORDS, MAX_COLS};

/// No key here.
pub const NONE: u32 = 0xFF;
/// The key colours a model maps to its materials.
pub const LIGHT: u32 = 1;
pub const DARK: u32 = 2;
pub const RED: u32 = 3;
pub const BLUE: u32 = 4;

/// One key: its legend, its width in units and its colour (0: a gap).
type K = (&'static str, f32, u32);
/// A row: how far down it starts (units from the top row's back edge),
/// where its first key starts (units from the left) and its keys.
type Row = (f32, f32, &'static [K]);

const G: u32 = 0;

/// The VT100's keyboard: all caps dark, legends cream.
pub fn vt100() -> Vec<Row> {
    const D: u32 = DARK;
    vec![
        (0.0, 0.0, &[("SET", 1.0, D), ("", 10.0, G), ("^", 1.0, D), ("v", 1.0, D), ("<", 1.0, D), (">", 1.0, D), ("", 0.75, G), ("PF1", 1.0, D), ("PF2", 1.0, D), ("PF3", 1.0, D), ("PF4", 1.0, D)]),
        (1.0, 0.0, &[("ESC", 1.0, D), ("1", 1.0, D), ("2", 1.0, D), ("3", 1.0, D), ("4", 1.0, D), ("5", 1.0, D), ("6", 1.0, D), ("7", 1.0, D), ("8", 1.0, D), ("9", 1.0, D), ("0", 1.0, D), ("-", 1.0, D), ("=", 1.0, D), ("`", 1.0, D), ("BS", 1.0, D), ("BRK", 1.0, D), ("", 0.75, G), ("7", 1.0, D), ("8", 1.0, D), ("9", 1.0, D), ("-", 1.0, D)]),
        (2.0, 0.0, &[("TAB", 1.5, D), ("Q", 1.0, D), ("W", 1.0, D), ("E", 1.0, D), ("R", 1.0, D), ("T", 1.0, D), ("Y", 1.0, D), ("U", 1.0, D), ("I", 1.0, D), ("O", 1.0, D), ("P", 1.0, D), ("[", 1.0, D), ("]", 1.0, D), ("DEL", 1.0, D), ("RET", 1.5, D), ("", 0.75, G), ("4", 1.0, D), ("5", 1.0, D), ("6", 1.0, D), (",", 1.0, D)]),
        (3.0, 0.0, &[("CTRL", 1.25, D), ("CAPS", 1.25, D), ("A", 1.0, D), ("S", 1.0, D), ("D", 1.0, D), ("F", 1.0, D), ("G", 1.0, D), ("H", 1.0, D), ("J", 1.0, D), ("K", 1.0, D), ("L", 1.0, D), (";", 1.0, D), ("'", 1.0, D), ("", 1.5, D), ("\\", 1.0, D), ("", 0.75, G), ("1", 1.0, D), ("2", 1.0, D), ("3", 1.0, D), ("ENT", 1.0, D)]),
        (4.0, 0.0, &[("NO S", 1.0, D), ("SHIFT", 1.75, D), ("Z", 1.0, D), ("X", 1.0, D), ("C", 1.0, D), ("V", 1.0, D), ("B", 1.0, D), ("N", 1.0, D), ("M", 1.0, D), (",", 1.0, D), (".", 1.0, D), ("/", 1.0, D), ("SHIFT", 1.75, D), ("LF", 1.0, D), ("", 1.25, G), ("0", 2.0, D), (".", 1.0, D), ("", 1.0, D)]),
        (5.0, 0.0, &[("", 3.0, G), ("", 9.0, D)]),
    ]
}

/// The VT220's LK201: light typewriter keys, dark function and editing keys.
pub fn lk201() -> Vec<Row> {
    const L: u32 = LIGHT;
    const D: u32 = DARK;
    vec![
        (0.0, 0.0, &[("HOLD", 1.0, D), ("PRNT", 1.0, D), ("SET", 1.0, D), ("DATA", 1.0, D), ("BRK", 1.0, D), ("", 1.0, G), ("F6", 1.0, D), ("F7", 1.0, D), ("F8", 1.0, D), ("F9", 1.0, D), ("F10", 1.0, D), ("", 0.5, G), ("F11", 1.0, D), ("F12", 1.0, D), ("F13", 1.0, D), ("F14", 1.0, D), ("", 0.5, G), ("HELP", 1.0, D), ("DO", 2.0, D), ("", 0.5, G), ("F17", 1.0, D), ("F18", 1.0, D), ("F19", 1.0, D), ("F20", 1.0, D)]),
        (1.5, 0.0, &[("`", 1.0, L), ("1", 1.0, L), ("2", 1.0, L), ("3", 1.0, L), ("4", 1.0, L), ("5", 1.0, L), ("6", 1.0, L), ("7", 1.0, L), ("8", 1.0, L), ("9", 1.0, L), ("0", 1.0, L), ("-", 1.0, L), ("=", 1.0, L), ("<X]", 2.0, L), ("", 0.5, G), ("FIND", 1.0, D), ("INS", 1.0, D), ("REM", 1.0, D), ("", 0.5, G), ("PF1", 1.0, L), ("PF2", 1.0, L), ("PF3", 1.0, L), ("PF4", 1.0, L)]),
        (2.5, 0.0, &[("TAB", 1.5, L), ("Q", 1.0, L), ("W", 1.0, L), ("E", 1.0, L), ("R", 1.0, L), ("T", 1.0, L), ("Y", 1.0, L), ("U", 1.0, L), ("I", 1.0, L), ("O", 1.0, L), ("P", 1.0, L), ("[", 1.0, L), ("]", 1.0, L), ("RET", 1.5, L), ("", 0.5, G), ("SEL", 1.0, D), ("PREV", 1.0, D), ("NEXT", 1.0, D), ("", 0.5, G), ("7", 1.0, L), ("8", 1.0, L), ("9", 1.0, L), ("-", 1.0, L)]),
        (3.5, 0.0, &[("CTRL", 1.0, L), ("LOCK", 1.25, L), ("A", 1.0, L), ("S", 1.0, L), ("D", 1.0, L), ("F", 1.0, L), ("G", 1.0, L), ("H", 1.0, L), ("J", 1.0, L), ("K", 1.0, L), ("L", 1.0, L), (";", 1.0, L), ("'", 1.0, L), ("\\", 1.0, L), ("", 0.75, L), ("", 1.5, G), ("^", 1.0, D), ("", 1.5, G), ("4", 1.0, L), ("5", 1.0, L), ("6", 1.0, L), (",", 1.0, L)]),
        (4.5, 0.0, &[("SHIFT", 1.5, L), ("<>", 1.0, L), ("Z", 1.0, L), ("X", 1.0, L), ("C", 1.0, L), ("V", 1.0, L), ("B", 1.0, L), ("N", 1.0, L), ("M", 1.0, L), (",", 1.0, L), (".", 1.0, L), ("/", 1.0, L), ("SHIFT", 2.5, L), ("", 0.5, G), ("<", 1.0, D), ("v", 1.0, D), (">", 1.0, D), ("", 0.5, G), ("1", 1.0, L), ("2", 1.0, L), ("3", 1.0, L), ("ENT", 1.0, L)]),
        (5.5, 0.0, &[("", 1.5, G), ("COMP", 1.5, L), ("", 9.0, L), ("", 3.0, G), ("", 0.5, G), ("", 3.0, G), ("", 0.5, G), ("0", 2.0, L), (".", 1.0, L), ("", 1.0, L)]),
    ]
}

/// The Model M (1391401): pearl alphas, grey modifiers.
pub fn model_m() -> Vec<Row> {
    const L: u32 = LIGHT;
    const D: u32 = DARK;
    vec![
        (0.0, 0.0, &[("Esc", 1.0, D), ("", 1.0, G), ("F1", 1.0, D), ("F2", 1.0, D), ("F3", 1.0, D), ("F4", 1.0, D), ("", 0.5, G), ("F5", 1.0, D), ("F6", 1.0, D), ("F7", 1.0, D), ("F8", 1.0, D), ("", 0.5, G), ("F9", 1.0, D), ("F10", 1.0, D), ("F11", 1.0, D), ("F12", 1.0, D), ("", 0.25, G), ("Prt", 1.0, D), ("Scr", 1.0, D), ("Pau", 1.0, D)]),
        (1.5, 0.0, &[("`", 1.0, L), ("1", 1.0, L), ("2", 1.0, L), ("3", 1.0, L), ("4", 1.0, L), ("5", 1.0, L), ("6", 1.0, L), ("7", 1.0, L), ("8", 1.0, L), ("9", 1.0, L), ("0", 1.0, L), ("-", 1.0, L), ("=", 1.0, L), ("<-", 2.0, D), ("", 0.25, G), ("Ins", 1.0, D), ("Hom", 1.0, D), ("PgU", 1.0, D), ("", 0.25, G), ("Num", 1.0, D), ("/", 1.0, D), ("*", 1.0, D), ("-", 1.0, D)]),
        (2.5, 0.0, &[("Tab", 1.5, D), ("Q", 1.0, L), ("W", 1.0, L), ("E", 1.0, L), ("R", 1.0, L), ("T", 1.0, L), ("Y", 1.0, L), ("U", 1.0, L), ("I", 1.0, L), ("O", 1.0, L), ("P", 1.0, L), ("[", 1.0, L), ("]", 1.0, L), ("\\", 1.5, L), ("", 0.25, G), ("Del", 1.0, D), ("End", 1.0, D), ("PgD", 1.0, D), ("", 0.25, G), ("7", 1.0, L), ("8", 1.0, L), ("9", 1.0, L), ("+", 1.0, D)]),
        (3.5, 0.0, &[("Caps", 1.75, D), ("A", 1.0, L), ("S", 1.0, L), ("D", 1.0, L), ("F", 1.0, L), ("G", 1.0, L), ("H", 1.0, L), ("J", 1.0, L), ("K", 1.0, L), ("L", 1.0, L), (";", 1.0, L), ("'", 1.0, L), ("Enter", 2.25, D), ("", 3.5, G), ("4", 1.0, L), ("5", 1.0, L), ("6", 1.0, L), ("", 1.0, D)]),
        (4.5, 0.0, &[("Shift", 2.25, D), ("Z", 1.0, L), ("X", 1.0, L), ("C", 1.0, L), ("V", 1.0, L), ("B", 1.0, L), ("N", 1.0, L), ("M", 1.0, L), (",", 1.0, L), (".", 1.0, L), ("/", 1.0, L), ("Shift", 2.75, D), ("", 1.25, G), ("^", 1.0, D), ("", 1.25, G), ("1", 1.0, L), ("2", 1.0, L), ("3", 1.0, L), ("Ent", 1.0, D)]),
        (5.5, 0.0, &[("Ctrl", 1.5, D), ("", 1.0, G), ("Alt", 1.5, D), ("", 7.0, L), ("Alt", 1.5, D), ("", 1.0, G), ("Ctrl", 1.5, D), ("", 0.25, G), ("<", 1.0, D), ("v", 1.0, D), (">", 1.0, D), ("", 0.25, G), ("0", 2.0, L), (".", 1.0, L), ("", 1.0, D)]),
    ]
}

/// The ADM-3A: all caps near black, white legends; the arrows on H J K L.
pub fn adm3a() -> Vec<Row> {
    const D: u32 = DARK;
    vec![
        (0.0, 0.5, &[("1", 1.0, D), ("2", 1.0, D), ("3", 1.0, D), ("4", 1.0, D), ("5", 1.0, D), ("6", 1.0, D), ("7", 1.0, D), ("8", 1.0, D), ("9", 1.0, D), ("0", 1.0, D), (":", 1.0, D), ("-", 1.0, D), ("HOME", 1.0, D)]),
        (1.0, 0.0, &[("ESC", 1.0, D), ("Q", 1.0, D), ("W", 1.0, D), ("E", 1.0, D), ("R", 1.0, D), ("T", 1.0, D), ("Y", 1.0, D), ("U", 1.0, D), ("I", 1.0, D), ("O", 1.0, D), ("P", 1.0, D), ("LF", 1.0, D), ("RET", 1.0, D), ("HERE", 1.0, D)]),
        (2.0, 0.25, &[("CTRL", 1.0, D), ("A", 1.0, D), ("S", 1.0, D), ("D", 1.0, D), ("F", 1.0, D), ("G", 1.0, D), ("H<", 1.0, D), ("Jv", 1.0, D), ("K^", 1.0, D), ("L>", 1.0, D), (";", 1.0, D), ("@", 1.0, D), ("\\", 1.0, D), ("RUB", 1.0, D), ("BRK", 1.0, D)]),
        (3.0, 0.75, &[("SHFT", 1.0, D), ("Z", 1.0, D), ("X", 1.0, D), ("C", 1.0, D), ("V", 1.0, D), ("B", 1.0, D), ("N", 1.0, D), ("M", 1.0, D), (",", 1.0, D), (".", 1.0, D), ("/", 1.0, D), ("SHFT", 1.0, D), ("RPT", 1.0, D), ("CLR", 1.0, D)]),
        (4.0, 2.75, &[("", 9.0, D)]),
    ]
}

/// The PET 2001-N's full-size keyboard (the graphics layout): the deck
/// all keys, the datasette gone; dark caps, the specials red and blue, a
/// numeric keypad at the right.
pub fn pet() -> Vec<Row> {
    const L: u32 = LIGHT;
    vec![
        (0.0, 0.0, &[("!", 1.0, L), ("\"", 1.0, L), ("#", 1.0, L), ("$", 1.0, L), ("%", 1.0, L), ("'", 1.0, L), ("&", 1.0, L), ("\\", 1.0, L), ("(", 1.0, L), (")", 1.0, L), ("<", 1.0, L), ("CLR", 1.0, RED), ("INS", 1.0, RED), ("", 0.5, G), ("7", 1.0, L), ("8", 1.0, L), ("9", 1.0, L), ("/", 1.0, L)]),
        (1.0, 0.0, &[("RVS", 1.0, BLUE), ("Q", 1.0, L), ("W", 1.0, L), ("E", 1.0, L), ("R", 1.0, L), ("T", 1.0, L), ("Y", 1.0, L), ("U", 1.0, L), ("I", 1.0, L), ("O", 1.0, L), ("P", 1.0, L), ("^", 1.0, L), ("CRS", 1.0, BLUE), ("", 0.5, G), ("4", 1.0, L), ("5", 1.0, L), ("6", 1.0, L), ("*", 1.0, L)]),
        (2.0, 0.0, &[("RUN", 1.75, BLUE), ("A", 1.0, L), ("S", 1.0, L), ("D", 1.0, L), ("F", 1.0, L), ("G", 1.0, L), ("H", 1.0, L), ("J", 1.0, L), ("K", 1.0, L), ("L", 1.0, L), (":", 1.0, L), ("RET", 1.25, RED), ("", 0.5, G), ("1", 1.0, L), ("2", 1.0, L), ("3", 1.0, L), ("+", 1.0, L)]),
        (3.0, 0.0, &[("SHIFT", 1.75, RED), ("Z", 1.0, L), ("X", 1.0, L), ("C", 1.0, L), ("V", 1.0, L), ("B", 1.0, L), ("N", 1.0, L), ("M", 1.0, L), (",", 1.0, L), (";", 1.0, L), ("?", 1.0, L), ("SHIFT", 1.25, RED), ("", 0.5, G), ("0", 1.0, L), (".", 1.0, L), ("-", 1.0, L), ("=", 1.0, L)]),
        (4.0, 3.0, &[("", 7.0, L)]),
    ]
}

/// The Teletype 33: grey cylinders, upper case.
pub fn asr33() -> Vec<Row> {
    const D: u32 = DARK;
    const L: u32 = LIGHT;
    vec![
        (0.0, 0.5, &[("1", 1.0, D), ("2", 1.0, D), ("3", 1.0, D), ("4", 1.0, D), ("5", 1.0, D), ("6", 1.0, D), ("7", 1.0, D), ("8", 1.0, D), ("9", 1.0, D), ("0", 1.0, D), (":", 1.0, D), ("-", 1.0, D), ("HERE", 1.0, D)]),
        (1.0, 0.0, &[("ESC", 1.0, D), ("Q", 1.0, D), ("W", 1.0, D), ("E", 1.0, D), ("R", 1.0, D), ("T", 1.0, D), ("Y", 1.0, D), ("U", 1.0, D), ("I", 1.0, D), ("O", 1.0, D), ("P", 1.0, D), ("LF", 1.0, D), ("RET", 1.0, D)]),
        (2.0, 0.25, &[("CTRL", 1.0, D), ("A", 1.0, D), ("S", 1.0, D), ("D", 1.0, D), ("F", 1.0, D), ("G", 1.0, D), ("H", 1.0, D), ("J", 1.0, D), ("K", 1.0, D), ("L", 1.0, D), (";", 1.0, D), ("RUB", 1.0, D), ("", 0.5, G), ("REPT", 1.0, D), ("BRK", 1.0, D)]),
        (3.0, 0.0, &[("SHIFT", 1.5, D), ("Z", 1.0, D), ("X", 1.0, D), ("C", 1.0, D), ("V", 1.0, D), ("B", 1.0, D), ("N", 1.0, D), ("M", 1.0, D), (",", 1.0, D), (".", 1.0, D), ("/", 1.0, D), ("SHIFT", 1.5, D)]),
        (4.0, 2.5, &[("", 8.0, L)]),
    ]
}

/// The 3278's beam-spring board: control blocks either side, cream alphas.
pub fn ibm3278() -> Vec<Row> {
    const L: u32 = LIGHT;
    const D: u32 = DARK;
    vec![
        (0.0, 0.0, &[("SYS", 1.0, D), ("ATTN", 1.0, D), ("", 0.5, G), ("`", 1.0, L), ("1", 1.0, L), ("2", 1.0, L), ("3", 1.0, L), ("4", 1.0, L), ("5", 1.0, L), ("6", 1.0, L), ("7", 1.0, L), ("8", 1.0, L), ("9", 1.0, L), ("0", 1.0, L), ("-", 1.0, L), ("=", 1.0, L), ("<-", 1.0, D), ("", 0.5, G), ("DUP", 1.0, D), ("FM", 1.0, D), ("", 0.5, G), ("PF13", 1.0, D), ("PF14", 1.0, D), ("PF15", 1.0, D)]),
        (1.0, 0.0, &[("CLR", 1.0, D), ("CSEL", 1.0, D), ("", 0.5, G), ("->|", 1.5, D), ("Q", 1.0, L), ("W", 1.0, L), ("E", 1.0, L), ("R", 1.0, L), ("T", 1.0, L), ("Y", 1.0, L), ("U", 1.0, L), ("I", 1.0, L), ("O", 1.0, L), ("P", 1.0, L), ("[", 1.0, L), ("]", 1.0, L), ("", 0.5, D), ("", 0.5, G), ("^", 1.0, D), ("INS", 1.0, D), ("", 0.5, G), ("PF16", 1.0, D), ("PF17", 1.0, D), ("PF18", 1.0, D)]),
        (2.0, 0.0, &[("ERIN", 1.0, D), ("EREF", 1.0, D), ("", 0.5, G), ("LOCK", 1.75, D), ("A", 1.0, L), ("S", 1.0, L), ("D", 1.0, L), ("F", 1.0, L), ("G", 1.0, L), ("H", 1.0, L), ("J", 1.0, L), ("K", 1.0, L), ("L", 1.0, L), (";", 1.0, L), ("'", 1.0, L), ("ENTER", 1.25, D), ("", 0.5, G), ("<", 1.0, D), (">", 1.0, D), ("", 0.5, G), ("PF19", 1.0, D), ("PF20", 1.0, D), ("PF21", 1.0, D)]),
        (3.0, 0.0, &[("PA1", 1.0, D), ("PA2", 1.0, D), ("", 0.5, G), ("SHIFT", 2.25, D), ("Z", 1.0, L), ("X", 1.0, L), ("C", 1.0, L), ("V", 1.0, L), ("B", 1.0, L), ("N", 1.0, L), ("M", 1.0, L), (",", 1.0, L), (".", 1.0, L), ("/", 1.0, L), ("SHIFT", 1.75, D), ("", 0.5, G), ("v", 1.0, D), ("DEL", 1.0, D), ("", 0.5, G), ("PF22", 1.0, D), ("PF23", 1.0, D), ("PF24", 1.0, D)]),
        (4.0, 0.0, &[("TEST", 1.0, D), ("RST", 1.0, D), ("", 0.5, G), ("ALT", 1.5, D), ("", 1.5, G), ("", 8.0, D), ("", 1.0, G), ("ALT", 1.5, D)]),
    ]
}

/// The 4014's typewriter keys: light caps on the dark shelf.
pub fn tek() -> Vec<Row> {
    const L: u32 = LIGHT;
    vec![
        (0.0, 0.5, &[("1", 1.0, L), ("2", 1.0, L), ("3", 1.0, L), ("4", 1.0, L), ("5", 1.0, L), ("6", 1.0, L), ("7", 1.0, L), ("8", 1.0, L), ("9", 1.0, L), ("0", 1.0, L), (":", 1.0, L), ("-", 1.0, L), ("^", 1.0, L), ("BRK", 1.0, L)]),
        (1.0, 0.0, &[("ESC", 1.0, L), ("Q", 1.0, L), ("W", 1.0, L), ("E", 1.0, L), ("R", 1.0, L), ("T", 1.0, L), ("Y", 1.0, L), ("U", 1.0, L), ("I", 1.0, L), ("O", 1.0, L), ("P", 1.0, L), ("@", 1.0, L), ("[", 1.0, L), ("LF", 1.0, L), ("DEL", 1.0, L)]),
        (2.0, 0.25, &[("CTRL", 1.0, L), ("A", 1.0, L), ("S", 1.0, L), ("D", 1.0, L), ("F", 1.0, L), ("G", 1.0, L), ("H", 1.0, L), ("J", 1.0, L), ("K", 1.0, L), ("L", 1.0, L), (";", 1.0, L), ("]", 1.0, L), ("RET", 1.75, L)]),
        (3.0, 0.0, &[("SHIFT", 1.75, L), ("Z", 1.0, L), ("X", 1.0, L), ("C", 1.0, L), ("V", 1.0, L), ("B", 1.0, L), ("N", 1.0, L), ("M", 1.0, L), (",", 1.0, L), (".", 1.0, L), ("/", 1.0, L), ("SHIFT", 1.75, L)]),
        (4.0, 2.5, &[("", 9.0, L)]),
    ]
}

/// The slots the keyboards live in, by machine.
pub const SLOT_VT100: usize = 10;
pub const SLOT_LK201: usize = 11;
pub const SLOT_MODEL_M: usize = 12;
pub const SLOT_ADM3A: usize = 13;
pub const SLOT_PET: usize = 14;
pub const SLOT_ASR33: usize = 15;
pub const SLOT_3278: usize = 16;
pub const SLOT_TEK: usize = 17;

/// Every keyboard, in its slot.
pub fn all() -> Vec<(usize, Vec<Row>)> {
    vec![
        (SLOT_VT100, vt100()),
        (SLOT_LK201, lk201()),
        (SLOT_MODEL_M, model_m()),
        (SLOT_ADM3A, adm3a()),
        (SLOT_PET, pet()),
        (SLOT_ASR33, asr33()),
        (SLOT_3278, ibm3278()),
        (SLOT_TEK, tek()),
    ]
}

/// One keyboard as its slot's words.
pub fn words(rows: &[Row]) -> Vec<u32> {
    let mut out = vec![0u32; GRID_WORDS];
    let set = |out: &mut Vec<u32>, row: usize, col: usize, v: u32| {
        if let Some(w) = out.get_mut(4 + row * MAX_COLS + col) {
            *w = v;
        }
    };
    // the grid's full size (so the legends' rows read), and the key rows'
    // count where a screen keeps its cursor's row
    let head = [MAX_COLS as u32, super::tty::MAX_ROWS as u32, super::tty::NO_CURSOR, rows.len() as u32];
    for (o, h) in out.iter_mut().zip(head) {
        *o = h;
    }
    for (r, (z, x0, keys)) in rows.iter().enumerate() {
        for q in 0..MAX_COLS - 1 {
            set(&mut out, r, q, NONE);
        }
        set(&mut out, r, MAX_COLS - 1, (z * 4.0).round() as u32);
        let mut q = (x0 * 4.0).round() as usize;
        for (i, (legend, w, colour)) in keys.iter().enumerate() {
            let wq = (w * 4.0).round() as usize;
            if *colour != G {
                let word = (i as u32 & 0xFF) | ((q as u32 & 0xFF) << 8) | ((wq as u32 & 0xFF) << 16) | (colour << 24);
                for c in q..(q + wq).min(MAX_COLS - 1) {
                    set(&mut out, r, c, word);
                }
                for (j, ch) in legend.chars().take(wq.max(1)).enumerate() {
                    set(&mut out, 8 + r, q + j, ch as u32);
                }
            }
            q += wq;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_keyboard_fits_its_slot() {
        for (_, rows) in super::all() {
            assert!(rows.len() <= 8);
            for (_, x0, keys) in &rows {
                let width: f32 = x0 + keys.iter().map(|k| k.1).sum::<f32>();
                assert!(width * 4.0 < (super::MAX_COLS - 1) as f32, "a row {width} units wide");
            }
        }
    }
}
