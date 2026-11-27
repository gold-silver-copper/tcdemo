//! `Rect`'s arithmetic and `Color`'s mixing and encoding: no device needed.

mod dice;

use dice::Dice;
use gpu::{Color, Rect, rgb};

/// A rectangle with whole-number sides, so sums and differences are exact.
fn whole_rect(dice: &mut Dice) -> Rect {
    Rect::new(
        dice.whole(-40, 40),
        dice.whole(-40, 40),
        dice.whole(0, 50),
        dice.whole(0, 50),
    )
}

fn area(r: &Rect) -> f32 {
    r.w * r.h
}

/// A rectangle never has a negative size, whatever it is made from.
#[test]
fn a_rectangle_made_with_a_negative_size_is_empty() {
    let r = Rect::new(3.0, 4.0, -5.0, -0.5);
    assert_eq!((r.x, r.y, r.w, r.h), (3.0, 4.0, 0.0, 0.0));
    assert_eq!((r.right(), r.bottom()), (3.0, 4.0));
    assert!(!r.contains((3.0, 4.0)), "an empty rectangle holds no point");
    let none = Rect::default();
    assert_eq!((none.x, none.y, none.w, none.h), (0.0, 0.0, 0.0, 0.0));
}

/// A rectangle holds its top-left edge and not its bottom-right one, so two
/// rectangles side by side never both hold a point.
#[test]
fn a_rectangle_holds_its_left_and_top_edges_but_not_its_right_and_bottom() {
    let r = Rect::new(10.0, 20.0, 30.0, 40.0);
    assert_eq!((r.right(), r.bottom()), (40.0, 60.0));
    assert!(r.contains((10.0, 20.0)));
    assert!(r.contains((39.5, 59.5)));
    assert!(!r.contains((40.0, 30.0)));
    assert!(!r.contains((20.0, 60.0)));
    assert!(!r.contains((9.5, 30.0)));
    assert!(!r.contains((20.0, 19.5)));
    assert!(!r.contains((f32::NAN, 30.0)), "no rectangle holds a NaN");
}

/// The intersection is the part of both: the same either way round, never
/// of negative size, and a point is in it exactly when it is in both.
#[test]
fn an_intersection_holds_exactly_the_points_both_rectangles_hold() {
    let mut dice = Dice::seeded(1);
    let mut met = 0;
    for _ in 0..2000 {
        let (a, b) = (whole_rect(&mut dice), whole_rect(&mut dice));
        let both = a.intersect(&b);
        // Worked out here from the edges: the later left and top, the
        // earlier right and bottom, and no size where those cross.
        let (x, y) = (a.x.max(b.x), a.y.max(b.y));
        let w = ((a.x + a.w).min(b.x + b.w) - x).max(0.0);
        let h = ((a.y + a.h).min(b.y + b.h) - y).max(0.0);
        assert_eq!(
            (both.x, both.y, both.w, both.h),
            (x, y, w, h),
            "{a:?} {b:?}"
        );
        let other = b.intersect(&a);
        assert_eq!(
            (other.x, other.y, other.w, other.h),
            (x, y, w, h),
            "{b:?} {a:?}"
        );
        assert!(both.w >= 0.0 && both.h >= 0.0, "{both:?}");
        assert!(
            area(&both) <= area(&a).min(area(&b)),
            "{a:?} {b:?} {both:?}"
        );
        met += usize::from(area(&both) > 0.0);
        for _ in 0..8 {
            // Half-way points: never on an edge's rounding.
            let p = (dice.whole(-45, 95) + 0.5, dice.whole(-45, 95) + 0.5);
            // In a rectangle, by its edges (the test's own reckoning).
            let within = |r: &Rect| p.0 >= r.x && p.0 < r.x + r.w && p.1 >= r.y && p.1 < r.y + r.h;
            assert_eq!(
                both.contains(p),
                within(&a) && within(&b),
                "{p:?} in {a:?} and {b:?}: {both:?}"
            );
        }
    }
    assert!(met > 200, "the rectangles tried seldom met: {met}");
}

/// Rectangles that do not meet intersect to nothing; one inside another
/// intersects to itself.
#[test]
fn rectangles_apart_intersect_to_nothing_and_a_rectangle_inside_another_to_itself() {
    let outer = Rect::new(0.0, 0.0, 100.0, 80.0);
    let inner = Rect::new(10.0, 20.0, 30.0, 40.0);
    assert_eq!(outer.intersect(&inner), inner);
    assert_eq!(outer.intersect(&outer), outer);
    for apart in [
        Rect::new(100.0, 0.0, 10.0, 10.0), // touching the right edge
        Rect::new(-10.0, 0.0, 10.0, 10.0),
        Rect::new(0.0, 80.0, 10.0, 10.0),
        Rect::new(500.0, 500.0, 10.0, 10.0),
    ] {
        assert_eq!(area(&outer.intersect(&apart)), 0.0, "{apart:?}");
    }
}

/// Shrinking takes `by` off every side and stops at nothing; a negative
/// `by` grows the rectangle.
#[test]
fn shrinking_takes_the_same_off_every_side_and_stops_at_empty() {
    let r = Rect::new(10.0, 20.0, 30.0, 40.0);
    assert_eq!(r.shrink(5.0), Rect::new(15.0, 25.0, 20.0, 30.0));
    assert_eq!(r.shrink(0.0), r);
    assert_eq!(r.shrink(-5.0), Rect::new(5.0, 15.0, 40.0, 50.0));
    let gone = r.shrink(100.0);
    assert_eq!((gone.w, gone.h), (0.0, 0.0));
}

/// Each `take_*` cuts a strip off one side: the strip and what is left lie
/// side by side, cover the rectangle exactly, and a cut bigger than the
/// rectangle takes all of it and leaves nothing.
#[test]
fn a_strip_taken_and_what_is_left_make_up_the_rectangle() {
    let mut dice = Dice::seeded(2);
    for _ in 0..2000 {
        let whole = whole_rect(&mut dice);
        let cut = dice.whole(0, 70);

        let mut rest = whole;
        let top = rest.take_top(cut);
        assert_eq!(top.h, cut.min(whole.h));
        assert_eq!((top.x, top.y, top.w), (whole.x, whole.y, whole.w));
        assert_eq!((rest.x, rest.w, rest.y), (whole.x, whole.w, top.bottom()));
        assert_eq!(top.h + rest.h, whole.h);

        let mut rest = whole;
        let bottom = rest.take_bottom(cut);
        assert_eq!(bottom.h, cut.min(whole.h));
        assert_eq!((rest.x, rest.y, rest.w), (whole.x, whole.y, whole.w));
        assert_eq!(
            (bottom.x, bottom.w, bottom.y),
            (whole.x, whole.w, rest.bottom())
        );
        assert_eq!(bottom.bottom(), whole.bottom());

        let mut rest = whole;
        let left = rest.take_left(cut);
        assert_eq!(left.w, cut.min(whole.w));
        assert_eq!((left.x, left.y, left.h), (whole.x, whole.y, whole.h));
        assert_eq!((rest.y, rest.h, rest.x), (whole.y, whole.h, left.right()));
        assert_eq!(left.w + rest.w, whole.w);

        let mut rest = whole;
        let right = rest.take_right(cut);
        assert_eq!(right.w, cut.min(whole.w));
        assert_eq!((rest.x, rest.y, rest.h), (whole.x, whole.y, whole.h));
        assert_eq!(
            (right.y, right.h, right.x),
            (whole.y, whole.h, rest.right())
        );
        assert_eq!(right.right(), whole.right());
    }
}

/// A layout that keeps cutting strips off never runs past the rectangle it
/// began with, however much it asks for.
#[test]
fn strips_cut_one_after_another_stay_inside_and_never_overlap() {
    let mut dice = Dice::seeded(3);
    for _ in 0..300 {
        let whole = whole_rect(&mut dice);
        let mut rest = whole;
        let mut taken = 0.0;
        for _ in 0..12 {
            let strip = match dice.below(4) {
                0 => rest.take_top(dice.whole(0, 20)),
                1 => rest.take_bottom(dice.whole(0, 20)),
                2 => rest.take_left(dice.whole(0, 20)),
                _ => rest.take_right(dice.whole(0, 20)),
            };
            // Inside the rectangle it was cut from, by its own edges.
            assert!(strip.x >= whole.x && strip.x + strip.w <= whole.x + whole.w);
            assert!(strip.y >= whole.y && strip.y + strip.h <= whole.y + whole.h);
            // Beside what is left, not over it (or one of the two is empty).
            let beside = strip.x + strip.w <= rest.x
                || rest.x + rest.w <= strip.x
                || strip.y + strip.h <= rest.y
                || rest.y + rest.h <= strip.y;
            assert!(
                beside || area(&strip) == 0.0 || area(&rest) == 0.0,
                "{strip:?} over {rest:?}"
            );
            taken += area(&strip);
        }
        assert_eq!(taken + area(&rest), area(&whole));
    }
}

/// A cut that is not a number takes everything rather than leaving a
/// rectangle with NaN in it.
#[test]
fn a_cut_that_is_not_a_number_leaves_no_nan_behind() {
    let mut rest = Rect::new(1.0, 2.0, 30.0, 40.0);
    let strips = [
        rest.take_top(f32::NAN),
        rest.take_left(f32::NAN),
        rest.take_bottom(f32::INFINITY),
        rest.take_right(f32::INFINITY),
        rest,
    ];
    for r in strips {
        assert!([r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()), "{r:?}");
    }
}

/// `rgb` is an opaque colour, `with_alpha` changes only the opacity, and
/// `encoded` is each byte as a share of 255.
#[test]
fn a_colour_encodes_to_its_bytes_over_255() {
    let c = rgb(0x336699);
    assert_eq!(c.alpha, 1.0);
    assert_eq!(
        c.encoded(),
        [
            0x33 as f32 / 255.0,
            0x66 as f32 / 255.0,
            0x99 as f32 / 255.0,
            1.0
        ]
    );
    let faint = c.with_alpha(0.25);
    assert_eq!((faint.rgb, faint.alpha), (0x336699, 0.25));
    assert_eq!(rgb(0x000000).encoded(), [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(rgb(0xffffff).encoded(), [1.0, 1.0, 1.0, 1.0]);
}

/// Linear light is black for black and white for white, never brighter
/// than the encoded value, rises with it, and leaves the opacity alone.
#[test]
fn linear_light_rises_with_the_encoded_value_from_black_to_white() {
    let mut last = -1.0;
    for byte in 0..=255u32 {
        let c = Color {
            rgb: byte * 0x010101,
            alpha: 0.5,
        };
        let [r, g, b, a] = c.linear();
        assert!(r == g && g == b, "grey stays grey: {byte}");
        assert_eq!(a, 0.5);
        assert!((0.0..=1.0).contains(&r), "{byte}: {r}");
        assert!(r <= byte as f32 / 255.0 + 1e-6, "{byte}: {r}");
        assert!(r > last, "{byte}: {r} after {last}");
        last = r;
    }
    assert_eq!(rgb(0x000000).linear(), [0.0, 0.0, 0.0, 1.0]);
    assert!((rgb(0xffffff).linear()[0] - 1.0).abs() < 1e-6);
    // Known points of the sRGB curve (IEC 61966-2-1), worked out by hand:
    // 10/255 is on the straight foot, 0.0392157 / 12.92; the others are
    // ((c + 0.055) / 1.055) to the power 2.4, for c = 64, 128, 192 of 255.
    for (byte, light) in [
        (10u32, 0.003_035_3),
        (64, 0.051_269),
        (128, 0.215_86),
        (192, 0.527_12),
    ] {
        let got = rgb(byte * 0x010101).linear()[1];
        assert!((got - light).abs() < 2e-5, "{byte}: {got}, not {light}");
    }
}

fn channels(c: Color) -> [i32; 3] {
    [16, 8, 0].map(|s| ((c.rgb >> s) & 0xFF) as i32)
}

/// A mix begins at one colour, ends at the other, and in between every
/// channel and the opacity lie between the two.
#[test]
fn a_mix_lies_between_its_two_colours() {
    let mut dice = Dice::seeded(4);
    for _ in 0..3000 {
        let a = rgb(dice.below(1 << 24) as u32).with_alpha(dice.share());
        let b = rgb(dice.below(1 << 24) as u32).with_alpha(dice.share());
        assert_eq!(a.mix(b, 0.0), a);
        assert_eq!(a.mix(b, 1.0).rgb, b.rgb);
        assert!((a.mix(b, 1.0).alpha - b.alpha).abs() < 1e-6);
        let t = dice.share();
        let m = a.mix(b, t);
        assert!(m.rgb <= 0xFF_FFFF);
        for ((m, a), b) in channels(m).into_iter().zip(channels(a)).zip(channels(b)) {
            assert!((a.min(b)..=a.max(b)).contains(&m), "{m} of {a}..{b} at {t}");
            let exact = a as f32 + (b - a) as f32 * t;
            assert!((m as f32 - exact).abs() <= 0.501, "{m} for {exact}");
        }
        assert!((a.alpha.min(b.alpha) - 1e-6..=a.alpha.max(b.alpha) + 1e-6).contains(&m.alpha));
    }
    assert_eq!(rgb(0x000000).mix(rgb(0xffffff), 0.5).rgb, 0x808080);
    let same = rgb(0x204060).mix(rgb(0x204060), 0.3);
    assert_eq!((same.rgb, same.alpha), (0x204060, 1.0));
}

/// A mix past either end (an animation that overshoots) keeps every channel
/// a byte of its own: red does not spill out of green.
#[test]
fn a_mix_past_its_ends_keeps_each_channel_in_its_own_byte() {
    let (black, green, white) = (rgb(0x000000), rgb(0x00ff00), rgb(0xffffff));
    assert_eq!(black.mix(green, 2.0).rgb, 0x00ff00);
    assert_eq!(green.mix(black, -1.0).rgb, 0x00ff00);
    assert_eq!(white.mix(black, 3.0).rgb, 0x000000);
    assert_eq!(black.mix(white, f32::INFINITY).rgb, 0xffffff);
    let mut dice = Dice::seeded(5);
    for _ in 0..2000 {
        let a = rgb(dice.below(1 << 24) as u32);
        let b = rgb(dice.below(1 << 24) as u32);
        let m = a.mix(b, dice.between(-4.0, 5.0));
        assert!(m.rgb <= 0xFF_FFFF, "{:#x}", m.rgb);
        for ((m, a), b) in channels(m).into_iter().zip(channels(a)).zip(channels(b)) {
            // Where the two ends agree on a channel there is nothing to mix.
            assert!(a != b || m == a, "{m} from {a} and {b}");
        }
    }
}
