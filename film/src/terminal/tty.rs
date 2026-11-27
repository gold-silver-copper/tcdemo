//! The terminals' own text, worked out on the CPU every frame: each screen
//! is a grid of cells that a script types into (a person at a keyboard, a
//! host printing, a clear), replayed from the start of the shot to its time
//! `t`, so the picture is the same at any time asked for. The grids, the
//! font and the keyboards' legends go to the shader as one buffer of u32.
//!
//! The buffer's layout (`txt` in core.wgsl):
//!
//! - `0 .. FONT_WORDS`: the font, two words a glyph for ASCII 32..=127,
//!   bit `y * 5 + x` of the 45 lit or not (window's 5 x 9 dots).
//! - then `GRIDS` grids of `GRID_WORDS`: a header (columns, rows, the
//!   cursor's column (`NO_CURSOR`: none) and row) and `MAX_COLS * MAX_ROWS`
//!   cells. A cell is its character (bits 0..8), its attributes (8..16:
//!   `BOLD`, `REVERSE`, `DIM`) and when it was written (16..32, hundredths of
//!   a second into the shot), so a just-typed letter glows hot.

/// Glyphs in the font: ASCII 32 ..= 127.
pub const GLYPHS: usize = 96;
pub const FONT_WORDS: usize = GLYPHS * 2;
pub const MAX_COLS: usize = 112;
pub const MAX_ROWS: usize = 40;
pub const GRID_WORDS: usize = 4 + MAX_COLS * MAX_ROWS;
/// Grids in the buffer: ten screens (0..10) and eight keyboards (10..18).
pub const GRIDS: usize = 20;
pub const WORDS: usize = FONT_WORDS + GRIDS * GRID_WORDS;
pub const NO_CURSOR: u32 = 0xFFFF;

pub const BOLD: u32 = 1;
pub const REVERSE: u32 = 2;
pub const DIM: u32 = 4;

/// The font as the shader reads it.
pub fn font() -> [u32; FONT_WORDS] {
    let mut out = [0u32; FONT_WORDS];
    for (i, pair) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let Some(c) = char::from_u32(32 + i as u32) else { continue };
        for (y, row) in window::font::glyph(c).iter().enumerate() {
            for (x, b) in row.bytes().enumerate() {
                if b == b'#' {
                    let bit = y * 5 + x;
                    if let Some(w) = pair.get_mut(bit / 32) {
                        *w |= 1 << (bit % 32);
                    }
                }
            }
        }
    }
    out
}

/// One screen's grid.
pub struct Tty {
    pub cols: usize,
    pub rows: usize,
    cells: Vec<u32>,
    pub cx: usize,
    pub cy: usize,
    attr: u32,
    pub cursor: bool,
    /// The time the next character is written at (seconds into the shot).
    now: f32,
}

impl Tty {
    pub fn new(cols: usize, rows: usize) -> Tty {
        let cols = cols.clamp(1, MAX_COLS);
        let rows = rows.clamp(1, MAX_ROWS);
        Tty { cols, rows, cells: vec![32; cols * rows], cx: 0, cy: 0, attr: 0, cursor: true, now: 0.0 }
    }

    fn scroll(&mut self) {
        self.cells.drain(0..self.cols);
        self.cells.extend(std::iter::repeat_n(32, self.cols));
        self.cy = self.rows - 1;
    }

    /// One character at the cursor (or what a control character does):
    /// `\n` a new line, `\r` back to the start, `\x08` back one, `\x0c`
    /// clears the screen, `\x01` reverse on or off, `\x02` bold on or off,
    /// `\x03` dim on or off.
    pub fn put(&mut self, c: char) {
        match c {
            '\n' => {
                self.cx = 0;
                self.cy += 1;
                if self.cy >= self.rows {
                    self.scroll();
                }
            }
            '\r' => self.cx = 0,
            '\x08' => self.cx = self.cx.saturating_sub(1),
            '\x0c' => {
                self.cells.fill(32);
                self.cx = 0;
                self.cy = 0;
            }
            '\x01' => self.attr ^= REVERSE,
            '\x02' => self.attr ^= BOLD,
            '\x03' => self.attr ^= DIM,
            c => {
                if self.cx >= self.cols {
                    self.put('\n');
                }
                let code = if (' '..='\u{7f}').contains(&c) { c as u32 } else { '?' as u32 };
                let stamp = ((self.now.max(0.0) * 100.0) as u32).min(0xFFFF);
                if let Some(cell) = self.cells.get_mut(self.cy * self.cols + self.cx) {
                    *cell = code | (self.attr << 8) | (stamp << 16);
                }
                self.cx += 1;
            }
        }
    }

    /// Writes `s` at the cursor position given, without moving the cursor.
    pub fn at(&mut self, x: usize, y: usize, s: &str) {
        let (cx, cy) = (self.cx, self.cy);
        self.cx = x;
        self.cy = y.min(self.rows - 1);
        for c in s.chars() {
            if self.cx < self.cols {
                self.put(c);
            }
        }
        self.cx = cx;
        self.cy = cy;
    }

    /// This grid in the buffer's words.
    fn write(&self, out: &mut [u32]) {
        let cursor = if self.cursor { self.cx.min(self.cols - 1) as u32 } else { NO_CURSOR };
        let head = [self.cols as u32, self.rows as u32, cursor, self.cy as u32];
        for (o, h) in out.iter_mut().zip(head) {
            *o = h;
        }
        for (y, row) in self.cells.chunks(self.cols).enumerate() {
            let start = 4 + y * MAX_COLS;
            if let Some(dst) = out.get_mut(start..start + row.len()) {
                dst.copy_from_slice(row);
            }
        }
    }
}

/// What happens on a screen, in order. Times are in beats of the shot.
pub enum Ev {
    /// Nothing until this beat.
    At(f32),
    /// Nothing for this many beats.
    Wait(f32),
    /// Typed by a person: one character a sixteenth note, with the odd
    /// hesitation.
    Type(String),
    /// Printed by the host: `rate` characters a beat.
    Out(String, f32),
    /// Printed all at once.
    Now(String),
    /// The cursor on or off.
    Cursor(bool),
    /// Text placed at a column and row, all at once (a form, a status line).
    Place(usize, usize, String),
}

/// Plays `script` onto `tty` up to `beat` (seconds per beat `spb`).
pub fn play(tty: &mut Tty, script: &[Ev], beat: f32, spb: f32) {
    let mut b = 0.0f32;
    let mut n = 0u32;
    for ev in script {
        if b > beat {
            return;
        }
        match ev {
            Ev::At(at) => b = b.max(*at),
            Ev::Wait(w) => b += w,
            Ev::Cursor(on) => tty.cursor = *on,
            Ev::Type(s) => {
                for c in s.chars() {
                    n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    // A person: on the sixteenths, now and then a beat's
                    // eighth late.
                    b += if (n >> 16).is_multiple_of(7) { 0.5 } else { 0.25 };
                    if b > beat {
                        return;
                    }
                    tty.now = b * spb;
                    tty.put(c);
                }
            }
            Ev::Out(s, rate) => {
                for c in s.chars() {
                    b += 1.0 / rate.max(0.01);
                    if b > beat {
                        return;
                    }
                    tty.now = b * spb;
                    tty.put(c);
                }
            }
            Ev::Now(s) => {
                tty.now = b * spb;
                for c in s.chars() {
                    tty.put(c);
                }
            }
            Ev::Place(x, y, s) => {
                tty.now = b * spb;
                tty.at(*x, *y, s);
            }
        }
    }
}

/// The buffer for a frame: `base` (the font and the keyboards, the same
/// every frame), then each screen's grid in its slot.
pub fn buffer(base: &[u32], grids: &[(usize, Tty)]) -> Vec<u32> {
    let mut out = base.to_vec();
    out.resize(WORDS, 0);
    for (slot, tty) in grids {
        let start = FONT_WORDS + slot * GRID_WORDS;
        if let Some(dst) = out.get_mut(start..start + GRID_WORDS) {
            tty.write(dst);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_lands_on_the_sixteenths_and_scrolls() {
        let mut t = Tty::new(10, 3);
        play(&mut t, &[Ev::Type("abc".into())], 0.5, 0.5);
        // a at 0.25, b at 0.5 (or later on a hesitation): at least one
        assert!(t.cx >= 1 && t.cx <= 2);
        let mut t = Tty::new(4, 2);
        play(&mut t, &[Ev::Now("one\ntwo\nsix".into())], 0.0, 0.5);
        assert_eq!(t.cells.first().map(|c| c & 0xFF), Some('t' as u32));
        assert_eq!(t.cells.get(4).map(|c| c & 0xFF), Some('s' as u32));
    }

    #[test]
    fn the_font_has_lit_dots_where_the_glyph_does() {
        let f = font();
        // 'I' (73): the top row's middle dot.
        let i = (73 - 32) * 2;
        assert!(f.get(i).is_some_and(|w| w & (1 << 2) != 0));
        // space is dark
        assert_eq!((f.first(), f.get(1)), (Some(&0), Some(&0)));
    }
}
