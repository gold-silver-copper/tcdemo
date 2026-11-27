//! Waveshapers: soft clipping and folding.

/// A cheap tanh, for saturation: odd, smooth, near unity for small inputs,
/// reaching ±1 at ±3 and flat beyond.
pub fn soft(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

/// A wavefolder: past ±1 the signal folds back instead of clipping, so
/// driving it harder adds ever brighter harmonics. Output stays in -1..1.
pub fn fold(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    // A triangle wave of x with period 4: identity on -1..1.
    let t = (x + 1.0).rem_euclid(4.0);
    if t < 2.0 { t - 1.0 } else { 3.0 - t }
}

/// A soft limiter curve that is exactly linear below `knee` (0..1) and
/// bends smoothly to approach ±1 above it, so quiet material passes
/// untouched (unlike [`soft`], which bends from zero).
pub fn soft_knee(x: f32, knee: f32) -> f32 {
    let k = knee.clamp(0.0, 0.999);
    let a = x.abs();
    if a <= k || !a.is_finite() {
        return if a.is_finite() { x } else { 0.0 };
    }
    // Above the knee: an exponential approach to 1 with matching slope.
    let room = 1.0 - k;
    let y = k + room * (1.0 - (-(a - k) / room).exp());
    y.copysign(x)
}
