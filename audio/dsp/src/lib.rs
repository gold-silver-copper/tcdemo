#![doc = include_str!("../README.md")]

/// The sample rate every program renders and plays at, in Hz: the blocks
/// take any rate, and the instruments, the songs and the sound card use this one.
pub const SR: f32 = 44_100.0;

pub mod amp;
pub mod clock;
pub mod crush;
pub mod delay;
pub mod drum;
pub mod dynamics;
pub mod env;
pub mod filter;
pub mod fm;
pub mod formant;
pub mod grain;
pub mod guitar;
pub mod instrument;
pub mod master;
pub mod modal;
pub mod modulate;
pub mod noise;
pub mod osc;
pub mod oversample;
pub mod pan;
pub mod partials;
pub mod plate;
pub mod reverb;
pub mod shape;
pub mod slice;
pub mod smooth;
pub mod string;
pub mod tape;
pub mod voice;

pub use amp::{Amp, Cab};
pub use clock::Clock;
pub use crush::Crusher;
pub use delay::{Allpass, Comb, Line, PingPong};
pub use drum::{Cymbal, Kick, Snare};
pub use dynamics::{Comp, Leveler, Limiter};
pub use env::{Adsr, Decay, Segments};
pub use filter::{Biquad, OnePole, Svf, SvfOut};
pub use fm::FmPair;
pub use formant::Formant;
pub use grain::Granular;
pub use guitar::{Guitar, Patch as GuitarPatch, Rig, Voicing};
pub use instrument::{Choir, Harpsichord, Organ, Pad};
pub use master::{Master, MasterSettings};
pub use modal::Modal;
pub use modulate::{Chorus, Flanger, Phaser, Rotary};
pub use noise::{Brown, Pink, White};
pub use osc::{Osc, Phase, Wave, Wavetable};
pub use oversample::{OVERSAMPLE, Oversampler};
pub use pan::equal_power;
pub use plate::{Plate, Spring};
pub use reverb::Reverb;
pub use shape::{fold, soft, soft_knee};
pub use slice::{Slicer, Stretch, onsets};
pub use smooth::{Smoother, coef, lerp};
pub use string::KsString;
pub use tape::{Cassette, Tape};
pub use voice::{Steal, Voices};

/// A MIDI note number (69 is A 440) as a frequency in Hz; fractions bend.
pub fn hz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

/// Tests count allocations inside `assert_no_alloc` scopes.
#[cfg(test)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

#[cfg(test)]
mod tests;
