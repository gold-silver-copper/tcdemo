//! What the small draws and the noise cost, in nanoseconds each: run it
//! once in each profile and paste the numbers where a change to this crate
//! is proposed. Never part of a test: a time is a measurement, not a rule.
//! The last line is a digest of every kind of draw: the same on every
//! machine (run it on two to see that a seed's worlds are the same on both).
//!
//!   cargo run -p seed --example cost
//!   cargo run -p seed --example cost --release

use seed::{Fractal, Noise, Rng, cell, mix, unit};
use std::hint::black_box;
use std::time::Instant;

/// Nanoseconds per call of `f`, the best of five rounds of `count` calls.
fn cost(count: u32, mut f: impl FnMut(u32) -> f32) -> f64 {
    (0..5)
        .map(|_| {
            let (start, mut sum) = (Instant::now(), 0.0f32);
            for n in 0..count {
                sum += f(black_box(n));
            }
            black_box(sum);
            start.elapsed().as_secs_f64() * 1.0e9 / f64::from(count)
        })
        .fold(f64::INFINITY, f64::min)
}

fn main() {
    let count = 4_000_000;
    let mut rng = Rng::new(1);
    let (value, gradient) = (Noise::value(1, 0), Noise::gradient(1, 0));
    let fractal = Fractal::new(4);
    // A walk across the field: no two samples in the same place.
    let at = |n: u32| (n as f32 * 0.37, n as f32 * 0.11);
    let rows: [(&str, f64); 10] = [
        ("Rng::unit", cost(count, |_| rng.unit())),
        (
            "Rng::new(n).unit",
            cost(count, |n| Rng::new(u64::from(n)).unit()),
        ),
        ("unit(cell(..))", cost(count, |n| unit(cell(1, 0, n, 7)))),
        ("value at", cost(count, |n| value.at(at(n).0, at(n).1))),
        (
            "value sloped",
            cost(count, |n| value.sloped(at(n).0, at(n).1).1),
        ),
        (
            "value at3",
            cost(count, |n| value.at3(at(n).0, 0.5, at(n).1)),
        ),
        (
            "gradient at",
            cost(count, |n| gradient.at(at(n).0, at(n).1)),
        ),
        (
            "value fbm(4)",
            cost(count, |n| fractal.fbm(&value, at(n).0, at(n).1)),
        ),
        (
            "gradient fbm(4)",
            cost(count, |n| fractal.fbm(&gradient, at(n).0, at(n).1)),
        ),
        (
            "gradient eroded(4)",
            cost(count, |n| fractal.eroded(&gradient, at(n).0, at(n).1)),
        ),
    ];
    let profile = if cfg!(debug_assertions) {
        "dev"
    } else {
        "release"
    };
    for (what, ns) in rows {
        println!("{profile:8}{what:20}{ns:7.1} ns");
    }
    // Every kind of draw and noise over the same walk, folded into one
    // number: the same line on every machine and in every profile.
    let digest = (0..100_000u32).fold(0u64, |digest, n| {
        let (x, z) = at(n);
        let draws = [
            Rng::new(u64::from(n)).range(-3.0, 9.0),
            unit(cell(1, 0, n, 7)),
            value.at(x, z),
            value.at3(x, 0.5, z),
            gradient.sloped(x, z).1,
            gradient.at3(x, 0.5, z),
            fractal.fbm_sloped(&gradient, x, z).2,
            fractal.ridged(&value, x, z),
            fractal.eroded(&gradient, f64::from(x) + 1.0e9, z),
        ];
        draws.iter().fold(digest, |digest, draw| {
            mix(digest, u64::from(draw.to_bits()))
        })
    });
    println!("digest  {digest:016x}");
}
