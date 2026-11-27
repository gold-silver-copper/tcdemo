//! What the noise promises: one range, heights that are their lattice's
//! values blended, exact slopes, layers that follow the stated rule, fields
//! that tile, and a number at any coordinate. Points and seeds come from
//! the crate's own generator with fixed seeds, so a run is the same every
//! time; what a lattice point holds comes from `cell`, worked out here.

use seed::{Fractal, Noise, Rng, Sloped, cell, cell3, mix, unit};

/// Both kinds of field for a seed.
fn kinds(seed: u64, salt: u64) -> [(&'static str, Noise); 2] {
    [
        ("value", Noise::value(seed, salt)),
        ("gradient", Noise::gradient(seed, salt)),
    ]
}

/// Points of every size: near the origin, across it, and far out.
fn points(count: usize, seed: u64) -> Vec<(f32, f32, f32)> {
    let mut r = Rng::new(seed);
    (0..count)
        .map(|i| {
            let reach = match i % 4 {
                0 => 1.0f32,
                1 => 40.0,
                2 => 3_000.0,
                _ => 1.0e6,
            };
            (
                r.range(-reach, reach),
                r.range(-reach, reach),
                r.range(-reach, reach),
            )
        })
        .collect()
}

/// Coordinates at and past every edge: the whole numbers' ends, the largest
/// numbers, the smallest, both zeros, and what is no number.
const EDGES: [f64; 20] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    0.999_999_999_999_999_9,
    -1.0e-300,
    f64::MIN_POSITIVE,
    2_147_483_648.0,
    -2_147_483_648.5,
    9.223_372_036_854_776e18,
    -9.223_372_036_854_776e18,
    1.0e19,
    -1.0e19,
    3.4e38,
    f64::MAX,
    -f64::MAX,
    f64::NAN,
    f64::INFINITY,
    f64::NEG_INFINITY,
    4.0e9,
];

/// Every noise is inside -1..=1 at every point, the edges of the number
/// range and what is no number included, for any seed, in the plane, in
/// space and in layers: never a panic, never a NaN.
#[test]
fn every_noise_keeps_to_its_range_everywhere() {
    let inside = |v: f32, what: &str| assert!((-1.0..=1.0).contains(&v), "{what} gave {v}");
    let between = |v: f32, what: &str| assert!((0.0..=1.0).contains(&v), "{what} gave {v}");
    for seed in [0u64, 1, 77, u64::MAX] {
        for (name, noise) in kinds(seed, 3) {
            let check = |x: f64, y: f64, z: f64| {
                inside(noise.at(x, z), name);
                inside(noise.at3(x, y, z), name);
                let (v, dx, dz) = noise.sloped(x, z);
                inside(v, name);
                assert!(
                    dx.is_finite() && dz.is_finite(),
                    "{name} slope at ({x}, {z})"
                );
                for octaves in [1u32, 4, 9] {
                    let fractal = Fractal::new(octaves);
                    inside(fractal.fbm(&noise, x, z), "fbm");
                    inside(fractal.eroded(&noise, x, z), "eroded");
                    between(fractal.ridged(&noise, x, z), "ridged");
                    let (v, dx, dz) = fractal.fbm_sloped(&noise, x, z);
                    assert!(v.is_finite() && dx.is_finite() && dz.is_finite());
                }
            };
            for (x, y, z) in points(2_000, seed ^ 0xA1) {
                check(f64::from(x), f64::from(y), f64::from(z));
            }
            for x in EDGES {
                for z in EDGES {
                    check(x, 0.5, z);
                    check(0.5, x, z);
                }
            }
        }
    }
}

/// Any number of layers of any fineness and weight gives a number in
/// range and ends: none is 0, and a count far past what a float can tell
/// apart neither runs for ever nor turns into NaN where the scale or the
/// weight passes the largest float.
#[test]
fn any_number_of_layers_is_a_number_in_range() {
    let shapes = [
        (2.0f32, 0.5f32),
        (2.03, 0.45),
        (1.0, 1.0),
        (0.5, 2.0),
        (1.0e30, 1.0e30),
        (0.0, 0.0),
        (-2.0, -0.5),
        (f32::MAX, f32::MAX),
        (f32::NAN, 0.5),
        (2.0, f32::NAN),
        (f32::INFINITY, f32::INFINITY),
    ];
    for (name, noise) in kinds(5, 0) {
        for (x, z) in [(0.0f32, 0.0f32), (0.37, -12.5), (1.0e6, 3.0)] {
            for (lacunarity, gain) in shapes {
                let none = Fractal {
                    octaves: 0,
                    lacunarity,
                    gain,
                };
                assert_eq!(none.fbm(&noise, x, z), 0.0);
                assert_eq!(none.fbm_sloped(&noise, x, z), (0.0, 0.0, 0.0));
                assert_eq!(none.ridged(&noise, x, z), 0.0);
                assert_eq!(none.eroded(&noise, x, z), 0.0);
                for octaves in [1u32, 2, 24, 31, 32, 33, 64, 200, 10_000, u32::MAX] {
                    let fractal = Fractal {
                        octaves,
                        lacunarity,
                        gain,
                    };
                    let what = format!("{name}: {fractal:?} at ({x}, {z})");
                    let (v, dx, dz) = fractal.fbm_sloped(&noise, x, z);
                    assert!((-1.0..=1.0).contains(&v), "{what}: fbm {v}");
                    assert!(dx.is_finite() && dz.is_finite(), "{what}: slope {dx}, {dz}");
                    let v = fractal.ridged(&noise, x, z);
                    assert!((0.0..=1.0).contains(&v), "{what}: ridged {v}");
                    let v = fractal.eroded(&noise, x, z);
                    assert!((-1.0..=1.0).contains(&v), "{what}: eroded {v}");
                }
            }
            // Layers past what a float can tell apart change nothing.
            let (few, many) = (Fractal::new(30), Fractal::new(4_000));
            let (few, many) = (few.fbm(&noise, x, z), many.fbm(&noise, x, z));
            assert!((few - many).abs() < 1.0e-6, "{few} against {many}");
        }
    }
}

/// The blend from one lattice point to the next and its slope, written out
/// here: `6t^5 - 15t^4 + 10t^3`.
fn fade(t: f64) -> (f64, f64) {
    (
        6.0 * t.powi(5) - 15.0 * t.powi(4) + 10.0 * t.powi(3),
        30.0 * t.powi(4) - 60.0 * t.powi(3) + 30.0 * t.powi(2),
    )
}

/// From `a` to `b` by the share `t`.
fn blend(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// What a lattice point of value noise holds, from `cell`.
fn held(seed: u64, salt: u64, i: i64, j: i64) -> f64 {
    f64::from(2.0 * unit(cell(seed, salt, i, j)) - 1.0)
}

/// Value noise is its lattice blended: at a point, the four numbers
/// `2 * unit(cell(..)) - 1` at the corners of its cell, blended by the
/// faded distance to each; its slope is that blend's slope. Worked out
/// here in `f64` from `cell` alone, in the plane and in space, also far
/// from the origin where the coordinate must be an `f64`.
#[test]
fn value_noise_is_its_cells_blended() {
    let mut r = Rng::new(2_024);
    for round in 0..6_000 {
        let reach = if round % 3 == 0 { 3.0e9f64 } else { 300.0 };
        let mut whole = || (f64::from(r.bipolar()) * reach).floor();
        let (cx, cy, cz) = (whole(), whole(), whole());
        let (tx, ty, tz) = (
            f64::from(r.unit()),
            f64::from(r.unit()),
            f64::from(r.unit()),
        );
        let (x, y, z) = (cx + tx, cy + ty, cz + tz);
        // (The share as the point holds it, after adding it to the corner.)
        let (tx, ty, tz) = (x - cx, y - cy, z - cz);
        let (i, j, k) = (cx as i64, cy as i64, cz as i64);
        let ((ux, dux), (uy, _), (uz, duz)) = (fade(tx), fade(ty), fade(tz));
        let (seed, salt) = (6 + round % 5, round % 3);
        let noise = Noise::value(seed, salt);

        let (a, b) = (held(seed, salt, i, k), held(seed, salt, i + 1, k));
        let (c, d) = (held(seed, salt, i, k + 1), held(seed, salt, i + 1, k + 1));
        let expected = blend(blend(a, b, ux), blend(c, d, ux), uz);
        let (got, dx, dz) = noise.sloped(x, z);
        assert!(
            (f64::from(got) - expected).abs() < 1.0e-5,
            "({x}, {z}): {got}, its cells give {expected}"
        );
        assert_eq!(got, noise.at(x, z));
        let slope_x = dux * blend(b - a, d - c, uz);
        let slope_z = duz * blend(c - a, d - b, ux);
        assert!(
            (f64::from(dx) - slope_x).abs() < 1.0e-4 && (f64::from(dz) - slope_z).abs() < 1.0e-4,
            "({x}, {z}): slope ({dx}, {dz}), its cells give ({slope_x}, {slope_z})"
        );

        let deep = |di: i64, dj: i64, dk: i64| {
            f64::from(2.0 * unit(cell3(seed, salt, i + di, j + dj, k + dk)) - 1.0)
        };
        let level = |dj: i64| {
            blend(
                blend(deep(0, dj, 0), deep(1, dj, 0), ux),
                blend(deep(0, dj, 1), deep(1, dj, 1), ux),
                uz,
            )
        };
        let expected = blend(level(0), level(1), uy);
        let got = noise.at3(x, y, z);
        assert!(
            (f64::from(got) - expected).abs() < 1.0e-5,
            "({x}, {y}, {z}): {got}, its cells give {expected}"
        );
    }
}

/// Gradient noise is 0 at every lattice point and slopes through it in a
/// direction of its own, as steeply everywhere: `sqrt(2)`, the factor that
/// brings the noise to -1..1. The directions of a field's lattice points
/// are spread round the circle: each sixteenth of it gets its share to
/// within a quarter.
#[test]
fn gradient_noise_is_flat_zero_on_its_lattice_and_slopes_every_way() {
    let noise = Noise::gradient(11, 0);
    let mut sixteenths = [0u32; 16];
    let count = 120 * 120;
    for i in -60..60 {
        for j in -60..60 {
            let (v, dx, dz) = noise.sloped(i, j);
            assert_eq!(v, 0.0, "at ({i}, {j})");
            let steep = f64::from(dx).hypot(f64::from(dz));
            assert!(
                (steep - 2.0f64.sqrt()).abs() < 1.0e-5,
                "at ({i}, {j}) the slope is {steep}"
            );
            let turn = f64::from(dz).atan2(f64::from(dx)) / std::f64::consts::TAU + 0.5;
            sixteenths[((turn * 16.0) as usize).min(15)] += 1;
            assert_eq!(noise.at3(i, j, i - j), 0.0);
        }
    }
    for (at, held) in sixteenths.iter().enumerate() {
        assert!(
            held.abs_diff(count / 16) < count / 64,
            "sixteenth {at} of the circle holds {held} of {count} directions"
        );
    }
}

/// The slope a noise gives is the slope it has: the height a small step on
/// is the height here plus the slope times the step, for both kinds and
/// for layers, cell borders included.
#[test]
fn the_slope_is_the_slope_of_the_height() {
    let step = 1.0e-3f64;
    let mut r = Rng::new(404);
    for (name, noise) in kinds(3, 1) {
        let fractal = Fractal {
            octaves: 5,
            lacunarity: 2.03,
            gain: 0.5,
        };
        for round in 0..10_000 {
            // Every fourth point sits right on a cell border.
            let mut at = || {
                let v = f64::from(r.range(-50.0, 50.0));
                if round % 4 == 0 { v.round() - step } else { v }
            };
            let (x, z) = (at(), at());
            let what = format!("{name} at ({x}, {z})");
            measured(&what, &|x, z| noise.sloped(x, z), x, z, 1.0);
            measured(&what, &|x, z| fractal.fbm_sloped(&noise, x, z), x, z, 16.0);
        }
    }
}

/// Checks a field's slope at a point against its heights a step to each
/// side. `finest`: how many times finer than a unit its finest layer is.
fn measured(what: &str, field: &dyn Fn(f64, f64) -> Sloped, x: f64, z: f64, finest: f64) {
    let step = 1.0e-3 / finest;
    let (_, dx, dz) = field(x, z);
    let east = f64::from(field(x + step, z).0) - f64::from(field(x - step, z).0);
    let south = f64::from(field(x, z + step).0) - f64::from(field(x, z - step).0);
    let (east, south) = (east / (2.0 * step), south / (2.0 * step));
    // (An `f32` height is known to 6e-8: over two steps of 1e-3 that is 6e-5
    // of slope, and the curve's bend adds as much; both grow with fineness.)
    let slack = 1.0e-3 * finest;
    assert!(
        (east - f64::from(dx)).abs() < slack && (south - f64::from(dz)).abs() < slack,
        "{what}, {finest} times finer: slope ({dx}, {dz}), measured ({east}, {south})"
    );
    // Smooth: no slope is steeper than a cell's worst.
    assert!(dx.abs() < 6.0 * finest as f32 && dz.abs() < 6.0 * finest as f32);
}

/// The noise is smooth in space too: a small step moves it a little, in
/// every direction, cell borders included.
#[test]
fn a_small_step_in_space_changes_the_noise_a_little() {
    let step = 1.0e-3f64;
    let mut r = Rng::new(405);
    for (name, noise) in kinds(3, 2) {
        for round in 0..10_000 {
            let mut at = || {
                let v = f64::from(r.range(-50.0, 50.0));
                if round % 4 == 0 {
                    v.round() - step / 2.0
                } else {
                    v
                }
            };
            let (x, y, z) = (at(), at(), at());
            for (dx, dy, dz) in [(step, 0.0, 0.0), (0.0, step, 0.0), (0.0, 0.0, step)] {
                let moved = (noise.at3(x + dx, y + dy, z + dz) - noise.at3(x, y, z)).abs();
                assert!(
                    f64::from(moved) < 8.0 * step,
                    "{name} moved {moved} at ({x}, {y}, {z})"
                );
            }
        }
    }
}

/// Mean and the ends of some values.
fn spread(values: impl Iterator<Item = f32>) -> (f32, f32, f32) {
    let (mut sum, mut count) = (0.0f64, 0u32);
    let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
    for v in values {
        sum += f64::from(v);
        count += 1;
        (low, high) = (low.min(v), high.max(v));
    }
    ((sum / f64::from(count)) as f32, low, high)
}

/// Every noise is centred on 0 and uses its range: over a field its values
/// average 0 and reach well towards both ends (ridges: from near 0 to
/// near 1).
#[test]
fn the_noise_is_centred_and_fills_its_range() {
    // (Spread over thousands of cells: points sharing a cell share its mean.)
    let mut r = Rng::new(9);
    let field: Vec<(f32, f32, f32)> = (0..30_000)
        .map(|_| {
            (
                r.range(-3_000.0, 3_000.0),
                r.range(-3_000.0, 3_000.0),
                r.range(-3_000.0, 3_000.0),
            )
        })
        .collect();
    let fractal = Fractal::new(4);
    for (name, noise) in kinds(12, 0) {
        // (Gradient noise reaches its ends only where four directions meet.)
        let far = if name == "value" { 0.9 } else { 0.7 };
        let centred = |what: &str, reach: f32, sample: &dyn Fn(f32, f32, f32) -> f32| {
            let (mean, low, high) = spread(field.iter().map(|(x, y, z)| sample(*x, *y, *z)));
            assert!(mean.abs() < 0.02, "{name} {what} centres on {mean}");
            assert!(
                low < -reach && high > reach,
                "{name} {what} from {low} to {high}"
            );
        };
        centred("at", far, &|x, _, z| noise.at(x, z));
        centred("at3", far - 0.1, &|x, y, z| noise.at3(x, y, z));
        centred("fbm", far - 0.3, &|x, _, z| fractal.fbm(&noise, x, z));
        centred("eroded", 0.3, &|x, _, z| fractal.eroded(&noise, x, z));
        let (_, low, high) = spread(field.iter().map(|(x, _, z)| fractal.ridged(&noise, *x, *z)));
        assert!(
            low < 0.1 && high > 0.8,
            "{name} ridged from {low} to {high}"
        );
    }
}

/// Another seed, another salt and the other kind each give another field
/// (nearly every point differs), and so does a field moved by whole cells
/// (the noise does not repeat from cell to cell).
#[test]
fn a_seed_and_a_salt_are_a_field_of_their_own() {
    let field = points(2_000, 21);
    let differs = |a: f32, b: f32| usize::from((a - b).abs() > 1.0e-4);
    for (name, noise) in kinds(8, 0) {
        let others = match name {
            "value" => [
                Noise::value(9, 0),
                Noise::value(8, 1),
                Noise::gradient(8, 0),
            ],
            _ => [
                Noise::gradient(9, 0),
                Noise::gradient(8, 1),
                Noise::value(8, 0),
            ],
        };
        let (mut other, mut moved, mut near) = (0, 0, 0);
        for (x, y, z) in &field {
            let (x, y, z) = (*x, *y, *z);
            for another in others {
                other += differs(noise.at(x, z), another.at(x, z));
                other += differs(noise.at3(x, y, z), another.at3(x, y, z));
            }
            // (Near enough the origin that a whole cell is a whole number.)
            if x.abs() < 4_000.0 && z.abs() < 4_000.0 {
                near += 2;
                moved += differs(noise.at(x, z), noise.at(x + 16.0, z));
                moved += differs(noise.at3(x, y, z), noise.at3(x, y, z + 16.0));
            }
        }
        assert!(other > 11_700, "{name}: {other} of 12000 values differ");
        assert!(
            moved > near * 19 / 20,
            "{name}: {moved} of {near} differ 16 cells on"
        );
    }
}

/// Layers add up as the docs say. Layer `n` of a noise made with
/// `(seed, salt)` is the noise made with `(mix(seed, salt), n + 1)`, read
/// `lacunarity^n` times finer and shifted by `(unit(k), unit(k << 24))`
/// for `k = mix(mix(seed, salt), n + 1)`, at `gain^n` of the weight; fbm is
/// the sum over the weights' sum, and ridges and erosion follow their
/// rules. Worked out here from the plain noise.
#[test]
fn layers_are_the_plain_noise_shifted_scaled_and_weighted() {
    let mut r = Rng::new(808);
    for round in 0..3_000u64 {
        let (x, z) = (
            f64::from(r.range(-200.0, 200.0)),
            f64::from(r.range(-200.0, 200.0)),
        );
        let (seed, salt) = (40 + round % 3, round % 2);
        let (lacunarity, gain) = if round % 2 == 0 {
            (2.0f32, 0.5f32)
        } else {
            (2.03, 0.45)
        };
        for octaves in [1u32, 2, 3, 5, 8] {
            let fractal = Fractal {
                octaves,
                lacunarity,
                gain,
            };
            for gradient in [false, true] {
                let make = |seed: u64, salt: u64| {
                    if gradient {
                        Noise::gradient(seed, salt)
                    } else {
                        Noise::value(seed, salt)
                    }
                };
                let (mut sum, mut weights) = (0.0f64, 0.0f64);
                let (mut ridges, mut crest) = (0.0f64, 1.0f64);
                let (mut eroded, mut dx, mut dz) = (0.0f64, 0.0f64, 0.0f64);
                for n in 0..octaves {
                    let fine = f64::from(lacunarity).powi(n as i32);
                    let weight = f64::from(gain.powi(n as i32));
                    let k = mix(mix(seed, salt), u64::from(n) + 1);
                    let (v, ddx, ddz) = make(mix(seed, salt), u64::from(n) + 1).sloped(
                        x * fine + f64::from(unit(k)),
                        z * fine + f64::from(unit(k << 24)),
                    );
                    let v = f64::from(v);
                    sum += v * weight;
                    weights += weight;
                    let ridge = (1.0 - v.abs()).powi(2) * crest;
                    crest = (ridge * 1.6).clamp(0.0, 1.0);
                    ridges += ridge * weight;
                    dx += f64::from(ddx);
                    dz += f64::from(ddz);
                    eroded += weight * v / (1.0 + dx * dx + dz * dz);
                }
                let noise = make(seed, salt);
                for (what, got, expected) in [
                    ("fbm", fractal.fbm(&noise, x, z), sum / weights),
                    ("ridged", fractal.ridged(&noise, x, z), ridges / weights),
                    ("eroded", fractal.eroded(&noise, x, z), eroded / weights),
                ] {
                    assert!(
                        (f64::from(got) - expected).abs() < 2.0e-5,
                        "{what}, {fractal:?}, at ({x}, {z}): {got}, the layers give {expected}"
                    );
                }
            }
        }
    }
}

/// Layers do not line up: gradient noise is 0 at every whole-numbered
/// point, and its layers, each finer by a whole number, would all be 0
/// there too if they shared a lattice.
#[test]
fn the_layers_lattices_do_not_line_up() {
    let (noise, fractal) = (Noise::gradient(2, 0), Fractal::new(4));
    let zeros = (-30..30)
        .flat_map(|i| (-30..30).map(move |j| (i, j)))
        .filter(|(i, j)| fractal.fbm(&noise, *i, *j).abs() < 1.0e-3)
        .count();
    assert!(zeros < 40, "{zeros} of 3600 lattice points are 0 in layers");
}

/// A tiling field repeats after its period along each axis, exactly, with
/// no seam (it is as smooth across the edge as anywhere), in the plane, in
/// space and in layers of a whole-numbered fineness; inside one period it
/// does not repeat; and a period of 0 never repeats.
#[test]
fn a_tiling_field_repeats_with_no_seam() {
    let mut r = Rng::new(77);
    for (name, plain) in kinds(31, 4) {
        for period in [1u32, 2, 5, 16] {
            let (noise, p) = (plain.tiling(period), f64::from(period));
            let fractal = Fractal {
                octaves: 4,
                lacunarity: 3.0,
                gain: 0.5,
            };
            let mut same = 0;
            for _ in 0..2_000 {
                let mut at = || f64::from(r.range(-40.0, 40.0));
                let (x, y, z) = (at(), at(), at());
                for (sx, sy, sz) in [
                    (1.0, 0.0, 0.0),
                    (0.0, 1.0, 0.0),
                    (0.0, 0.0, -1.0),
                    (-3.0, 2.0, 5.0),
                ] {
                    // (Halves and quarters, so the moved point is exact.)
                    let (x, y, z) = (
                        (x * 4.0).round() / 4.0,
                        (y * 4.0).round() / 4.0,
                        (z * 4.0).round() / 4.0,
                    );
                    let (mx, my, mz) = (x + sx * p, y + sy * p, z + sz * p);
                    assert_eq!(
                        noise.sloped(x, z),
                        noise.sloped(mx, mz),
                        "{name}, period {period}"
                    );
                    assert_eq!(
                        noise.at3(x, y, z),
                        noise.at3(mx, my, mz),
                        "{name}, period {period}"
                    );
                    assert_eq!(
                        fractal.fbm_sloped(&noise, x, z),
                        fractal.fbm_sloped(&noise, mx, mz),
                        "{name}, period {period}, in layers"
                    );
                }
                same += usize::from(plain.at(x, z) == plain.at(x + p, z));
                // Across the seam as anywhere: a small step, a small change.
                let edge = (x / p).round() * p;
                let across = (noise.at(edge + 1.0e-3, z) - noise.at(edge - 1.0e-3, z)).abs();
                assert!(
                    across < 0.012,
                    "{name}, period {period}: {across} across the seam"
                );
            }
            assert!(
                same < 100,
                "{name}: a field of no period repeated {same} times"
            );
        }
        // Inside its period a tiling field is a field like any other.
        let noise = plain.tiling(16);
        let (_, low, high) =
            spread((0..4_000).map(|_| noise.at(r.range(0.0, 16.0), r.range(0.0, 16.0))));
        assert!(low < -0.6 && high > 0.6, "{name}: from {low} to {high}");
        assert_eq!(plain.tiling(0), plain);
    }
}

/// A coordinate may be an `f32` or an `f64`: the same point gives the same
/// height either way. Far from the origin, where an `f32` holds no more
/// than whole numbers, an `f64` still has the detail: the field goes on
/// smoothly there instead of standing still.
#[test]
fn coordinates_come_in_both_widths() {
    let mut r = Rng::new(15);
    for (name, noise) in kinds(4, 0) {
        let fractal = Fractal::new(3);
        for _ in 0..2_000 {
            let (x, y, z) = (
                r.range(-900.0, 900.0),
                r.range(-900.0, 900.0),
                r.range(-900.0, 900.0),
            );
            let (wx, wy, wz) = (f64::from(x), f64::from(y), f64::from(z));
            assert_eq!(noise.at(x, z), noise.at(wx, wz));
            assert_eq!(noise.sloped(x, z), noise.sloped(wx, wz));
            assert_eq!(noise.at3(x, y, z), noise.at3(wx, wy, wz));
            assert_eq!(fractal.fbm(&noise, x, z), fractal.fbm(&noise, wx, wz));
            assert_eq!(fractal.ridged(&noise, x, z), fractal.ridged(&noise, wx, wz));
            assert_eq!(fractal.eroded(&noise, x, z), fractal.eroded(&noise, wx, wz));
        }
        // A hundred million units out: steps of a hundredth still move the
        // height, each a little.
        let far = 1.0e8f64 + f64::from(r.unit());
        let heights: Vec<f32> = (0..100)
            .map(|n| noise.at(far + f64::from(n) * 0.01, 0.3))
            .collect();
        let mut distinct = heights.clone();
        distinct.sort_by(f32::total_cmp);
        distinct.dedup();
        assert!(
            distinct.len() > 90,
            "{name}: {} heights in 100 steps",
            distinct.len()
        );
        for pair in heights.windows(2) {
            assert!(
                (pair[0] - pair[1]).abs() < 0.06,
                "{name}: a jump from {} to {}",
                pair[0],
                pair[1]
            );
        }
    }
}

/// A coordinate just under 0, nearer than a float step at 1, is in the cell
/// at 0 (it is 0 to every float the blend can hold), not at the far end of
/// the cell before: the field there is the field at 0, slope included, in
/// the plane and in space.
#[test]
fn a_coordinate_just_under_zero_is_at_zero() {
    for (name, noise) in kinds(17, 2) {
        for tiny in [-1.0e-20f64, -1.0e-300, -f64::MIN_POSITIVE, -1.0e-17] {
            for z in [0.25f64, -3.5, 7.0] {
                assert_eq!(
                    noise.sloped(tiny, z),
                    noise.sloped(0.0, z),
                    "{name} at x {tiny}"
                );
                assert_eq!(
                    noise.sloped(z, tiny),
                    noise.sloped(z, 0.0),
                    "{name} at z {tiny}"
                );
                assert_eq!(
                    noise.at3(tiny, z, z),
                    noise.at3(0.0, z, z),
                    "{name} in space, x {tiny}"
                );
                assert_eq!(
                    noise.at3(z, tiny, z),
                    noise.at3(z, 0.0, z),
                    "{name} in space, y {tiny}"
                );
            }
        }
    }
}
