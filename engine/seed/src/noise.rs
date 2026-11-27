//! Smooth noise for terrain, textures and wind: one family with one
//! convention. Every noise here is in `-1.0..=1.0` and centred on 0, takes a
//! `u64` seed and a salt (as [`cell`](crate::cell) does), has features about
//! one unit across, and takes its coordinates as `f32` or `f64` (far from
//! the origin an `f64` keeps the detail an `f32` has lost).
//!
//! The same numbers on every machine: lattice values come from whole-number
//! hashes, and the blending uses only `+ - * /` and casts, which every
//! machine rounds the same way.

use crate::{mix, rng::column, unit};

/// What stands at each lattice point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Value,
    Gradient,
}

/// One field of smooth noise: `Noise::value(seed, salt)` or
/// `Noise::gradient(seed, salt)`, then [`at`](Noise::at) for its height at
/// a point, [`sloped`](Noise::sloped) for the height with its slope, and
/// [`Fractal`] for layers of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Noise {
    key: u64,
    kind: Kind,
    /// Cells after which the field repeats; 0 for never.
    period: i64,
}

/// A height with its slope: `(height, d/dx, d/dz)`.
pub type Sloped = (f32, f32, f32);

impl Noise {
    /// Value noise: each lattice point `(i, j)` holds the number
    /// `2 * unit(cell(seed, salt, i, j)) - 1`, and the field blends the
    /// four round a point. The cheapest; it reaches its whole range.
    #[inline]
    pub fn value(seed: u64, salt: u64) -> Noise {
        let (key, kind, period) = (mix(seed, salt), Kind::Value, 0);
        Noise { key, kind, period }
    }

    /// Gradient noise (Perlin's): each lattice point holds a direction, the
    /// field is 0 at every lattice point and slopes that way through it.
    /// No flat spots on the lattice, so the grid shows less: for terrain.
    #[inline]
    pub fn gradient(seed: u64, salt: u64) -> Noise {
        let (key, kind, period) = (mix(seed, salt), Kind::Gradient, 0);
        Noise { key, kind, period }
    }

    /// The same kind of field, repeating every `period` units along each
    /// axis with no seam (a texture that tiles, a sky that wraps). 0 never
    /// repeats.
    #[inline]
    pub fn tiling(self, period: u32) -> Noise {
        let period = i64::from(period);
        Noise { period, ..self }
    }

    /// The field at a point, in `-1.0..=1.0`.
    #[inline]
    pub fn at(&self, x: impl Into<f64>, z: impl Into<f64>) -> f32 {
        self.sloped(x, z).0
    }

    /// The field at a point with its slope there: the slope is exact (worked
    /// out with the height, not by sampling again), and continuous.
    #[inline]
    pub fn sloped(&self, x: impl Into<f64>, z: impl Into<f64>) -> Sloped {
        self.layer(self.key, self.period, x.into(), z.into())
    }

    /// The field in space at a point (or in the plane at a time), in
    /// `-1.0..=1.0`: the same kind of noise on a lattice in space, whose
    /// points are [`cell3`](crate::cell3)'s.
    #[inline]
    pub fn at3(&self, x: impl Into<f64>, y: impl Into<f64>, z: impl Into<f64>) -> f32 {
        let ((i, tx), (j, ty), (k, tz)) = (split(x.into()), split(y.into()), split(z.into()));
        let (sx, sy, sz) = (fade(tx).0, fade(ty).0, fade(tz).0);
        let (tx, ty, tz) = (tx as f32, ty as f32, tz as f32);
        let pair = |i: i64| {
            [
                wrapped(i, self.period),
                wrapped(i.wrapping_add(1), self.period),
            ]
        };
        let (i, j, k) = (pair(i), pair(j), pair(k));
        // A corner's height at the point: `dx`, `dy`, `dz` from the corner.
        let corner = |key: u64, k: i64, dx: f32, dy: f32, dz: f32| {
            let hash = mix(key, k as u64);
            match self.kind {
                Kind::Value => signed(hash),
                Kind::Gradient => {
                    let (gx, gy, gz) = toward3(hash);
                    REACH3 * (gx * dx + gy * dy + gz * dz)
                }
            }
        };
        // (One hash step per column, one per column and level, one per corner.)
        let (west, east) = (column(self.key, i[0]), column(self.key, i[1]));
        let row = |column: u64, j: i64, dx: f32, dy: f32| {
            let key = mix(column, j as u64);
            let (near, far) = (
                corner(key, k[0], dx, dy, tz),
                corner(key, k[1], dx, dy, tz - 1.0),
            );
            lerp(near, far, sz)
        };
        let level = |j: i64, dy: f32| lerp(row(west, j, tx, dy), row(east, j, tx - 1.0, dy), sx);
        lerp(level(j[0], ty), level(j[1], ty - 1.0), sy)
    }

    /// One layer: the field of `key`, repeating after `period` cells.
    #[inline]
    fn layer(&self, key: u64, period: i64, x: f64, z: f64) -> Sloped {
        let ((i, tx), (j, tz)) = (split(x), split(z));
        let pair = |i: i64| [wrapped(i, period), wrapped(i.wrapping_add(1), period)];
        let (i, j) = (pair(i), pair(j));
        let (west, east) = (column(key, i[0]), column(key, i[1]));
        // The four corners' hashes: a west-north, b east-north, c west-south, d east-south.
        let (a, b, c, d) = (
            mix(west, j[0] as u64),
            mix(east, j[0] as u64),
            mix(west, j[1] as u64),
            mix(east, j[1] as u64),
        );
        let ((ux, dux), (uz, duz)) = (fade(tx), fade(tz));
        let (tx, tz) = (tx as f32, tz as f32);
        match self.kind {
            Kind::Value => {
                let (a, b, c, d) = (signed(a), signed(b), signed(c), signed(d));
                let k = a - b - c + d;
                (
                    a + (b - a) * ux + (c - a) * uz + k * ux * uz,
                    dux * ((b - a) + k * uz),
                    duz * ((c - a) + k * ux),
                )
            }
            Kind::Gradient => {
                let (ga, gb, gc, gd) = (toward(a), toward(b), toward(c), toward(d));
                // Each corner's ramp at the point.
                let va = ga.0 * tx + ga.1 * tz;
                let vb = gb.0 * (tx - 1.0) + gb.1 * tz;
                let vc = gc.0 * tx + gc.1 * (tz - 1.0);
                let vd = gd.0 * (tx - 1.0) + gd.1 * (tz - 1.0);
                let (k1, k2, k3) = (vb - va, vc - va, va - vb - vc + vd);
                let slope = |a: f32, b: f32, c: f32, d: f32| {
                    a + ux * (b - a) + uz * (c - a) + ux * uz * (a - b - c + d)
                };
                (
                    REACH * (va + ux * k1 + uz * k2 + ux * uz * k3),
                    REACH * (slope(ga.0, gb.0, gc.0, gd.0) + dux * (k1 + uz * k3)),
                    REACH * (slope(ga.1, gb.1, gc.1, gd.1) + duz * (k2 + ux * k3)),
                )
            }
        }
    }
}

/// Gradient noise of unit directions reaches `sqrt(1/2)` at most (in the
/// middle of a cell whose four directions all point at it): times this, 1.
const REACH: f32 = std::f32::consts::SQRT_2;

/// A coordinate as its cell and how far into the cell it is, `0.0..1.0`.
/// Past the whole numbers' range every point is in the last cell, and what
/// is no number is at the start of cell 0.
#[inline]
fn split(x: f64) -> (i64, f64) {
    // (The whole number at or below `x` by a cast and a compare: `floor`
    // is a call into the maths library where the processor has no rounding
    // instruction, and this runs for every sample.)
    let toward_zero = x as i64;
    let cell = toward_zero.wrapping_sub(i64::from(toward_zero as f64 > x));
    let into = x - cell as f64;
    if (0.0..1.0).contains(&into) {
        (cell, into)
    } else if into >= 1.0 && into.is_finite() {
        // Just under a whole number, nearer than a float step: the way into
        // the cell rounds up to all of it, and the point is the next one's start.
        (cell.wrapping_add(1), 0.0)
    } else {
        (cell, 0.0)
    }
}

/// A cell index on a field that repeats after `period` cells (0: never).
/// The cell after the last whole number is the first one: never a panic.
#[inline]
fn wrapped(i: i64, period: i64) -> i64 {
    if period > 0 { i.rem_euclid(period) } else { i }
}

/// The blend from one lattice point to the next, `0.0..=1.0`, and its slope:
/// flat at both ends in slope and in curvature (the quintic
/// `6t^5 - 15t^4 + 10t^3`), so heights and slopes are continuous across
/// cells. Worked out in `f64`: near the far end the sum cancels, and an
/// `f32` would leave a millionth of ripple in every height.
#[inline]
fn fade(t: f64) -> (f32, f32) {
    (
        (t * t * t * (t * (t * 6.0 - 15.0) + 10.0)) as f32,
        (30.0 * t * t * (t * (t - 2.0) + 1.0)) as f32,
    )
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A hash as a lattice value in `-1.0..1.0`.
#[inline]
fn signed(hash: u64) -> f32 {
    2.0 * unit(hash) - 1.0
}

/// A hash as a direction of length 1, spread evenly round the circle to
/// within a sixth, with no sine or cosine (so the same on every machine):
/// an angle inside the first eighth of the circle from the half-angle
/// formulas (`t` is its half's tangent), and three more bits to mirror it
/// into the other seven.
#[inline]
fn toward(hash: u64) -> (f32, f32) {
    /// The tangent of a sixteenth of a turn.
    const EIGHTH: f32 = std::f32::consts::SQRT_2 - 1.0;
    let t = unit(hash) * EIGHTH;
    let (across, along) = ((1.0 - t * t) / (1.0 + t * t), 2.0 * t / (1.0 + t * t));
    let (x, z) = if hash & 1 == 0 {
        (across, along)
    } else {
        (along, across)
    };
    (
        if hash & 2 == 0 { x } else { -x },
        if hash & 4 == 0 { z } else { -z },
    )
}

/// Gradient noise in space reaches `sqrt(3/4)` at most; times this, 1.
const REACH3: f32 = 1.154_700_5;

/// A hash as one of twelve directions of length 1 in space: toward the
/// middles of a cube's edges (Perlin's set), each as likely as the others.
#[inline]
fn toward3(hash: u64) -> (f32, f32, f32) {
    const S: f32 = std::f32::consts::FRAC_1_SQRT_2;
    match ((hash >> 32) * 12) >> 32 {
        0 => (S, S, 0.0),
        1 => (-S, S, 0.0),
        2 => (S, -S, 0.0),
        3 => (-S, -S, 0.0),
        4 => (S, 0.0, S),
        5 => (-S, 0.0, S),
        6 => (S, 0.0, -S),
        7 => (-S, 0.0, -S),
        8 => (0.0, S, S),
        9 => (0.0, -S, S),
        10 => (0.0, S, -S),
        _ => (0.0, -S, -S),
    }
}

/// The most layers a [`Fractal`] adds: past this many a float cannot tell
/// them from none.
const MOST_OCTAVES: u32 = 32;

/// Layers of a [`Noise`] added up: `octaves` of them, each `lacunarity`
/// times finer than the one before and `gain` times its weight. The usual
/// `Fractal::new(octaves)` doubles the detail at half the weight.
///
/// Every layer is a field of its own and is shifted by its own part of a
/// cell, so the layers' lattices do not line up anywhere: layer `n` (from
/// 0) of a noise made with `(seed, salt)` is the noise made with
/// `(mix(seed, salt), n + 1)`, read at the scaled point plus
/// `(unit(k), unit(k << 24))` where `k = mix(mix(seed, salt), n + 1)`.
/// No more than 32 layers are added, and none whose coordinates or weight
/// are past the largest float: any number of octaves gives a number.
///
/// A [`tiling`](Noise::tiling) noise still tiles in layers when
/// `lacunarity` is a whole number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fractal {
    pub octaves: u32,
    pub lacunarity: f32,
    pub gain: f32,
}

impl Fractal {
    /// `octaves` layers, each twice as fine at half the weight.
    pub const fn new(octaves: u32) -> Fractal {
        let (lacunarity, gain) = (2.0, 0.5);
        Fractal {
            octaves,
            lacunarity,
            gain,
        }
    }

    /// The layers of this fractal as `(layer's sloped height in its own
    /// frame, how fine it is, its weight)`.
    #[inline]
    fn layers(&self, noise: &Noise, x: f64, z: f64) -> impl Iterator<Item = (Sloped, f32, f32)> {
        let lacunarity = f64::from(self.lacunarity);
        let mut state = (1.0f64, 1.0f32);
        (0..self.octaves.min(MOST_OCTAVES)).map_while(move |octave| {
            let (fine, weight) = state;
            let (at_x, at_z) = (x * fine, z * fine);
            // (A field that never repeats has no period to scale.)
            let period = match noise.period {
                0 => 0,
                period => (period as f64 * fine).round() as i64,
            };
            // (The slope of a layer is its fineness times its weight.)
            if !(at_x.is_finite() && at_z.is_finite() && (fine as f32 * weight).is_finite()) {
                return None;
            }
            state = (fine * lacunarity, weight * self.gain);
            // The layer's own field and its own shift, from one hash.
            let key = mix(noise.key, u64::from(octave) + 1);
            let (shift_x, shift_z) = (unit(key), unit(key << 24));
            let layer = noise.layer(
                key,
                period,
                at_x + f64::from(shift_x),
                at_z + f64::from(shift_z),
            );
            Some((layer, fine as f32, weight))
        })
    }

    /// The layers added up, in `-1.0..=1.0` (the sum over the weights' sum).
    /// 0 with no octaves.
    #[inline]
    pub fn fbm(&self, noise: &Noise, x: impl Into<f64>, z: impl Into<f64>) -> f32 {
        self.fbm_sloped(noise, x, z).0
    }

    /// [`fbm`](Fractal::fbm) with its exact slope.
    #[inline]
    pub fn fbm_sloped(&self, noise: &Noise, x: impl Into<f64>, z: impl Into<f64>) -> Sloped {
        let (mut sum, mut total) = ((0.0f32, 0.0f32, 0.0f32), 0.0f32);
        for ((v, dx, dz), fine, weight) in self.layers(noise, x.into(), z.into()) {
            sum = (
                sum.0 + v * weight,
                sum.1 + dx * fine * weight,
                sum.2 + dz * fine * weight,
            );
            total += weight.abs();
        }
        let sloped = (sum.0 / total, sum.1 / total, sum.2 / total);
        if sloped.0.is_finite() && sloped.1.is_finite() && sloped.2.is_finite() {
            sloped
        } else {
            (0.0, 0.0, 0.0)
        }
    }

    /// Ridges, in `0.0..=1.0`: sharp crests at 1 where a layer crosses 0,
    /// troughs near 0, and finer layers only on the crests of the coarser
    /// ones (arêtes rising out of smooth valleys).
    #[inline]
    pub fn ridged(&self, noise: &Noise, x: impl Into<f64>, z: impl Into<f64>) -> f32 {
        let (mut sum, mut total, mut crest) = (0.0f32, 0.0f32, 1.0f32);
        for ((v, ..), _, weight) in self.layers(noise, x.into(), z.into()) {
            let ridge = (1.0 - v.abs()) * (1.0 - v.abs()) * crest;
            crest = (ridge * 1.6).clamp(0.0, 1.0);
            sum += ridge * weight.abs();
            total += weight.abs();
        }
        if total > 0.0 && total.is_finite() {
            sum / total
        } else {
            0.0
        }
    }

    /// Layers that fade where the coarser ones are steep, in `-1.0..=1.0`:
    /// smooth valley floors and summits, sharp eroded-looking slopes
    /// between (after Quilez).
    #[inline]
    pub fn eroded(&self, noise: &Noise, x: impl Into<f64>, z: impl Into<f64>) -> f32 {
        let (mut sum, mut total, mut dx, mut dz) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for ((v, ddx, ddz), _, weight) in self.layers(noise, x.into(), z.into()) {
            // (Each layer's slope in its own frame: every layer counts alike.)
            dx += ddx;
            dz += ddz;
            sum += weight * v / (1.0 + dx * dx + dz * dz);
            total += weight.abs();
        }
        if total > 0.0 && total.is_finite() {
            sum / total
        } else {
            0.0
        }
    }
}
