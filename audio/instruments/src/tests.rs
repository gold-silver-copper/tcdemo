//! What the crate promises, held by tests written from its docs:
//! - `list`: the list of instruments, their names, kinds, strokes and drums;
//! - `voices`: every instrument through [`Voice`]: it sounds alone, adds to
//!   what is there, repeats for a seed, takes any note, lets go, and
//!   allocates nothing while it plays;
//! - `racked`: the rack (channels, notes on their sample, stems, the mix);
//! - `band`: the band's pool of struck voices, its choke groups and room;
//! - `storm`: the weather band's kit, guitars, basses, keys and pads;
//! - `strikes`: what every modelled instrument's strokes ask for.

use crate::{Instrument, Kind, SR, Sound, Voice};

mod band;
mod list;
mod racked;
mod storm;
mod strikes;
mod voices;

/// Counts allocations inside `assert_no_alloc` scopes; elsewhere it passes
/// straight on.
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

/// Runs `work`, which must not allocate or free.
fn on_the_music_thread<T>(work: impl FnOnce() -> T) -> T {
    let before = assert_no_alloc::violation_count();
    let out = assert_no_alloc::assert_no_alloc(work);
    assert_eq!(
        assert_no_alloc::violation_count(),
        before,
        "allocated or freed where the music thread runs"
    );
    out
}

fn frames(seconds: f32) -> usize {
    (seconds * SR) as usize
}

fn loudest(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |top, s| top.max(s.abs()))
}

fn level(sound: &[f32]) -> f32 {
    let squares: f64 = sound.iter().map(|s| f64::from(*s) * f64::from(*s)).sum();
    (squares / sound.len().max(1) as f64).sqrt() as f32
}

#[track_caller]
fn all_finite(sound: &[f32], what: &str) {
    let bad = sound.iter().position(|s| !s.is_finite());
    assert_eq!(bad, None, "{what}: a sample that is not a number");
}

/// The next `seconds` of `voice` over silence, asked for in pieces of
/// uneven length as a sequencer cuts them.
fn play(voice: &mut dyn Voice, seconds: f32) -> Vec<f32> {
    let mut out = vec![0.0; frames(seconds) * 2];
    let mut rest = out.as_mut_slice();
    let mut piece = 2 * 97;
    while !rest.is_empty() {
        let (now, later) = rest.split_at_mut(piece.min(rest.len()));
        voice.render(now);
        rest = later;
        piece = if piece > 1500 { 2 * 61 } else { piece * 2 + 2 };
    }
    out
}

/// A note the instrument would be given in a song: a drum's first stroke,
/// a bass's low note, a middle one for the rest.
fn its_note(instrument: Instrument) -> Sound {
    match instrument.kind() {
        Kind::Drums => Sound::Drum(0, 0.0),
        Kind::Bass => Sound::Pitch(40.0),
        _ => Sound::Pitch(60.0),
    }
}

/// How often a wave of `sound` (one side) rises from well under zero to
/// well over it: its periods, whatever small ripple rides on it.
fn rises(sound: &[f32]) -> usize {
    let edge = 0.2 * loudest(sound);
    let (mut count, mut under) = (0, false);
    for s in sound {
        if *s < -edge {
            under = true;
        } else if *s > edge && under {
            under = false;
            count += 1;
        }
    }
    count
}

/// The pitch of `sound` (one side), by its periods.
fn pitch(sound: &[f32]) -> f32 {
    rises(sound) as f32 * SR / sound.len().max(1) as f32
}

fn left(stereo: &[f32]) -> Vec<f32> {
    stereo.iter().step_by(2).copied().collect()
}

fn right(stereo: &[f32]) -> Vec<f32> {
    stereo.iter().skip(1).step_by(2).copied().collect()
}
