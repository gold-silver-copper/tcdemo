//! What the small numbers promise, checked against the rules written out
//! here: the S-curve's ends and middle, blends, angles kept within half a
//! turn, the sRGB curve's known points, colours packed and unpacked.

use seed::num::{
    angle_delta, hex, lerp, linear, linear_to_srgb, rgb, smoothstep, srgb_to_linear, wrap_angle,
};
use std::f64::consts::{PI, TAU};

/// 0 up to the first edge, 1 from the second on, a half half-way, the
/// curve `3t^2 - 2t^3` between, never falling on the way up; the same
/// downwards when the edges are given downwards; in `f32` and in `f64`.
#[test]
fn smoothstep_is_an_s_curve_between_its_edges() {
    assert_eq!(smoothstep(2.0, 6.0, 1.0), 0.0);
    assert_eq!(smoothstep(2.0, 6.0, 2.0), 0.0);
    assert_eq!(smoothstep(2.0, 6.0, 4.0), 0.5);
    assert_eq!(smoothstep(2.0, 6.0, 6.0), 1.0);
    assert_eq!(smoothstep(2.0, 6.0, 1.0e30), 1.0);
    assert_eq!(smoothstep(2.0f32, 6.0, 3.0), 0.156_25);
    assert_eq!(smoothstep(2.0f64, 6.0, 3.0), 0.156_25);
    assert_eq!(smoothstep(2.0f64, 6.0, 5.0), 0.843_75);
    // Downwards: 1 below the lower edge, 0 above the upper.
    assert_eq!(smoothstep(6.0, 2.0, 1.0), 1.0);
    assert_eq!(smoothstep(6.0, 2.0, 3.0), 0.843_75);
    assert_eq!(smoothstep(6.0, 2.0, 7.0), 0.0);
    let mut before = 0.0f64;
    for n in 0..=1_000 {
        let x = -1.0 + f64::from(n) * 0.003;
        let (t, now) = (x.clamp(0.0, 1.0), smoothstep(0.0, 1.0, x));
        assert!((now - (3.0 * t * t - 2.0 * t * t * t)).abs() < 1.0e-12);
        assert!(now >= before, "falls at {x}");
        // The curve mirrors about its middle.
        assert!((now + smoothstep(0.0, 1.0, 1.0 - x) - 1.0).abs() < 1.0e-12);
        before = now;
    }
}

/// Edges that are the same number make a step there, never NaN (the
/// formula alone divides 0 by 0): 0 below, 1 from it on, wherever it is.
#[test]
fn smoothstep_with_equal_edges_is_a_step() {
    for edge in [0.0f32, -3.5, 1.0e-30, 7.0e20, f32::MAX] {
        assert_eq!(smoothstep(edge, edge, edge), 1.0);
        assert_eq!(smoothstep(edge, edge, edge.next_down()), 0.0);
        assert_eq!(smoothstep(edge, edge, edge.next_up()), 1.0);
        assert_eq!(smoothstep(edge, edge, f32::NEG_INFINITY), 0.0);
        assert_eq!(smoothstep(edge, edge, f32::INFINITY), 1.0);
    }
    assert_eq!(smoothstep(4.0f64, 4.0, 4.0), 1.0);
    assert_eq!(smoothstep(4.0f64, 4.0, 3.999), 0.0);
    // Edges a hair apart are still a ramp with numbers in it.
    let v = smoothstep(1.0f32, 1.0f32.next_up(), 1.0);
    assert!((0.0..=1.0).contains(&v));
}

/// `lerp` is `a` at 0, `b` at 1, the middle at a half, and goes on in a
/// straight line past both.
#[test]
fn lerp_is_the_straight_line_through_both() {
    assert_eq!(lerp(3.0, 11.0, 0.0), 3.0);
    assert_eq!(lerp(3.0, 11.0, 1.0), 11.0);
    assert_eq!(lerp(3.0, 11.0, 0.5), 7.0);
    assert_eq!(lerp(3.0f32, 11.0, 0.25), 5.0);
    assert_eq!(lerp(3.0f64, 11.0, -1.0), -5.0);
    assert_eq!(lerp(3.0f64, 11.0, 2.0), 19.0);
    assert_eq!(lerp(11.0, 3.0, 0.25), 9.0);
    assert_eq!(lerp(4.0, 4.0, 0.7), 4.0);
}

/// A wrapped angle is the same direction (it differs by whole turns) and
/// lies within half a turn of 0; angles already there are left alone. The
/// shortest turn from one direction to another takes the first to the
/// second, by no more than half a turn, whichever way round is shorter.
#[test]
fn angles_wrap_to_within_half_a_turn() {
    assert_eq!(wrap_angle(0.0), 0.0);
    assert_eq!(wrap_angle(1.0), 1.0);
    assert_eq!(wrap_angle(-3.0f32), -3.0);
    assert!((wrap_angle(TAU + 0.25) - 0.25).abs() < 1.0e-12);
    assert!((wrap_angle(-TAU - 0.25) + 0.25).abs() < 1.0e-12);
    assert!((wrap_angle(PI + 0.5) - (0.5 - PI)).abs() < 1.0e-12);
    assert!((wrap_angle(3.5f32) - (3.5 - std::f32::consts::TAU)).abs() < 1.0e-6);
    for n in -4_000..4_000 {
        let angle = f64::from(n) * 0.0137;
        let wrapped = wrap_angle(angle);
        assert!(
            (-PI..=PI).contains(&wrapped),
            "{angle} wrapped to {wrapped}"
        );
        let turns = (angle - wrapped) / TAU;
        assert!(
            (turns - turns.round()).abs() < 1.0e-9,
            "{angle} moved by {turns} turns"
        );
        let narrow = wrap_angle(angle as f32);
        assert!((-std::f32::consts::PI..=std::f32::consts::PI).contains(&narrow));
        // (The same direction in both widths: half a turn either way is one.)
        assert!(angle_delta(f64::from(narrow), wrapped).abs() < 1.0e-4);

        let to = f64::from(n % 97) * 0.21 - 9.0;
        let turn = angle_delta(angle, to);
        assert!((-PI..=PI).contains(&turn));
        let arrives = (angle + turn - to) / TAU;
        assert!(
            (arrives - arrives.round()).abs() < 1.0e-9,
            "{angle} to {to} by {turn}"
        );
    }
    // Across the seam: from just under half a turn to just over it is a
    // small turn onwards, not nearly a whole turn back.
    assert!((angle_delta(3.0, -3.0) - (TAU - 6.0)).abs() < 1.0e-12);
    assert!((angle_delta(-3.0, 3.0) + (TAU - 6.0)).abs() < 1.0e-12);
    assert!((angle_delta(0.2f32, 0.5) - 0.3).abs() < 1.0e-6);
    assert!((angle_delta(0.5f32, 0.2) + 0.3).abs() < 1.0e-6);
}

/// The sRGB curve at the points its standard gives: black and white stay,
/// the straight toe below 0.04045 is a division by 12.92, middle grey
/// (stored 0.5) is 0.214 of the light, and going there and back returns
/// the colour, for every byte a picture can hold.
#[test]
fn the_srgb_curve_is_the_standards() {
    assert_eq!(srgb_to_linear(0.0), 0.0);
    assert!((srgb_to_linear(1.0) - 1.0).abs() < 1.0e-6);
    assert!((srgb_to_linear(0.5) - 0.214_041_14).abs() < 1.0e-6);
    assert!((srgb_to_linear(0.04) - 0.04 / 12.92).abs() < 1.0e-9);
    assert!((linear_to_srgb(0.002) - 0.002 * 12.92).abs() < 1.0e-9);
    assert!((linear_to_srgb(0.214_041_14) - 0.5).abs() < 1.0e-6);
    assert!((linear_to_srgb(0.18) - 0.461_356).abs() < 1.0e-5);
    let mut before = -1.0f32;
    for byte in 0..=255u8 {
        let stored = f32::from(byte) / 255.0;
        let light = srgb_to_linear(stored);
        assert!(light > before, "the curve falls at byte {byte}");
        before = light;
        assert!(
            light <= stored + 1.0e-6,
            "light is never above the stored number"
        );
        let back = linear_to_srgb(light);
        assert_eq!(
            (back * 255.0).round() as u8,
            byte,
            "byte {byte} came back as {back}"
        );
    }
    // The two pieces meet: no jump where the toe ends.
    let (toe, curve) = (
        srgb_to_linear(0.040_45),
        srgb_to_linear(0.040_45f32.next_up()),
    );
    assert!((curve - toe).abs() < 1.0e-6);
}

/// A colour written 0xRRGGBB is its three bytes, red first; packing them
/// gives the number back; anything above the 24 bits is not colour; and
/// its light is each byte through the sRGB curve.
#[test]
fn a_hex_colour_is_its_three_bytes() {
    assert_eq!(rgb(0xFF8000), [255, 128, 0]);
    assert_eq!(rgb(0x000001), [0, 0, 1]);
    assert_eq!(rgb(0x12_34_56), [0x12, 0x34, 0x56]);
    assert_eq!(rgb(0xAB12_3456), [0x12, 0x34, 0x56]);
    assert_eq!(hex([255, 128, 0]), 0xFF8000);
    for colour in [
        0u32, 0xFFFFFF, 0x010203, 0xC0FFEE, 0x800000, 0x008000, 0x000080,
    ] {
        assert_eq!(hex(rgb(colour)), colour);
    }
    const BYTES: [u8; 3] = rgb(0xC0FFEE);
    assert_eq!(BYTES, [0xC0, 0xFF, 0xEE]);
    assert_eq!(linear(0x000000), [0.0, 0.0, 0.0]);
    let [r, g, b] = linear(0xFF80BC);
    assert!((r - 1.0).abs() < 1.0e-6);
    assert!((g - 0.215_860_5).abs() < 1.0e-6, "{g}");
    assert!((b - srgb_to_linear(188.0 / 255.0)).abs() < 1.0e-7);
}
