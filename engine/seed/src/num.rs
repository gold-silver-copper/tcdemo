//! The small numbers every game writes again: easing between two edges,
//! blending, angles kept in range, the sRGB curve, colours as `0xRRGGBB`.
//! The easing, blending and angle functions take `f32` or `f64`.

use std::ops::{Add, Div, Mul, Sub};

/// A float: `f32` or `f64`.
pub trait Real:
    Copy
    + PartialOrd
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
{
    const ZERO: Self;
    const ONE: Self;
    const TWO: Self;
    const THREE: Self;
    /// Half a turn in radians.
    const PI: Self;
    /// What is left of `self` after whole `turn`s are taken off, `0..turn`.
    fn rem_euclid(self, turn: Self) -> Self;
}

macro_rules! real {
    ($float:ident) => {
        impl Real for $float {
            const ZERO: Self = 0.0;
            const ONE: Self = 1.0;
            const TWO: Self = 2.0;
            const THREE: Self = 3.0;
            const PI: Self = std::$float::consts::PI;
            #[inline]
            fn rem_euclid(self, turn: Self) -> Self {
                $float::rem_euclid(self, turn)
            }
        }
    };
}
real!(f32);
real!(f64);

/// 0 up to `edge0`, 1 from `edge1` on, and an S-curve between that leaves
/// and arrives with no slope (`3t^2 - 2t^3`). The edges may be given
/// downwards (1 up to `edge1`, 0 from `edge0`), and edges that are the
/// same number make a step at it: 0 below, 1 from it on, never NaN.
#[inline]
pub fn smoothstep<T: Real>(edge0: T, edge1: T, x: T) -> T {
    if edge0 == edge1 {
        return if x < edge0 { T::ZERO } else { T::ONE };
    }
    let t = (x - edge0) / (edge1 - edge0);
    let t = if t < T::ZERO {
        T::ZERO
    } else if t > T::ONE {
        T::ONE
    } else {
        t
    };
    t * t * (T::THREE - T::TWO * t)
}

/// From `a` at `t = 0` to `b` at `t = 1`, and on past both.
#[inline]
pub fn lerp<T: Real>(a: T, b: T, t: T) -> T {
    a + (b - a) * t
}

/// The same direction as `angle` (radians), within half a turn of 0:
/// `-PI..=PI`.
#[inline]
pub fn wrap_angle<T: Real>(angle: T) -> T {
    (angle + T::PI).rem_euclid(T::TWO * T::PI) - T::PI
}

/// The shortest turn that takes the direction `from` to the direction `to`
/// (radians), `-PI..=PI`: positive the way angles grow.
#[inline]
pub fn angle_delta<T: Real>(from: T, to: T) -> T {
    wrap_angle(to - from)
}

/// A colour channel as stored (sRGB, `0.0..=1.0`) to the light it stands
/// for (linear): the exact curve, not the 2.2 power near it.
#[inline]
pub fn srgb_to_linear(stored: f32) -> f32 {
    if stored <= 0.040_45 {
        stored / 12.92
    } else {
        ((stored + 0.055) / 1.055).powf(2.4)
    }
}

/// Light (linear, `0.0..=1.0`) to the colour channel that stores it (sRGB):
/// [`srgb_to_linear`] backwards.
#[inline]
pub fn linear_to_srgb(light: f32) -> f32 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

/// A colour written `0xRRGGBB` as its red, green and blue bytes.
#[inline]
pub const fn rgb(hex: u32) -> [u8; 3] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
}

/// Red, green and blue bytes as one `0xRRGGBB`.
#[inline]
pub const fn hex(rgb: [u8; 3]) -> u32 {
    let [r, g, b] = rgb;
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

/// A colour written `0xRRGGBB` (sRGB, as a paint program shows it) as the
/// light a renderer adds up: linear red, green and blue.
#[inline]
pub fn linear(hex: u32) -> [f32; 3] {
    rgb(hex).map(|byte| srgb_to_linear(f32::from(byte) / 255.0))
}
