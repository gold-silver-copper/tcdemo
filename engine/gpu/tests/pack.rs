//! Numbers packed small for the GPU, against bit patterns written out by
//! hand from the IEEE 754 half format (1 sign, 5 exponent, 10 mantissa
//! bits) and the snorm byte's rule (x 127, rounded).
#![allow(clippy::unwrap_used, clippy::panic)]

use gpu::pack::{HALF_MAX, half, snorm8, unhalf, unsnorm8};

/// Numbers a half holds exactly come out as their own bits.
#[test]
fn exact_numbers_are_their_own_halves() {
    for (v, bits) in [
        (0.0, 0x0000),
        (-0.0, 0x8000),
        (1.0, 0x3C00),
        (-2.0, 0xC000),
        (0.5, 0x3800),
        (1024.0, 0x6400),
        (65504.0, 0x7BFF),
        (6.103_515_6e-5, 0x0400), // the smallest normal, 2^-14
        (5.960_464_5e-8, 0x0001), // the smallest of all, 2^-24
    ] {
        assert_eq!(half(v), bits, "{v}");
        assert_eq!(unhalf(bits), v, "{bits:#06x}");
    }
}

/// A finite number too big for a half is the largest finite half, never
/// infinity: 70000 and a million both, either sign; 65519 still rounds
/// down to it. The infinities stay infinite and NaN NaN.
#[test]
fn too_big_is_the_largest_finite_half_not_infinity() {
    assert_eq!(half(70000.0), 0x7BFF);
    assert_eq!(unhalf(half(70000.0)), HALF_MAX);
    assert_eq!(half(-1e6), 0xFBFF);
    assert_eq!(half(65519.0), 0x7BFF);
    assert_eq!(half(f32::MAX), 0x7BFF);
    assert_eq!(half(f32::INFINITY), 0x7C00);
    assert_eq!(half(f32::NEG_INFINITY), 0xFC00);
    assert!(unhalf(half(f32::NAN)).is_nan());
}

/// Rounding is to the nearest half, ties to even: 0.1 is 0x2E66 (the
/// nearest, as tables give it); 1 + 2^-11 lies half way between 1 and the
/// next half up and goes to 1 (even); 1 + 3 x 2^-11 goes up to 0x3C02;
/// under half the smallest half is zero, just over it the smallest.
#[test]
fn halves_round_to_the_nearest_ties_to_even() {
    assert_eq!(half(0.1), 0x2E66);
    assert_eq!(half(1.0 + 2f32.powi(-11)), 0x3C00);
    assert_eq!(half(1.0 + 3.0 * 2f32.powi(-11)), 0x3C02);
    assert_eq!(half(2f32.powi(-25)), 0x0000);
    assert_eq!(half(2f32.powi(-25) * 1.01), 0x0001);
    assert_eq!(half(-(2f32.powi(-30))), 0x8000);
}

/// Every half that is a number comes back as itself through `unhalf`
/// and `half`.
#[test]
fn every_half_comes_back_as_itself() {
    for bits in 0..=u16::MAX {
        if bits & 0x7C00 == 0x7C00 && bits & 0x3FF != 0 {
            continue; // NaN
        }
        assert_eq!(half(unhalf(bits)), bits, "{bits:#06x}");
    }
}

/// A snorm byte is the number times 127, rounded, held in -1..1; NaN is 0.
#[test]
fn snorm_bytes_are_the_number_times_127() {
    for (v, b) in [
        (0.0, 0),
        (1.0, 127),
        (-1.0, -127),
        (0.5, 64),
        (-0.5, -64),
        (0.003, 0),
        (0.004, 1),
        (7.0, 127),
        (-7.0, -127),
        (f32::NAN, 0),
    ] {
        assert_eq!(snorm8(v), b, "{v}");
    }
    assert_eq!(unsnorm8(127), 1.0);
    assert_eq!(unsnorm8(-128), -1.0);
    assert_eq!(unsnorm8(0), 0.0);
}
