//! Numbers packed small for the GPU: half floats (`f16`, a vertex's or a
//! texel's `Float16`) and signed normalized bytes (`Snorm8`, a normal's
//! three bytes). One way to pack each, rounding to the nearest and never
//! making a value the packing cannot hold: a finite number too big for a
//! half is the largest finite half, not infinity.

/// The largest finite half float, 65504.
pub const HALF_MAX: f32 = 65504.0;

/// `v` as a half float's bits, rounded to the nearest (ties to even). A
/// finite number beyond [`HALF_MAX`] is ±[`HALF_MAX`]; the infinities stay
/// infinite and NaN stays NaN; numbers under the smallest half come out
/// as halves below the normal range or as zero, signed.
pub fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    if v.is_nan() {
        return sign | 0x7E00;
    }
    if v.is_infinite() {
        return sign | 0x7C00;
    }
    // Past the half-way point to the next step after 65504 it would round
    // to infinity: held at the largest finite half instead.
    if v.abs() >= 65520.0 {
        return sign | 0x7BFF;
    }
    let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
    let mant = bits & 0x7F_FFFF;
    if exp <= 0 {
        // Below the normal range: the leading 1 joins the mantissa, shifted
        // down; nothing is left past 11 more places.
        if exp < -10 {
            return sign;
        }
        let m = mant | 0x80_0000;
        let shift = (14 - exp) as u32;
        return sign | round(m, shift) as u16;
    }
    // Normal: the exponent and the top ten bits of the mantissa, rounded on
    // the thirteen below (a carry into the exponent is the right number).
    let packed = ((exp as u32) << 10) | (mant >> 13);
    let rest = mant & 0x1FFF;
    let up = rest > 0x1000 || (rest == 0x1000 && packed & 1 == 1);
    sign | (packed + u32::from(up)) as u16
}

/// `m >> shift`, rounded to the nearest, ties to even.
fn round(m: u32, shift: u32) -> u32 {
    let kept = m >> shift;
    let rest = m & ((1 << shift) - 1);
    let half_way = 1 << (shift - 1);
    let up = rest > half_way || (rest == half_way && kept & 1 == 1);
    kept + u32::from(up)
}

/// A half float's bits as the number they are.
pub fn unhalf(h: u16) -> f32 {
    let sign = if h & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exp = i32::from((h >> 10) & 0x1F);
    let mant = f32::from(h & 0x3FF);
    sign * match exp {
        0 => mant * (2f32).powi(-24),
        31 if mant == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        e => (1.0 + mant / 1024.0) * (2f32).powi(e - 15),
    }
}

/// `v` (-1 to 1) as a signed normalized byte, rounded to the nearest:
/// held in -1..1, NaN as 0.
pub fn snorm8(v: f32) -> i8 {
    if v.is_nan() {
        return 0;
    }
    (v.clamp(-1.0, 1.0) * 127.0).round() as i8
}

/// A signed normalized byte as the number it stands for (-1 to 1; -128
/// is -1 too, as the GPU reads it).
pub fn unsnorm8(b: i8) -> f32 {
    (f32::from(b) / 127.0).max(-1.0)
}
