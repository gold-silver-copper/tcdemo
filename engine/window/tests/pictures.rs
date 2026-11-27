//! The bitmap font's shapes and the PNG writer, read back by a reader
//! written here from the PNG, zlib and deflate rules.
// Tests may panic: that is how they fail.
#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

use window::font::{self, ADVANCE, H, LINE, W};
use window::png;

// The font.

/// The lit dots of `c`, row by row.
fn dots(c: char) -> Vec<Vec<bool>> {
    let rows = font::glyph(c);
    rows.iter()
        .map(|row| row.bytes().map(|b| b == b'#').collect())
        .collect()
}

fn lit(c: char, rows: std::ops::Range<usize>) -> bool {
    dots(c)[rows].iter().flatten().any(|d| *d)
}

/// The marks the font has beyond ASCII, and some characters it does not have.
const MARKS: &str = "°▶▼■";
const UNKNOWN: &str = "éЖ字🙂\n\0\u{7f}";

fn printable() -> impl Iterator<Item = char> {
    (' '..='~').chain(MARKS.chars()).chain(UNKNOWN.chars())
}

/// Every character, known or not, has a glyph of `H` rows of `W` dots, and
/// a cell leaves room between glyphs and between lines.
#[test]
fn every_glyph_is_five_dots_wide_and_nine_tall() {
    for c in printable() {
        let rows = font::glyph(c);
        assert_eq!(rows.len(), H);
        for row in rows {
            assert_eq!(row.len(), W, "{c:?}: {row:?}");
            assert!(
                row.bytes().all(|b| b == b'#' || b == b'.'),
                "{c:?}: {row:?}"
            );
        }
    }
    assert_eq!(
        (ADVANCE - W, LINE - H),
        (1, 2),
        "a column and two rows of space"
    );
}

/// A space is empty and every other printable ASCII character shows something.
#[test]
fn only_the_space_is_blank() {
    assert!(!lit(' ', 0..H));
    for c in '!'..='~' {
        assert!(lit(c, 0..H), "{c:?} is blank");
    }
}

/// Letters and digits can be told apart: no two share a glyph.
#[test]
fn letters_and_digits_all_look_different() {
    let all: Vec<char> = ('A'..='Z').chain('a'..='z').chain('0'..='9').collect();
    for (n, a) in all.iter().enumerate() {
        for b in &all[n + 1..] {
            assert_ne!(font::glyph(*a), font::glyph(*b), "{a:?} and {b:?}");
        }
    }
}

/// Anything the font does not have shows as `?`.
#[test]
fn an_unknown_character_shows_as_a_question_mark() {
    for c in UNKNOWN.chars() {
        assert_eq!(font::glyph(c), font::glyph('?'), "{c:?}");
    }
    assert_ne!(font::glyph('?'), font::glyph(' '));
}

/// Every character the font has is drawn as itself: none but `?` looks
/// like the mark for a character it lacks. All of printable ASCII,
/// punctuation included, and the marks beyond it.
#[test]
fn no_character_the_font_has_is_drawn_as_the_unknown_mark() {
    for c in (' '..='~').chain(MARKS.chars()).filter(|c| *c != '?') {
        assert_ne!(font::glyph(c), font::glyph('?'), "{c:?} is drawn as '?'");
    }
}

/// The marks menus and transport controls use have shapes of their own,
/// standing on the line like capitals.
#[test]
fn the_menu_marks_have_their_own_shapes() {
    let marks: Vec<char> = MARKS.chars().collect();
    for (n, a) in marks.iter().enumerate() {
        assert_ne!(
            font::glyph(*a),
            font::glyph('?'),
            "{a:?} is not in the font"
        );
        assert!(lit(*a, 0..7) && !lit(*a, 7..H), "{a:?}");
        for b in &marks[n + 1..] {
            assert_ne!(font::glyph(*a), font::glyph(*b), "{a:?} and {b:?}");
        }
    }
}

/// Capitals and digits stand 7 dots tall on the line; nothing but g j p q y
/// goes below it.
#[test]
fn capitals_stand_seven_tall_and_only_g_j_p_q_y_descend() {
    for c in ('A'..='Z').chain('0'..='9') {
        assert!(lit(c, 0..1) && lit(c, 6..7), "{c:?} is not 7 tall");
    }
    for c in ' '..='~' {
        assert_eq!(lit(c, 7..H), "gjpqy".contains(c), "{c:?}");
    }
}

/// Lower case without an ascender or a dot fills the 5-dot x-height: rows
/// 2 to 6, nothing above.
#[test]
fn lower_case_has_a_five_dot_x_height() {
    for c in "acegmnopqrsuvwxyz".chars() {
        assert!(!lit(c, 0..2), "{c:?} rises above the x-height");
        assert!(lit(c, 2..3) && lit(c, 6..7), "{c:?} does not fill it");
    }
    for c in "bdfhklt".chars() {
        assert!(lit(c, 0..1), "{c:?} has no ascender");
    }
}

/// The runs of a glyph are its lit dots, each row's stretches whole (two
/// runs never touch), rows top first and columns left first.
#[test]
fn the_runs_of_a_glyph_are_its_lit_dots() {
    for c in printable() {
        let mut drawn = vec![vec![false; W]; H];
        let mut before: Option<(usize, usize)> = None;
        for (row, col, len) in font::runs(c) {
            assert!(
                len > 0 && row < H && col + len <= W,
                "{c:?}: {row} {col} {len}"
            );
            if let Some((last_row, end)) = before {
                assert!(
                    row > last_row || (row == last_row && col > end),
                    "{c:?}: runs out of order or touching at row {row}"
                );
            }
            before = Some((row, col + len));
            for dot in &mut drawn[row][col..col + len] {
                *dot = true;
            }
        }
        assert_eq!(drawn, dots(c), "{c:?}");
    }
}

// The PNG writer.

/// CRC-32 as PNG defines it, by table.
fn crc32(bytes: &[u8]) -> u32 {
    let table: Vec<u32> = (0..256u32)
        .map(|n| {
            (0..8).fold(n, |c, _| {
                if c & 1 == 1 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                }
            })
        })
        .collect();
    !bytes.iter().fold(u32::MAX, |crc, b| {
        table[usize::from((crc as u8) ^ b)] ^ (crc >> 8)
    })
}

/// Adler-32 as zlib defines it, in 64 bits.
fn adler32(bytes: &[u8]) -> u32 {
    let (a, b) = bytes.iter().fold((1u64, 0u64), |(a, b), x| {
        let a = (a + u64::from(*x)) % 65521;
        (a, (b + a) % 65521)
    });
    (b << 16 | a) as u32
}

fn be32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes(bytes.try_into().expect("four bytes"))
}

/// Reads a PNG as the writer promises to write it (8-bit RGBA, unfiltered
/// rows, stored deflate blocks), checking every length and checksum on the
/// way: width, height and the pixels.
fn decode(file: &[u8]) -> (u32, u32, Vec<u8>) {
    assert_eq!(&file[..8], b"\x89PNG\r\n\x1a\n", "the PNG signature");
    let mut chunks = Vec::new();
    let mut rest = &file[8..];
    while !rest.is_empty() {
        let len = be32(&rest[..4]) as usize;
        let (kind, data) = (&rest[4..8], &rest[8..8 + len]);
        assert_eq!(
            be32(&rest[8 + len..12 + len]),
            crc32(&rest[4..8 + len]),
            "CRC of {kind:?}"
        );
        chunks.push((kind, data));
        rest = &rest[12 + len..];
    }
    let kinds: Vec<&[u8]> = chunks.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(kinds, [b"IHDR", b"IDAT", b"IEND"]);
    let (header, z) = (chunks[0].1, chunks[1].1);
    assert!(chunks[2].1.is_empty());

    assert_eq!(header.len(), 13);
    let (width, height) = (be32(&header[..4]), be32(&header[4..8]));
    assert_eq!(header[8..], [8, 6, 0, 0, 0], "8-bit RGBA, not interlaced");

    assert_eq!(z[0] & 0x0f, 8, "deflate");
    assert_eq!(
        (u32::from(z[0]) * 256 + u32::from(z[1])) % 31,
        0,
        "the zlib header check"
    );
    assert_eq!(z[1] & 0x20, 0, "no preset dictionary");
    let mut raw = Vec::new();
    let mut at = 2;
    loop {
        let last = z[at];
        assert!(last <= 1, "a stored block");
        let len = u16::from_le_bytes([z[at + 1], z[at + 2]]);
        let check = u16::from_le_bytes([z[at + 3], z[at + 4]]);
        assert_eq!(check, !len, "a stored block's length check");
        raw.extend(&z[at + 5..at + 5 + usize::from(len)]);
        at += 5 + usize::from(len);
        if last == 1 {
            break;
        }
    }
    assert_eq!(
        z.len(),
        at + 4,
        "nothing after the last block but the checksum"
    );
    assert_eq!(be32(&z[at..]), adler32(&raw), "Adler-32 of the rows");

    let row = width as usize * 4 + 1;
    assert_eq!(raw.len(), row * height as usize);
    let mut rgba = Vec::new();
    for line in raw.chunks(row) {
        assert_eq!(line[0], 0, "rows are not filtered");
        rgba.extend(&line[1..]);
    }
    (width, height, rgba)
}

/// A picture's bytes from a seed.
fn picture(width: u32, height: u32, seed: u32) -> Vec<u8> {
    let mut s = seed;
    (0..width * height * 4)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 24) as u8
        })
        .collect()
}

/// The reader's own checksums are the standard ones.
#[test]
fn the_readers_checksums_match_the_published_values() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b"IEND"), 0xAE42_6082);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
}

/// A picture written as PNG reads back as the same size and pixels, from one
/// pixel up to pictures whose rows need several deflate blocks.
#[test]
fn a_picture_written_as_png_reads_back_the_same() {
    // 64 x 255 fills one block exactly (65535 bytes); 64 x 256 runs one row over.
    for (n, (width, height)) in [
        (1, 1),
        (3, 2),
        (1, 300),
        (300, 1),
        (64, 255),
        (64, 256),
        (200, 170),
    ]
    .into_iter()
    .enumerate()
    {
        let rgba = picture(width, height, n as u32);
        let file = png::encode(width, height, &rgba).unwrap();
        let (w, h, back) = decode(&file);
        assert_eq!((w, h), (width, height));
        assert!(back == rgba, "{width} x {height} came back changed");
    }
}

/// The extreme bytes survive: all 0, all 255 (the checksums' worst case).
#[test]
fn a_picture_of_one_colour_reads_back_the_same() {
    for byte in [0u8, 255] {
        let rgba = vec![byte; 128 * 130 * 4];
        let (w, h, back) = decode(&png::encode(128, 130, &rgba).unwrap());
        assert_eq!((w, h), (128, 130));
        assert!(back == rgba, "a picture of {byte}s came back changed");
    }
}

/// Bytes that are not exactly the picture's are refused, naming both
/// sizes: never a file whose header says one size and whose rows are
/// another's. So is a picture of no pixels, or one too big to count.
#[test]
fn bytes_that_are_not_the_pictures_are_refused() {
    for (w, h, len) in [
        (4, 4, 63),
        (4, 4, 65),
        (4, 4, 0),
        (3, 2, 4 * 4 * 4),
        (0, 5, 0),
        (5, 0, 0),
    ] {
        let err = png::encode(w, h, &vec![9u8; len]).unwrap_err();
        assert!(err.contains(&format!("{w}x{h}")), "{w}x{h} of {len}: {err}");
    }
    assert!(png::encode(u32::MAX, u32::MAX, &[]).is_err());
    assert!(png::encode(4, 4, &[9u8; 64]).is_ok());
}

/// The file ends with the one IEND chunk every PNG ends with.
#[test]
fn a_png_ends_with_the_standard_end_chunk() {
    let file = png::encode(2, 2, &picture(2, 2, 7)).unwrap();
    let end = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82];
    assert_eq!(file[file.len() - 12..], end);
}
