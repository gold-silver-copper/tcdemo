//! Panning.

use std::f32::consts::FRAC_PI_4;

/// Equal-power pan: `pan` -1 (left) .. 1 (right) to (left, right) gains whose
/// squares sum to 1, so a sound keeps its loudness as it moves.
pub fn equal_power(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
    (a.cos(), a.sin())
}
