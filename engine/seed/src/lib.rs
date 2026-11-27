//! Seeded randomness for games and music, and the small numbers beside it.
//! No dependencies.
//!
//! - Decisions: one generator ([`Rng`], with a stream per part of a piece),
//!   a hash ([`mix`]), a grid cell's own draws ([`cell`], [`cell3`], read
//!   with [`unit`]) and a seed from a name ([`from_text`]).
//! - Smooth noise for terrain, textures and wind: [`Noise`] (value or
//!   gradient, with its slope, in the plane or in space, tiling if asked)
//!   and layers of it ([`Fractal`]: fbm, ridged, eroded).
//! - [`num`]: smoothstep, lerp, angles, sRGB, hex colours.
//!
//! The same seed gives the same result on every machine: the generator and
//! the hashes are whole-number arithmetic, and the noise adds only `+ - * /`
//! and casts, which every machine rounds alike. ([`num`]'s sRGB curve
//! takes a power and may differ in the last bit.)

mod noise;
pub mod num;
mod rng;

pub use noise::{Fractal, Noise, Sloped};
pub use rng::{Rng, cell, cell3, from_text, mix, next_seed, unit};
