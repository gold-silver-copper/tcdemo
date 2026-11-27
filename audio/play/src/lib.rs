//! The one sound output per process, [`Out`]: music a game renders on its
//! own thread ([`Render`], held as a [`Music`]), sound effects ([`Clip`],
//! [`Hear`]) and the game's own synths ([`Source`], [`Knob`]) beside it.
//!
//! It owns where sound leaves the program, the system's audio output
//! (through cpal) and WAV files ([`wav`]), and knows nothing of windows,
//! screens, songs or instruments: what a game plays is its own.

mod device;
mod out;
pub mod time;
pub mod wav;

/// Tests count allocations inside `assert_no_alloc` scopes (the audio
/// callback's path); everywhere else this passes straight to the system.
#[cfg(test)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

pub use device::State;
pub use dsp::SR;
pub use out::{Clip, DRAIN, Hear, Knob, Music, Out, Render, SOURCES, Sound, Source, VOICES, soft};
