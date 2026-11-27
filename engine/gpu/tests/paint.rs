//! What a `Paint` records (rectangles and triangles in clip batches) and what it says of
//! text: widths, line height, fitting. No device needed.

mod dice;

use dice::Dice;
use gpu::{Color, Letter, Paint, Rect, rgb};

/// The bitmap font's cell, in dots, written out here and not read from the
/// font: letters are 5 wide and 9 high, a character moves the pen 5 + 1
/// and a line is 9 + 2 high.
const ADVANCE: f32 = 6.0;
const LINE: f32 = 11.0;

/// How wide `text` should be at `dot`: its characters times the advance.
fn wide(text: &str, dot: f32) -> f32 {
    text.chars().count() as f32 * ADVANCE * dot
}

/// A game's own letters, for the tests: a capital is one bar down the
/// middle of its cell, from its top row to the baseline (rows 0..7 of the
/// 5 x 9 cell); anything else is left to the bitmap font.
fn bars(paint: &mut Paint, x: f32, top: f32, c: char, color: Color) -> bool {
    if !c.is_ascii_uppercase() {
        return false;
    }
    let d = paint.dot;
    paint.rect(Rect::new(x + 2.0 * d, top, d, 7.0 * d), color);
    true
}

/// Both ways text is drawn: the bitmap font alone, and the test letters
/// in front of it.
const FACES: [Option<Letter>; 2] = [None, Some(bars)];

const SCREEN: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: 400.0,
    h: 300.0,
};

/// Every corner of every mark, in order.
fn ink_corners(paint: &Paint) -> Vec<[f32; 2]> {
    paint.marks.iter().flat_map(|m| m.corners()).collect()
}

/// The box round every corner: (left, top, right, bottom). None when
/// nothing was recorded.
fn ink(paint: &Paint) -> Option<[f32; 4]> {
    ink_corners(paint).into_iter().fold(None, |b, [x, y]| {
        let [l, t, r, d] = b.unwrap_or([x, y, x, y]);
        Some([l.min(x), t.min(y), r.max(x), d.max(y)])
    })
}

/// The batches are the marks cut into runs, one after another with none
/// left out, and neighbours differ in their clip.
fn assert_batches_cover_the_marks(paint: &Paint) {
    let mut at = 0;
    let mut last = None;
    for b in &paint.batches {
        assert_eq!(b.start, at, "a gap or an overlap before {b:?}");
        assert!(b.end > b.start, "{b:?}");
        assert_ne!(Some(b.clip), last, "two batches of one clip in a row");
        (at, last) = (b.end, Some(b.clip));
    }
    assert_eq!(at, paint.marks.len());
}

/// A rectangle is one mark on its own corners, in its colour, with
/// whole-pixel edges.
#[test]
fn a_rectangle_is_one_mark_on_its_corners_snapped_to_pixels() {
    let mut paint = Paint::new(SCREEN, 2.0);
    let color = rgb(0x4080c0).with_alpha(0.5);
    paint.rect(Rect::new(10.3, 20.6, 30.0, 40.0), color);
    // 0x40, 0x80 and 0xc0 are 64, 128 and 192 of 255.
    let want = gpu::Mark {
        shape: gpu::Shape::Rect([10.0, 21.0, 40.0, 61.0]),
        color: [64.0 / 255.0, 128.0 / 255.0, 192.0 / 255.0, 0.5],
    };
    assert_eq!(paint.marks, [want]);
    assert_eq!(ink(&paint), Some([10.0, 21.0, 40.0, 61.0]));
    assert_batches_cover_the_marks(&paint);
    assert_eq!(paint.batches.len(), 1);
}

/// Nothing is recorded for a rectangle that covers no pixel: empty, thinner
/// than a pixel's rounding, outside the clip, or not a number.
#[test]
fn a_rectangle_that_covers_no_pixel_records_nothing() {
    let mut paint = Paint::new(SCREEN, 2.0);
    for r in [
        Rect::new(10.0, 10.0, 0.0, 50.0),
        Rect::new(10.0, 10.0, 50.0, -3.0),
        Rect::new(10.1, 10.0, 0.2, 50.0),
        Rect::new(400.0, 0.0, 50.0, 50.0),
        Rect::new(-60.0, -60.0, 50.0, 50.0),
        Rect::new(f32::NAN, 10.0, 50.0, 50.0),
        Rect::new(10.0, 10.0, f32::NAN, 50.0),
    ] {
        paint.rect(r, rgb(0xffffff));
        assert!(paint.marks.is_empty() && paint.batches.is_empty(), "{r:?}");
    }
    paint.push_clip(Rect::new(100.0, 100.0, 50.0, 50.0));
    paint.rect(Rect::new(0.0, 0.0, 90.0, 90.0), rgb(0xffffff));
    assert!(paint.marks.is_empty(), "drawn outside the clip in force");
}

/// A pushed clip is cut to the one in force, popping returns to the one
/// before, and the screen's own clip is never popped.
#[test]
fn clips_nest_inside_each_other_and_the_screen_is_never_popped() {
    let mut paint = Paint::new(SCREEN, 2.0);
    assert_eq!(paint.clip(), SCREEN);
    paint.push_clip(Rect::new(300.0, 200.0, 500.0, 500.0));
    let outer = Rect::new(300.0, 200.0, 100.0, 100.0);
    assert_eq!(paint.clip(), outer);
    paint.push_clip(Rect::new(0.0, 0.0, 350.0, 250.0));
    assert_eq!(paint.clip(), Rect::new(300.0, 200.0, 50.0, 50.0));
    paint.push_clip(Rect::new(0.0, 0.0, 10.0, 10.0));
    assert_eq!((paint.clip().w, paint.clip().h), (0.0, 0.0));
    paint.pop_clip();
    paint.pop_clip();
    assert_eq!(paint.clip(), outer);
    for _ in 0..5 {
        paint.pop_clip();
    }
    assert_eq!(paint.clip(), SCREEN);
}

/// Whatever is drawn, in whatever order, under whatever clips: the batches
/// stay a clean cut of the marks, each under a clip inside the screen.
#[test]
fn batches_always_cover_the_marks_in_order_under_clips_inside_the_screen() {
    let mut dice = Dice::seeded(11);
    for _ in 0..60 {
        let mut paint = Paint::new(SCREEN, dice.whole(1, 4));
        paint.letter = if dice.once_in(2) { None } else { Some(bars) };
        for _ in 0..80 {
            let (x, y) = (dice.between(-50.0, 450.0), dice.between(-50.0, 350.0));
            let (w, h) = (dice.between(0.0, 200.0), dice.between(0.0, 200.0));
            let color = rgb(dice.below(1 << 24) as u32);
            match dice.below(9) {
                0 => paint.push_clip(Rect::new(x, y, w, h)),
                1 => paint.pop_clip(),
                2 => paint.rect(Rect::new(x, y, w, h), color),
                3 => paint.line((x, y), (x + w, y - h), 3.0, color),
                4 => paint.disc((x, y), w / 4.0, color),
                5 => paint.outline(Rect::new(x, y, w, h), 2.0, color),
                6 => paint.poly(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], color),
                7 => paint.polyline(&[(x, y), (x + w, y), (x, y + h)], 2.0, color),
                _ => drop(paint.text(x, y, "Ab 3?#", color)),
            }
        }
        assert_batches_cover_the_marks(&paint);
        assert!(!paint.marks.is_empty());
        for b in &paint.batches {
            if b.clip.w > 0.0 && b.clip.h > 0.0 {
                let (right, bottom) = (b.clip.x + b.clip.w, b.clip.y + b.clip.h);
                assert!(b.clip.x >= 0.0 && b.clip.y >= 0.0, "{:?}", b.clip);
                assert!(right <= 400.0 && bottom <= 300.0, "{:?}", b.clip);
            }
        }
        for m in &paint.marks {
            let mut numbers = m.corners().flatten().chain(m.color);
            assert!(numbers.all(f32::is_finite), "{m:?}");
        }
    }
}

/// Marks drawn one after another under one clip are one batch; a new
/// clip begins a new one.
#[test]
fn drawing_under_one_clip_is_one_batch_and_a_new_clip_begins_another() {
    let mut paint = Paint::new(SCREEN, 2.0);
    paint.rect(Rect::new(0.0, 0.0, 10.0, 10.0), rgb(0xff0000));
    paint.rect(Rect::new(20.0, 0.0, 10.0, 10.0), rgb(0x00ff00));
    assert_eq!(paint.batches.len(), 1);
    paint.push_clip(Rect::new(0.0, 0.0, 100.0, 100.0));
    paint.rect(Rect::new(40.0, 0.0, 10.0, 10.0), rgb(0x0000ff));
    paint.pop_clip();
    paint.rect(Rect::new(60.0, 0.0, 10.0, 10.0), rgb(0xffffff));
    assert_eq!(paint.batches.len(), 3);
    let spans: Vec<_> = paint.batches.iter().map(|b| (b.start, b.end)).collect();
    assert_eq!(spans, [(0, 2), (2, 3), (3, 4)]);
    assert_batches_cover_the_marks(&paint);
}

/// A line is a band as wide as asked round its two ends; a line of no
/// length is nothing; joined lines are one band for each pair of points.
#[test]
fn a_line_is_a_band_of_its_width_and_a_point_is_no_line() {
    let mut paint = Paint::new(SCREEN, 2.0);
    paint.line((50.0, 50.0), (50.0, 50.0), 4.0, rgb(0xffffff));
    assert!(paint.marks.is_empty());
    paint.line((50.0, 60.0), (150.0, 60.0), 4.0, rgb(0xffffff));
    assert_eq!(paint.marks.len(), 2, "two triangles");
    assert_eq!(ink(&paint), Some([50.0, 58.0, 150.0, 62.0]));

    let mut dice = Dice::seeded(12);
    for _ in 0..500 {
        let mut paint = Paint::new(SCREEN, 1.0);
        let a = (dice.between(0.0, 400.0), dice.between(0.0, 300.0));
        let b = (dice.between(0.0, 400.0), dice.between(0.0, 300.0));
        let w = dice.between(0.5, 12.0);
        paint.line(a, b, w, rgb(0xffffff));
        for [x, y] in ink_corners(&paint) {
            // Every corner is half the width from one of the two ends.
            let far = |p: (f32, f32)| ((x - p.0).powi(2) + (y - p.1).powi(2)).sqrt();
            let off = far(a).min(far(b));
            assert!((off - w / 2.0).abs() < 1e-2, "{off} for width {w}");
        }
    }

    let mut paint = Paint::new(SCREEN, 2.0);
    paint.polyline(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (20.0, 10.0)],
        2.0,
        rgb(0xffffff),
    );
    assert_eq!(paint.marks.len(), 3 * 2);
    paint.polyline(&[(5.0, 5.0)], 2.0, rgb(0xffffff));
    paint.polyline(&[], 2.0, rgb(0xffffff));
    assert_eq!(paint.marks.len(), 3 * 2);
}

/// A polygon of n corners is n - 2 triangles on those corners; fewer than
/// three corners are nothing.
#[test]
fn a_polygon_is_a_fan_of_triangles_on_its_own_corners() {
    let corners = [
        (10.0, 10.0),
        (60.0, 5.0),
        (90.0, 40.0),
        (50.0, 80.0),
        (5.0, 50.0),
    ];
    for n in 0..=corners.len() {
        let mut paint = Paint::new(SCREEN, 2.0);
        let pts = corners.get(..n).unwrap_or_default();
        paint.poly(pts, rgb(0xffffff));
        assert_eq!(paint.marks.len(), n.saturating_sub(2), "{n} corners");
        for [x, y] in ink_corners(&paint) {
            assert!(pts.contains(&(x, y)));
        }
    }
}

/// A disc stays within its radius, reaches it, and is finer when larger; a
/// disc of no radius is nothing. A ring's piece stays between its radii
/// and its angles.
#[test]
fn a_disc_stays_within_its_radius_and_a_ring_between_its_two() {
    let far = |[x, y]: [f32; 2], c: (f32, f32)| ((x - c.0).powi(2) + (y - c.1).powi(2)).sqrt();
    let mut triangles = 0;
    for r in [0.5, 3.0, 20.0, 150.0, 5000.0] {
        let mut paint = Paint::new(SCREEN, 2.0);
        let c = (200.0, 150.0);
        paint.disc(c, r, rgb(0xffffff));
        let reach = ink_corners(&paint)
            .into_iter()
            .map(|v| far(v, c))
            .fold(0.0, f32::max);
        assert!(reach <= r * 1.0001 && reach >= r * 0.9999, "{reach} of {r}");
        let n = paint.marks.len();
        assert!(
            (3..=240).contains(&n) && n >= triangles,
            "{n} triangles at {r}"
        );
        triangles = n;
    }
    let mut paint = Paint::new(SCREEN, 2.0);
    paint.disc((200.0, 150.0), 0.0, rgb(0xffffff));
    paint.disc((200.0, 150.0), -5.0, rgb(0xffffff));
    paint.arc((200.0, 150.0), 0.0, -1.0, 0.0, 1.0, rgb(0xffffff));
    assert!(paint.marks.is_empty());

    // A quarter ring, 3 o'clock to 6 o'clock: right of and below the centre.
    let c = (200.0, 150.0);
    paint.arc(
        c,
        40.0,
        60.0,
        0.0,
        std::f32::consts::FRAC_PI_2,
        rgb(0xffffff),
    );
    assert!(!paint.marks.is_empty());
    for v in ink_corners(&paint) {
        let d = far(v, c);
        assert!((39.99..=60.01).contains(&d), "{d}");
        assert!(v[0] >= c.0 - 0.01 && v[1] >= c.1 - 0.01, "{v:?}");
    }
}

/// An outline is drawn inside its rectangle, leaves the middle open, and
/// its corners are not drawn twice (a half-clear outline has no dark dots).
#[test]
fn an_outline_stays_inside_its_rectangle_and_leaves_the_middle_open() {
    let mut paint = Paint::new(SCREEN, 2.0);
    let r = Rect::new(20.0, 30.0, 100.0, 60.0);
    paint.outline(r, 3.0, rgb(0xffffff));
    assert_eq!(ink(&paint), Some([20.0, 30.0, 120.0, 90.0]));
    // The middle, three pixels in from each side: 23..117 by 33..87.
    let (left, top, right_edge, bottom) = (23.0, 33.0, 117.0, 87.0);
    let mut covered = 0.0;
    for mark in &paint.marks {
        let gpu::Shape::Rect([l, t, right, b]) = mark.shape else {
            panic!("{mark:?} is not a rectangle");
        };
        let apart = right <= left || l >= right_edge || b <= top || t >= bottom;
        assert!(apart, "the side {l},{t}..{right},{b} covers the middle");
        covered += (right - l) * (b - t);
    }
    // Four sides that do not overlap: 100 x 60 less the 94 x 54 middle.
    assert_eq!(covered, 6000.0 - 5076.0);
}

/// The dot is never under one pixel, and the measures are the bitmap
/// font's cell times the dot, with or without a game's own letters.
#[test]
fn text_measures_are_the_font_cell_times_the_dot_whatever_draws_the_letters() {
    for letter in FACES {
        for dot in [1.0, 2.0, 3.5] {
            let mut paint = Paint::new(SCREEN, dot);
            paint.letter = letter;
            assert_eq!(paint.dot, dot);
            assert_eq!(paint.line_height(), LINE * dot);
            assert_eq!(paint.text_width(""), 0.0);
            assert_eq!(paint.text_width("m"), ADVANCE * dot);
            // Every letter is as wide as every other.
            assert_eq!(paint.text_width("il"), 2.0 * ADVANCE * dot);
            assert_eq!(paint.text_width("MW"), 2.0 * ADVANCE * dot);
            // Characters, not bytes.
            assert_eq!(paint.text_width("éé"), 2.0 * ADVANCE * dot);
            for n in 1..40 {
                let got = paint.text_width(&"x".repeat(n));
                let want = n as f32 * ADVANCE * dot;
                assert!((got - want).abs() < 1e-3, "{n} letters: {got}");
            }
        }
    }
    assert_eq!(Paint::new(SCREEN, 0.2).dot, 1.0);
    assert_eq!(Paint::new(SCREEN, -3.0).dot, 1.0);
    assert_eq!(Paint::new(SCREEN, f32::NAN).dot, 1.0);
    assert!(Paint::default().letter.is_none());
    assert!(Paint::new(SCREEN, 2.0).letter.is_none());
}

/// Drawing text returns where the next character goes (its start on a whole
/// pixel plus the text's width), and its ink stays in its own cells.
#[test]
fn text_ends_its_width_on_and_keeps_its_ink_inside_its_cells() {
    let mut dice = Dice::seeded(13);
    for _ in 0..200 {
        let dot = dice.whole(1, 4);
        let (x, y) = (dice.between(0.0, 100.0), dice.between(0.0, 100.0));
        let text = "The quick brown fox, 0123456789: jumps (over) lazy dogs!? #~@";
        let text: String = text.chars().take(1 + dice.below(60) as usize).collect();
        for letter in FACES {
            let mut paint = Paint::new(SCREEN, dot);
            paint.letter = letter;
            let end = paint.text(x, y, &text, rgb(0xffffff));
            let width = wide(&text, dot);
            assert!(
                (end - (x.round() + width)).abs() < 1e-3,
                "{end} for {x} + {width}"
            );
            let Some([l, t, r, b]) = ink(&paint) else {
                assert!(text.trim().is_empty(), "{text:?} drew nothing");
                continue;
            };
            assert!(l >= x.round() && r <= x.round() + width, "{text:?}");
            assert!(t >= y - 1.0 && b <= y + LINE * dot, "{text:?}");
        }
    }
}

/// Text outside the clip records nothing and still moves the pen as far;
/// text half outside records only the letters whose cells show.
#[test]
fn letters_outside_the_clip_are_not_recorded_and_still_move_the_pen() {
    let mut seen = Paint::new(SCREEN, 2.0);
    let end = seen.text(10.0, 10.0, "HELLO WORLD", rgb(0xffffff));
    // Eleven characters of 6 dots of 2 pixels, from 10.
    assert_eq!(end, 10.0 + 11.0 * 12.0);

    let mut paint = Paint::new(SCREEN, 2.0);
    paint.push_clip(Rect::new(0.0, 200.0, 400.0, 50.0));
    assert_eq!(paint.text(10.0, 10.0, "HELLO WORLD", rgb(0xffffff)), end);
    assert!(paint.marks.is_empty());
    paint.pop_clip();

    // A clip over the first five letters' cells only.
    paint.push_clip(Rect::new(0.0, 0.0, 10.0 + 5.0 * 12.0, 300.0));
    assert_eq!(paint.text(10.0, 10.0, "HELLO WORLD", rgb(0xffffff)), end);
    let mut hello = Paint::new(SCREEN, 2.0);
    hello.text(10.0, 10.0, "HELLO", rgb(0xffffff));
    assert_eq!(paint.marks.len(), hello.marks.len());
    assert!(paint.marks.len() < seen.marks.len());
}

/// The bitmap font draws one rectangle for each run of lit dots in a
/// letter's row (`window::font::runs`, the font's own shape), a dot high,
/// in the letter's cell: a screen of text stays a few thousand rectangles.
#[test]
fn the_bitmap_font_draws_one_rectangle_a_run_of_dots() {
    let mut paint = Paint::new(SCREEN, 2.0);
    paint.text(10.0, 20.0, "il~", rgb(0xffffff));
    // The corners each run's rectangle should have: the letter's cell
    // begins 12 pixels after the last, its rows a dot (2 pixels) under the
    // text's top; (left, top, right, bottom).
    let mut want = Vec::new();
    for (i, c) in "il~".chars().enumerate() {
        for (row, col, len) in window::font::runs(c) {
            let left = 10.0 + 12.0 * i as f32 + 2.0 * col as f32;
            let top = 20.0 + 2.0 + 2.0 * row as f32;
            want.push([left, top, left + 2.0 * len as f32, top + 2.0]);
        }
    }
    assert!(want.len() >= 10, "three letters of {} runs", want.len());
    let got: Vec<gpu::Shape> = paint.marks.iter().map(|m| m.shape).collect();
    let want: Vec<gpu::Shape> = want.into_iter().map(gpu::Shape::Rect).collect();
    assert_eq!(got, want);
}

/// `smallest_text` is the smallest dot any text was drawn at: infinite
/// before any, untouched by empty text.
#[test]
fn the_smallest_text_drawn_is_remembered() {
    let mut paint = Paint::new(SCREEN, 3.0);
    assert_eq!(paint.smallest_text, f32::INFINITY);
    paint.text(0.0, 0.0, "", rgb(0xffffff));
    assert_eq!(paint.smallest_text, f32::INFINITY);
    paint.text(0.0, 0.0, "a", rgb(0xffffff));
    assert_eq!(paint.smallest_text, 3.0);
    paint.dot = 1.5;
    paint.text(0.0, 0.0, "b", rgb(0xffffff));
    paint.dot = 4.0;
    paint.text(0.0, 0.0, "c", rgb(0xffffff));
    assert_eq!(paint.smallest_text, 1.5);
}

/// Every printable ASCII character draws something in the bitmap font,
/// and a space draws nothing.
#[test]
fn every_printable_character_has_ink_and_a_space_has_none() {
    for letter in FACES {
        for c in ' '..='~' {
            let mut paint = Paint::new(SCREEN, 2.0);
            paint.letter = letter;
            paint.text(20.0, 20.0, &c.to_string(), rgb(0xffffff));
            assert_eq!(paint.marks.is_empty(), c == ' ', "{c:?}");
        }
    }
}

/// A game's letter function draws the characters it says it drew, in
/// each character's own cell (its top row a dot under the line's top), and
/// every character it turns down is the bitmap font's, exactly.
#[test]
fn the_games_letters_draw_what_they_take_and_the_bitmap_font_the_rest() {
    let draw = |letter, text: &str| {
        let mut paint = Paint::new(SCREEN, 3.0);
        paint.letter = letter;
        paint.text(30.0, 40.0, text, rgb(0xffffff));
        paint.marks.clone()
    };
    for c in ['a', '#', '7', 'é', '~'] {
        let text = c.to_string();
        assert_eq!(draw(Some(bars), &text), draw(None, &text), "{c:?}");
    }
    // "aB": the second cell starts 6 dots of 3 pixels after 30; its top
    // row is a dot under the line's top of 40; the bar is a dot wide, two
    // dots in, seven rows down.
    let mut want = draw(None, "a");
    let (left, top) = (30.0 + 18.0 + 6.0, 43.0);
    let (right, bottom) = (left + 3.0, top + 21.0);
    want.push(gpu::Mark {
        shape: gpu::Shape::Rect([left, top, right, bottom]),
        color: rgb(0xffffff).encoded(),
    });
    assert_eq!(draw(Some(bars), "aB"), want);
}

/// `fit` leaves text that fits alone; otherwise it gives the longest
/// beginning that fits with a `~` after it, never wider than asked.
#[test]
fn fitted_text_is_a_beginning_with_a_tilde_and_never_too_wide() {
    let mut dice = Dice::seeded(14);
    let full = "Fjällräven: the quick brown fox jumps over the lazy dog";
    for _ in 0..600 {
        let paint = Paint::new(SCREEN, dice.whole(1, 3));
        let text: String = full.chars().take(dice.below(50) as usize).collect();
        let w = dice.between(0.0, 400.0);
        let fitted = paint.fit(&text, w);
        let dot = paint.dot;
        let one = ADVANCE * dot;
        if wide(&text, dot) <= w {
            assert_eq!(fitted, text);
            continue;
        }
        if w < one {
            assert_eq!(fitted, "", "no room even for the mark at {w}");
            continue;
        }
        assert!(wide(&fitted, dot) <= w + 1e-3, "{fitted:?} in {w}");
        let Some(kept) = fitted.strip_suffix('~') else {
            panic!("{fitted:?} is cut and has no mark");
        };
        assert!(text.starts_with(kept), "{kept:?} of {text:?}");
        // The longest: one more character would not fit.
        assert!(wide(&fitted, dot) + one > w - 1e-3, "{fitted:?} in {w}");
    }
    let paint = Paint::new(SCREEN, 2.0);
    assert_eq!(paint.fit("", 0.0), "");
    assert_eq!(paint.fit("abc", f32::INFINITY), "abc");
    assert_eq!(paint.fit("abc", -5.0), "");
    // Room for three characters of 12 pixels: two and the mark.
    assert_eq!(paint.fit("abcdef", 36.0), "ab~");
    assert_eq!(paint.fit("abcdef", 35.9), "a~");
}

/// More room never gives less of the text.
#[test]
fn more_room_never_fits_less_text() {
    let paint = Paint::new(SCREEN, 2.0);
    let text = "a line of text to be cut";
    let mut kept = 0;
    for w in 0..400 {
        let n = paint.fit(text, w as f32).chars().count();
        assert!(n >= kept, "{n} characters at {w}, {kept} at one less");
        kept = n;
    }
    assert_eq!(kept, text.chars().count());
}
