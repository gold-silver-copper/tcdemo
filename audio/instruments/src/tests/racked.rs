//! The rack: its channels, notes on their sample, stems and mix, and the
//! voices it pools.

use super::{all_finite, frames, left, level, loudest, on_the_music_thread, pitch, right, rises};
use crate::rack::drum::DrumVoice;
use crate::rack::fm::{Fm, FmVoice};
use crate::rack::patch::{self, Patch};
use crate::rack::synth::{POOL, VOLUME};
use crate::rack::wavetable::{self, LEN, WaveSet, WaveVoice};
use crate::rack::{Adsr, Env, Noise, Svf, Vibrato, adsr, sets};
use crate::{CHANNELS, Channel, Play, Synth, drum, rack, rig};
use std::sync::Arc;

fn word(said: &str) -> Play {
    let Some(crate::Sound::Drum(k, tune)) = drum(said) else {
        panic!("no drum word {said}");
    };
    Play::Word(k, tune)
}

fn channel(name: &str) -> Channel {
    Channel {
        patch: patch::get(name).unwrap_or_else(|| panic!("no patch {name}")),
        gain: 0.6,
        mute: false,
        ..Channel::default()
    }
}

/// A rack whose channel `ch` plays `name`.
fn rack_of(ch: usize, name: &str) -> Synth {
    let mut synth = rack();
    let c = channel(name);
    if let Patch::Str(strings) = c.patch {
        assert!(synth.put_rig(ch, rig(strings, ch)).is_none());
    }
    synth.set_channel(ch, c);
    synth
}

fn stems(synth: &mut Synth, count: usize) -> Vec<f32> {
    let mut out = vec![0.0; CHANNELS * count * 2];
    synth.stems(&mut out, count);
    out
}

fn stem(stems: &[f32], ch: usize) -> &[f32] {
    let each = stems.len() / CHANNELS;
    &stems[ch * each..(ch + 1) * each]
}

fn mix(synth: &mut Synth, seconds: f32) -> Vec<f32> {
    let mut out = vec![0.0; frames(seconds) * 2];
    synth.render(&mut out);
    out
}

#[test]
fn a_channel_plays_only_what_it_is_set_to_and_can() {
    // As made, every channel is muted.
    let mut synth = rack();
    for ch in 0..CHANNELS + 3 {
        synth.note(ch, Play::Hz(220.0), 1.0, 4800);
        synth.note(ch, word("k"), 1.0, 4800);
    }
    assert_eq!(loudest(&stems(&mut synth, 500)), 0.0);
    // A channel past the last is not set, and no note of it plays.
    synth.set_channel(CHANNELS, channel("epiano"));
    synth.note_at(5, CHANNELS, Play::Hz(220.0), 1.0, 4800);
    assert_eq!(loudest(&stems(&mut synth, 500)), 0.0);

    // A kit plays drum words, and has no note for a pitch.
    let mut kit = rack_of(1, "kit");
    kit.note(1, Play::Hz(220.0), 1.0, 4800);
    assert_eq!(loudest(&stems(&mut kit, 500)), 0.0);
    kit.note(1, word("s"), 1.0, 4800);
    assert!(loudest(&stems(&mut kit, 500)) > 0.01);

    // Any voice's channel plays a drum word too.
    for name in ["epiano", "organ", "guitar"] {
        let mut synth = rack_of(0, name);
        synth.note(0, word("k"), 1.0, 4800);
        assert!(loudest(&stems(&mut synth, 500)) > 0.01, "{name}");
    }

    // Strings play on the rig put on their channel, and on none without.
    let Patch::Str(strings) = channel("guitar").patch else {
        panic!("the guitar is not strings");
    };
    let Patch::Str(other) = channel("clean").patch else {
        panic!("the clean guitar is not strings");
    };
    let mut bare = rack();
    bare.set_channel(2, channel("guitar"));
    bare.note(2, Play::Hz(110.0), 1.0, 4800);
    assert_eq!(loudest(&stems(&mut bare, 2000)), 0.0);
    assert!(!bare.has_rig(2, &strings));
    assert!(bare.put_rig(2, rig(strings, 2)).is_none());
    assert!(bare.has_rig(2, &strings) && !bare.has_rig(2, &other) && !bare.has_rig(3, &strings));
    bare.note(2, Play::Hz(110.0), 1.0, 4800);
    assert!(loudest(&stems(&mut bare, 2000)) > 0.01);
    let replaced = bare.put_rig(2, rig(other, 2));
    assert!(replaced.is_some_and(|r| *r.patch() == strings));
    assert!(bare.has_rig(2, &other));
    assert!(bare.take_rig(2).is_some());
    assert!(!bare.has_rig(2, &other) && bare.take_rig(2).is_none());
    assert!(bare.take_rig(CHANNELS).is_none());
    assert!(bare.put_rig(CHANNELS, rig(other, 0)).is_none());
    assert!(!bare.has_rig(CHANNELS, &other));
}

#[test]
fn every_voice_of_the_rack_plays_on_a_channel() {
    for name in patch::NAMES {
        let mut synth = rack_of(4, name);
        let what = if channel(name).patch == Patch::Kit {
            word("k")
        } else {
            Play::Hz(196.0)
        };
        synth.note(4, what, 0.8, 48_000);
        let out = stems(&mut synth, frames(0.5));
        all_finite(&out, name);
        assert!(
            loudest(stem(&out, 4)) > 1e-3,
            "{name} is silent on its channel"
        );
        assert!(loudest(&out) < 4.0, "{name}: {}", loudest(&out));
    }
}

#[test]
fn a_stem_is_its_channels_sound_before_the_mix() {
    let play = |synth: &mut Synth, five: Channel| {
        synth.set_channel(2, channel("organ"));
        synth.set_channel(5, five);
        synth.note(5, Play::Hz(330.0), 0.9, 48_000);
        stems(synth, 1500)
    };
    let mut synth = rack();
    let out = play(&mut synth, channel("epiano"));
    for ch in 0..CHANNELS {
        let s = stem(&out, ch);
        if ch == 5 {
            assert!(loudest(s) > 0.01);
            assert_eq!(left(s), right(s), "a voice's stem sits in the middle");
            assert!(synth.channels[ch].level > 0.01, "its meter follows it");
        } else {
            assert_eq!(loudest(s), 0.0, "channel {ch} has channel 5's sound");
            assert_eq!(synth.channels[ch].level, 0.0);
        }
    }
    // Nothing after the channel is in a stem: pan, fader, sends, volume.
    let mut other = rack();
    other.faders = [0.0; CHANNELS];
    other.volume = 0.0;
    other.set_room(1.0);
    other.set_lofi(1.0);
    let mut c = channel("epiano");
    (c.pan, c.verb, c.echo) = (1.0, 1.0, 1.0);
    assert_eq!(out, play(&mut other, c));
    // A buffer too short for every channel is filled as far as it goes.
    let mut short = vec![0.0; 100];
    synth.stems(&mut short, 500);
    synth.stems(&mut [], 0);
}

#[test]
fn a_note_starts_on_its_sample() {
    let first = |sound: &[f32]| sound.iter().position(|s| *s != 0.0).map(|at| at / 2);
    for wait in [0u32, 1, 255, 256, 1000] {
        let mut synth = rack_of(0, "kit");
        synth.note_at(wait, 0, word("k"), 1.0, 4800);
        // Rendered in pieces that end before, on and after its sample.
        let mut heard = Vec::new();
        for piece in [100, 156, 1, 743, 500] {
            let out = stems(&mut synth, piece);
            heard.extend_from_slice(stem(&out, 0));
        }
        let at = first(&heard).unwrap_or_else(|| panic!("a note waiting {wait} never plays"));
        let wait = wait as usize;
        assert!(
            (wait..wait + 3).contains(&at),
            "a note waiting {wait} starts at {at}"
        );
    }
    // With the queue full a note plays at once rather than never.
    let mut synth = rack_of(0, "kit");
    for _ in 0..2000 {
        synth.note_at(40_000, 0, word("h"), 0.2, 100);
    }
    assert!(first(stem(&stems(&mut synth, 64), 0)).is_some_and(|at| at < 3));
    // Stopped, what waits never starts.
    let mut synth = rack_of(0, "kit");
    for wait in [1, 50, 400] {
        synth.note_at(wait, 0, word("k"), 1.0, 4800);
    }
    synth.release_all();
    assert_eq!(loudest(&stems(&mut synth, 1000)), 0.0);
}

#[test]
fn the_mix_follows_fader_pan_and_volume() {
    let play = |set: &dyn Fn(&mut Synth, &mut Channel)| {
        let mut synth = rack();
        let mut c = channel("epiano");
        set(&mut synth, &mut c);
        synth.set_channel(3, c);
        synth.note(3, Play::Hz(262.0), 0.9, 48_000);
        let out = mix(&mut synth, 0.15);
        all_finite(&out, "the mix");
        (out, synth.peak)
    };
    let (plain, peak) = play(&|_, _| {});
    assert!(loudest(&plain) > 0.01);
    assert!(
        peak > 0.0 && peak <= loudest(&plain),
        "the meter reads {peak}"
    );
    // A fader down is silence.
    let (down, peak) = play(&|synth, _| synth.faders[3] = 0.0);
    assert_eq!((loudest(&down), peak), (0.0, 0.0));
    // The volume comes after the master: no ride or limiter undoes it.
    let (half, _) = play(&|synth, _| synth.volume = VOLUME / 2.0);
    for (h, p) in half.iter().zip(&plain) {
        assert!((h - p / 2.0).abs() < 1e-6);
    }
    // Dry and panned hard, it is on one side only.
    let (to_left, _) = play(&|_, c| c.pan = -1.0);
    assert!(loudest(&left(&to_left)) > 0.01 && loudest(&right(&to_left)) < 1e-6);
    let (to_right, _) = play(&|_, c| c.pan = 1.0);
    assert!(loudest(&right(&to_right)) > 0.01 && loudest(&left(&to_right)) < 1e-4);
    // In the middle both sides are the same.
    assert_eq!(left(&plain), right(&plain));
}

#[test]
fn the_room_the_echo_and_the_tape_are_heard_and_stay_under_the_ceiling() {
    // A short drum, then what is left a while after it.
    let after = |set: &dyn Fn(&mut Synth)| {
        let mut synth = rack_of(0, "kit");
        let mut c = channel("kit");
        (c.verb, c.echo) = (0.6, 1.0);
        synth.set_channel(0, c);
        synth.set_room(0.0);
        set(&mut synth);
        synth.note(0, word("c"), 1.0, 4800);
        let out = mix(&mut synth, 0.5);
        all_finite(&out, "the mix");
        level(&out[2 * frames(0.3)..2 * frames(0.4)])
    };
    let small = after(&|_| {});
    let hall = after(&|synth| synth.set_room(1.0));
    assert!(
        hall > 1.5 * small,
        "a hall rings {hall}, a small room {small}"
    );
    let echoed = after(&|synth| synth.set_echo(1.0, 0.3));
    assert!(
        echoed > 1.5 * small,
        "the echo's repeat {echoed}, without {small}"
    );

    // The echo's time is kept inside what its line holds.
    let mut synth = rack();
    for (asked, kept) in [(0.3, 0.3), (0.0, 0.05), (-1.0, 0.05), (60.0, 1.9)] {
        synth.set_echo(0.7, asked);
        assert!(
            (synth.echo_seconds() - kept).abs() < 1e-4,
            "{asked} s kept as {}",
            synth.echo_seconds()
        );
        assert_eq!(synth.repeats, 0.7);
    }
    // A song's room is the same setting, from its decay.
    for (decay, space) in [(0.0, 0.0), (1.2, 0.0), (3.7, 0.5), (6.2, 1.0), (90.0, 1.0)] {
        let room = wheel::Room {
            size: 1.0,
            decay,
            tone: 6000.0,
            predelay: 0.0,
            wet: 0.3,
        };
        synth.set_space(room);
        assert!(
            (synth.space - space).abs() < 1e-5,
            "a decay of {decay} is space {}",
            synth.space
        );
    }

    // Everything on and every channel loud: the limiter holds the ceiling.
    let mut loud = rack();
    loud.set_room(1.0);
    loud.set_echo(1.0, 0.11);
    loud.set_lofi(1.0);
    loud.set_heavy(2.0);
    loud.set_heavy(2.0);
    let names = ["guitar", "organ", "kit", "bass", "lead", "strings"];
    for ch in 0..CHANNELS {
        let mut c = channel(names[ch % names.len()]);
        (c.gain, c.verb, c.echo, c.pan) = (1.0, 1.0, 1.0, ch as f32 / 6.0 - 1.0);
        if let Patch::Str(strings) = c.patch {
            drop(loud.put_rig(ch, rig(strings, ch)));
        }
        loud.set_channel(ch, c);
    }
    loud.set_heavy(0.5);
    let mut out = vec![0.0; 2 * frames(0.5)];
    on_the_music_thread(|| {
        for ch in 0..CHANNELS {
            for k in 0..4 {
                loud.note(ch, Play::Hz(55.0 * (1 + k + ch) as f32), 1.0, 20_000);
                loud.note_at(900 * k as u32, ch, word("k"), 1.0, 20_000);
            }
        }
        loud.render(&mut out);
    });
    all_finite(&out, "the loud mix");
    let top = loudest(&out);
    assert!(top > 0.2 && top <= VOLUME, "a loud mix peaks at {top}");
    assert!(loud.peak <= top);
}

/// The pitch a channel's stem sounds over its last tenth of a second.
fn pitch_at_the_end(stem: &[f32]) -> f32 {
    pitch(&left(&stem[stem.len() - 2 * frames(0.1)..]))
}

#[test]
fn a_mono_channel_sounds_one_pitch_the_last() {
    for legato in [true, false] {
        for name in ["sub", "epiano"] {
            let mut synth = rack();
            let mut c = channel(name);
            c.mono = true;
            synth.set_channel(0, c);
            let hold = if legato { 480_000 } else { 2000 };
            synth.note(0, Play::Hz(110.0), 0.8, hold);
            let low = pitch_at_the_end(stem(&stems(&mut synth, frames(0.25)), 0));
            assert!(
                !legato || (low - 110.0).abs() < 15.0,
                "{name} sounds {low} Hz for 110"
            );
            // The next note moves the voice that sounds: no second one.
            synth.note(0, Play::Hz(220.0), 0.8, 480_000);
            let out = stems(&mut synth, frames(0.5));
            let high = pitch_at_the_end(stem(&out, 0));
            assert!(
                (high - 220.0).abs() < 25.0,
                "{name} (legato {legato}) sounds {high} Hz for 220"
            );
        }
    }
    // A drum word on a mono channel is a drum, beside the voice.
    let mut synth = rack();
    let mut c = channel("sub");
    c.mono = true;
    synth.set_channel(0, c);
    synth.note(0, Play::Hz(110.0), 0.8, 480_000);
    drop(stems(&mut synth, 4000));
    let alone = level(stem(&stems(&mut synth, 2000), 0));
    synth.note(0, word("k"), 1.0, 4800);
    assert!(level(stem(&stems(&mut synth, 2000), 0)) > 1.2 * alone);
}

#[test]
fn stopped_every_voice_is_let_go() {
    for name in ["pad", "organ", "guitar", "strings", "bass"] {
        let mut synth = rack_of(6, name);
        for hz in [110.0, 165.0, 220.0] {
            synth.note(6, Play::Hz(hz), 0.9, 4_800_000);
        }
        let on = level(stem(&stems(&mut synth, frames(0.4)), 6));
        assert!(on > 1e-3, "{name} is silent ({on})");
        synth.release_all();
        let out = stems(&mut synth, frames(2.5));
        let s = stem(&out, 6);
        let left_over = level(&s[s.len() - 2 * frames(0.2)..]);
        assert!(
            left_over < 0.05 * on,
            "{name} stopped still sounds: {left_over} of {on}"
        );
    }
}

#[test]
fn more_notes_than_voices_are_played_on_the_oldest() {
    let mut synth = rack();
    synth.set_channel(0, channel("organ"));
    synth.set_channel(1, channel("epiano"));
    let mut out = vec![0.0; 2 * 2000];
    on_the_music_thread(|| {
        // Held notes fill the pool; then short ones, already let go; then more.
        for k in 0..POOL + 20 {
            synth.note(0, Play::Hz(100.0 + k as f32), 0.5, 480_000);
        }
        synth.render(&mut out);
        for k in 0..POOL {
            synth.note(1, Play::Hz(300.0 + k as f32), 0.5, 10);
        }
        synth.render(&mut out);
        for k in 0..POOL {
            synth.note(0, Play::Hz(500.0 + k as f32), 0.5, 480_000);
            synth.note(1, word("k"), 0.5, 100);
        }
        synth.render(&mut out);
    });
    all_finite(&out, "the mix");
    assert!(loudest(&out) > 0.01 && loudest(&out) <= VOLUME);
}

fn carrier_release(fm: &Fm) -> f32 {
    let heard = (0..4).filter(|i| fm.carriers & (1 << i) != 0);
    heard.map(|i| fm.ops[i].env.r).fold(0.0, f32::max)
}

/// Every FM and wavetable voice of the library: it sounds, stays a number,
/// lasts while held and ends once let go, within its release.
#[test]
fn every_voice_of_the_library_sounds_until_let_go_then_ends() {
    let sets = sets();
    let (mut fms, mut waves, mut scooped) = (0, 0, 0);
    for name in patch::NAMES {
        let Some(patch) = patch::get(name) else {
            panic!("{name} is named and not in the library");
        };
        let (mut fm, mut wave, release) = match patch {
            Patch::Fm(p) => (Some(FmVoice::new(p, 196.0, 0.8)), None, carrier_release(&p)),
            Patch::Wave(p) => (None, Some(WaveVoice::new(p, 196.0, 0.8, 9)), p.amp.r),
            Patch::Kit | Patch::Str(_) => continue,
        };
        // A voice that scoops is still on its way a millisecond in.
        let scoop = match patch {
            Patch::Fm(p) => p.scoop,
            Patch::Wave(p) => p.scoop,
            _ => 0.0,
        };
        if scoop != 0.0 {
            scooped += 1;
            let from = 196.0 * 2f32.powf(-scoop / 12.0);
            let at = match (&mut fm, &mut wave) {
                (Some(v), _) => {
                    (0..48).for_each(|_| {
                        v.next(1.0);
                    });
                    v.hz
                }
                (_, Some(v)) => {
                    (0..48).for_each(|_| {
                        v.next(&sets, 0.5);
                    });
                    v.hz
                }
                _ => 0.0,
            };
            assert!(
                (196.0 - at) > 0.8 * (196.0 - from),
                "{name} scoops from {from} and is at {at} at once"
            );
        }
        fms += usize::from(fm.is_some());
        waves += usize::from(wave.is_some());
        let mut run = |count: usize| -> (Vec<f32>, bool, bool) {
            let mut out = Vec::with_capacity(count);
            for _ in 0..count {
                out.push(match (&mut fm, &mut wave) {
                    (Some(v), _) => v.next(1.0),
                    (_, Some(v)) => v.next(&sets, 0.5),
                    _ => 0.0,
                });
            }
            match (&mut fm, &mut wave) {
                (Some(v), _) => {
                    let state = (out, v.done(), v.releasing());
                    v.release();
                    state
                }
                (_, Some(v)) => {
                    let state = (out, v.done(), v.releasing());
                    v.release();
                    state
                }
                _ => (out, true, false),
            }
        };
        let (held, done, releasing) = run(frames(0.3));
        all_finite(&held, name);
        assert!(
            loudest(&held) > 1e-3 && loudest(&held) < 8.0,
            "{name}: {}",
            loudest(&held)
        );
        assert!(!done && !releasing, "{name} ended while held");
        // Let go: an exponential fall to a ten-thousandth is 2.3 releases.
        let (tail, done, releasing) = run(frames(release * 2.5 + 0.05));
        all_finite(&tail, name);
        assert!(
            done,
            "{name} still sounds {} s after it was let go",
            release * 2.5 + 0.05
        );
        assert!(!releasing || done);
        let (after, ..) = run(100);
        assert!(loudest(&after) < 1e-3, "{name} sounds after it ended");
    }
    assert!(
        fms > 3 && waves > 3 && scooped > 3,
        "{fms} FM voices, {waves} wavetable voices, {scooped} that scoop"
    );
}

#[test]
fn a_voice_slides_to_a_new_pitch_or_starts_again() {
    let Some(Patch::Fm(fm)) = patch::get("epiano") else {
        panic!("the electric piano is not FM");
    };
    let Some(Patch::Wave(wave)) = patch::get("organ") else {
        panic!("the organ is not a wavetable");
    };
    let sets = sets();

    // With no glide the pitch is there at once; with one it is reached.
    let mut v = FmVoice::new(
        Fm {
            glide: 0.0,
            scoop: 0.0,
            ..fm
        },
        220.0,
        0.5,
    );
    assert_eq!(v.hz, 220.0);
    v.slide(330.0, 1.0);
    assert_eq!(v.hz, 330.0);
    let mut v = FmVoice::new(
        Fm {
            glide: 0.05,
            scoop: 0.0,
            ..fm
        },
        220.0,
        0.5,
    );
    v.slide(330.0, 1.0);
    assert_eq!(v.hz, 220.0);
    let mut last = v.hz;
    for _ in 0..frames(0.5) {
        v.next(1.0);
        assert!(v.hz >= last && v.hz <= 330.0, "the glide goes one way");
        last = v.hz;
    }
    assert!((v.hz - 330.0).abs() < 0.5);
    // A scoop starts below the note and falls into place, glide or none.
    let below = 220.0 * 2f32.powf(-2.0 / 12.0);
    let mut v = FmVoice::new(
        Fm {
            glide: 0.0,
            scoop: 2.0,
            ..fm
        },
        220.0,
        0.5,
    );
    assert!((v.hz - below).abs() < 0.01);
    (0..48).for_each(|_| {
        v.next(1.0);
    });
    assert!(
        v.hz > below && v.hz < 220.0 - 0.8 * (220.0 - below),
        "a millisecond in, at {}",
        v.hz
    );
    (0..frames(0.5)).for_each(|_| {
        v.next(1.0);
    });
    assert!((v.hz - 220.0).abs() < 0.5);
    // Let go and ended, a voice struck again sounds again.
    v.release();
    assert!(v.releasing());
    (0..frames(carrier_release(&fm) * 2.5 + 0.05)).for_each(|_| {
        v.next(1.0);
    });
    assert!(v.done());
    v.retrigger(440.0, 1.0);
    assert!(!v.done() && !v.releasing() && v.hz == 440.0);
    let again: Vec<f32> = (0..2000).map(|_| v.next(1.0)).collect();
    assert!(loudest(&again) > 1e-3);

    let mut w = WaveVoice::new(
        wavetable::Wave {
            glide: 0.0,
            scoop: 0.0,
            ..wave
        },
        220.0,
        0.5,
        1,
    );
    assert_eq!(w.hz, 220.0);
    w.slide(330.0, 1.0);
    assert_eq!(w.hz, 330.0);
    let mut w = WaveVoice::new(
        wavetable::Wave {
            glide: 0.0,
            scoop: 3.0,
            ..wave
        },
        220.0,
        0.5,
        1,
    );
    (0..48).for_each(|_| {
        w.next(&sets, 0.5);
    });
    assert!(
        w.hz > 185.0 && w.hz < 193.0,
        "a millisecond in, at {}",
        w.hz
    );
    (0..frames(0.5)).for_each(|_| {
        w.next(&sets, 0.5);
    });
    assert!((w.hz - 220.0).abs() < 0.5);
    let mut w = WaveVoice::new(
        wavetable::Wave {
            glide: 0.05,
            scoop: 3.0,
            ..wave
        },
        220.0,
        0.5,
        1,
    );
    assert!(w.hz < 190.0);
    w.slide(330.0, 1.0);
    (0..frames(0.5)).for_each(|_| {
        w.next(&sets, 0.5);
    });
    assert!((w.hz - 330.0).abs() < 0.5);
    w.release();
    assert!(w.releasing());
    (0..frames(wave.amp.r * 2.5 + 0.05)).for_each(|_| {
        w.next(&sets, 0.5);
    });
    assert!(w.done());
    w.retrigger(440.0, 1.0);
    assert!(!w.done() && !w.releasing());
    let again: Vec<f32> = (0..2000).map(|_| w.next(&sets, 0.5)).collect();
    assert!(loudest(&again) > 1e-3);
    // A voice whose set is not in the library is silent, not a panic.
    let mut lost = WaveVoice::new(wavetable::Wave { set: 200, ..wave }, 220.0, 0.5, 1);
    assert_eq!(lost.next(&sets, 0.5), 0.0);
    assert_eq!(lost.next(&[], 0.5), 0.0);
}

#[test]
fn every_drum_word_sounds_and_ends() {
    for (k, said) in patch::WORDS.iter().enumerate() {
        for ratio in [0.5, 1.0, 2.0] {
            for hit in patch::word(k as u8) {
                if hit.body <= 0.0 && hit.noise <= 0.0 {
                    continue;
                }
                // The long cymbals once is enough.
                if ratio != 1.0 && hit.decay.max(hit.noise_decay) > 0.3 {
                    continue;
                }
                let mut v = DrumVoice::new(hit, 220.0, 1.0, k as u32, ratio);
                assert!(!v.done());
                let lasts = hit.decay.max(hit.noise_decay) * 7.0 / ratio.sqrt() + 0.02;
                let out: Vec<f32> = (0..frames(lasts)).map(|_| v.tick()).collect();
                all_finite(&out, said);
                assert!(v.done(), "{said} x {ratio} goes on past {lasts} s");
                let top = loudest(&out);
                assert!(top > 0.01 && top < 4.0, "{said} x {ratio} peaks at {top}");
                assert!(
                    loudest(&out[out.len() - 50..]) < 0.02 * top,
                    "{said} ends with a click"
                );
            }
        }
    }
    // A tuned drum follows the tonic; the others keep their own pitch.
    let pitch = |said: &str, tonic: f32| {
        let Play::Word(k, _) = word(said) else {
            return 0;
        };
        let [hit, _] = patch::word(k);
        let mut v = DrumVoice::new(hit, tonic, 1.0, 1, 1.0);
        let out: Vec<f32> = (0..frames(0.2)).map(|_| v.tick()).collect();
        rises(&out[frames(0.05)..])
    };
    let (low, high) = (pitch("tun", 150.0), pitch("tun", 300.0));
    assert!(
        low > 10 && (high as f32 / low as f32 - 2.0).abs() < 0.2,
        "{low} then {high}"
    );
    assert_eq!(pitch("boom", 150.0), pitch("boom", 300.0));
}

#[test]
fn an_envelope_rises_falls_to_its_sustain_and_ends_when_let_go() {
    let shape: Adsr = adsr(0.01, 0.2, 0.4, 0.3);
    let mut env = Env::default();
    assert!(env.done());
    env.release();
    assert!(
        env.done() && !env.releasing() && env.tick() == 0.0,
        "nothing to let go"
    );
    env.start(&shape);
    let mut last = 0.0;
    for k in 0..frames(0.01) + 2 {
        let now = env.tick();
        assert!(now > last && now <= 1.0, "the attack falls at {k}");
        last = now;
        if now == 1.0 {
            break;
        }
    }
    assert_eq!(last, 1.0);
    for _ in 0..frames(0.6) {
        let now = env.tick();
        assert!(
            now <= last && now >= shape.s,
            "the decay rises, or passes its sustain"
        );
        last = now;
    }
    assert!((last - shape.s).abs() < 1e-3 && !env.done() && !env.releasing());
    env.release();
    assert!(env.releasing());
    let mut ticks = 0;
    while !env.done() {
        let now = env.tick();
        assert!(now <= last);
        last = now;
        ticks += 1;
        assert!(ticks <= frames(shape.r * 2.5), "the release never ends");
    }
    assert_eq!(env.tick(), 0.0);
    // No time at all is still an envelope.
    let mut env = Env::default();
    env.start(&adsr(0.0, 0.0, 0.0, 0.0));
    let out: Vec<f32> = (0..200).map(|_| env.tick()).collect();
    all_finite(&out, "an envelope of no time");
    env.release();
    (0..200).for_each(|_| {
        env.tick();
    });
    assert!(env.done());
}

#[test]
fn the_filter_the_noise_and_the_vibrato_keep_their_bounds() {
    // A low-pass lets what stands still through, and comes back from
    // anything it is fed.
    let mut f = Svf::default();
    let mut low = 0.0;
    for _ in 0..4000 {
        (low, ..) = f.run(1.0, 800.0, 0.7);
    }
    assert!(
        (low - 1.0).abs() < 1e-3,
        "a steady 1 comes through as {low}"
    );
    for bad in [f32::NAN, f32::INFINITY, 1e30, -1e30] {
        for hz in [-5.0, 0.0, 20.0, 96_000.0, f32::MAX] {
            f.run(bad, hz, 0.05);
            let (low, band, high) = f.run(0.0, 1000.0, 0.7);
            assert!(
                low.is_finite() && band.is_finite() && high.is_finite(),
                "after {bad} at {hz}"
            );
        }
    }
    // Noise fills -1..1 about evenly, and is its seed's.
    let mut noise = Noise(0xACE1);
    let heard: Vec<f32> = (0..20_000).map(|_| noise.tick()).collect();
    assert!(heard.iter().all(|s| (-1.0..=1.0).contains(s)));
    let mean = heard.iter().sum::<f32>() / heard.len() as f32;
    assert!(
        mean.abs() < 0.03 && (level(&heard) - 0.577).abs() < 0.03,
        "mean {mean}"
    );
    let mut same = Noise(0xACE1);
    assert!(heard.iter().all(|s| *s == same.tick()));
    // A vibrato comes in over its delay and never bends past its depth.
    let still = Vibrato {
        rate: 5.0,
        depth: 0.0,
        delay: 0.2,
    };
    assert_eq!(still.ratio(3.0, 0.25), 1.0);
    let wide = Vibrato {
        rate: 5.0,
        depth: 0.5,
        delay: 0.2,
    };
    assert_eq!(wide.ratio(0.0, 0.25), 1.0);
    let deepest = 2f32.powf(0.5 / 12.0);
    assert!((wide.ratio(0.2, 0.25) - deepest).abs() < 1e-5);
    assert!((wide.ratio(9.0, 0.75) - 1.0 / deepest).abs() < 1e-5);
    assert!(wide.ratio(0.1, 0.25) > 1.0 && wide.ratio(0.1, 0.25) < deepest);
    let sudden = Vibrato {
        rate: 5.0,
        depth: 0.5,
        delay: 0.0,
    };
    assert!(sudden.ratio(0.0, 0.25).is_finite() && sudden.ratio(1.0, 0.25) <= deepest + 1e-5);
}

#[test]
fn a_wavetable_is_read_at_any_phase_morph_and_pitch() {
    // One sine: the same wave at every pitch, wherever it is read.
    let sine = WaveSet::build(0, 1, |_, _| (1.0, 0.0));
    assert_eq!(sine.frames, 1);
    for hz in [0.0, 1.0, 27.5, 440.0, 20_000.0, 1e9, f32::NAN] {
        for (phase, morph) in [(0.1f32, 0.0), (0.37, 2.0), (-0.63, -1.0), (7.37, 0.5)] {
            let turns = phase - phase.floor();
            let want = (std::f32::consts::TAU * turns).sin();
            let got = sine.sample(phase, morph, hz);
            assert!(
                (got - want).abs() < 2e-3,
                "{got} for {want} at {phase}, {hz} Hz"
            );
        }
    }
    // Two frames: the morph crosses from one to the other.
    let two = WaveSet::build(2, 2, |t, h| {
        (if (h == 1) == (t < 0.5) { 1.0 } else { 0.0 }, 0.0)
    });
    let (a, b) = (two.sample(0.125, 0.0, 100.0), two.sample(0.125, 1.0, 100.0));
    assert!(
        (a - 0.707).abs() < 0.01 && (b - 1.0).abs() < 0.01,
        "{a} and {b}"
    );
    assert!((two.sample(0.125, 0.5, 100.0) - (a + b) / 2.0).abs() < 1e-4);
    // A bright wave keeps only what fits under half the sample rate: far
    // up, a saw of 400 harmonics is its fundamental alone.
    let library = wavetable::library();
    assert!(Arc::ptr_eq(&sets(), &sets()), "the sets are built once");
    assert_eq!(sets().len(), library.len());
    let saw = &library[6];
    let top = saw.sample(0.25, 0.0, 15_000.0);
    assert!(top > 0.05);
    for k in 0..LEN {
        let phase = k as f32 / LEN as f32;
        let want = top * (std::f32::consts::TAU * phase).sin();
        assert!((saw.sample(phase, 0.0, 15_000.0) - want).abs() < 1e-3 * top.max(1.0));
    }
    // Every set, every octave: a wave, about as loud as its fullest octave.
    for (which, set) in library.iter().enumerate() {
        assert!(set.frames >= 1);
        for octave in 0..12 {
            let hz = 20.0 * 2f32.powi(octave);
            let mut top = 0.0f32;
            for k in 0..500 {
                let s = set.sample(k as f32 / 500.0, (k % 7) as f32 / 6.0, hz);
                assert!(s.is_finite(), "set {which} at {hz} Hz");
                top = top.max(s.abs());
            }
            assert!(
                top > 0.0 && top < 2.0,
                "set {which} at {hz} Hz peaks at {top}"
            );
        }
    }
}

/// A channel's gain and a note's loudness are heard in its stem, and the
/// amps' drive in a string channel's.
#[test]
fn a_channel_follows_its_gain_the_notes_loudness_and_the_amps_drive() {
    let heard = |name: &str, gain: f32, vel: f32, heavy: f32| {
        let mut synth = rack_of(0, name);
        synth.set_heavy(heavy);
        let mut c = channel(name);
        c.gain = gain;
        synth.set_channel(0, c);
        synth.note(0, Play::Hz(147.0), vel, 48_000);
        let out = stems(&mut synth, frames(0.2));
        stem(&out, 0).to_vec()
    };
    // Half the gain is half the sound, sample for sample.
    let (full, half) = (
        heard("epiano", 0.6, 0.8, 1.0),
        heard("epiano", 0.3, 0.8, 1.0),
    );
    assert!(loudest(&full) > 0.01);
    for (f, h) in full.iter().zip(&half) {
        assert!((h - f / 2.0).abs() < 1e-6);
    }
    // A softer note is quieter by more than its share of the gain alone
    // (the gain's vel^1.4 at 0.25 is a seventh).
    let soft = heard("epiano", 0.6, 0.25, 1.0);
    assert!(
        level(&soft) < level(&full) / 5.0,
        "{} soft, {} full",
        level(&soft),
        level(&full)
    );
    assert_eq!(loudest(&heard("epiano", 0.0, 0.8, 1.0)), 0.0);
    // The amps' drive is the strings' alone.
    assert_ne!(
        heard("guitar", 0.6, 0.8, 0.5),
        heard("guitar", 0.6, 0.8, 2.0)
    );
    assert_eq!(
        heard("epiano", 0.6, 0.8, 0.5),
        heard("epiano", 0.6, 0.8, 2.0)
    );
}

/// The volume turns the output down and nothing undoes it: a loud band
/// that works the glue, the loudness ride and the limiter for a second
/// comes out at exactly half with the volume at half.
#[test]
fn the_volume_is_after_the_ride_and_the_limiter() {
    let band = |volume: f32| {
        let mut synth = rack_of(0, "guitar");
        let mut c = channel("guitar");
        c.gain = 1.0;
        synth.set_channel(0, c);
        let mut organ = channel("organ");
        organ.gain = 1.0;
        synth.set_channel(1, organ);
        synth.volume = volume;
        let mut out = Vec::new();
        for k in 0..4 {
            synth.note(0, Play::Hz(110.0), 0.9, 8000);
            synth.note(1, Play::Hz(55.0 * (k + 2) as f32), 1.0, 20_000);
            out.extend(mix(&mut synth, 0.25));
        }
        out
    };
    let (full, half) = (band(VOLUME), band(VOLUME / 2.0));
    assert!(
        loudest(&full) > 0.3,
        "the band is not loud: {}",
        loudest(&full)
    );
    for (f, h) in full.iter().zip(&half) {
        assert!((h - f / 2.0).abs() < 1e-6);
    }
    assert!((level(&half) / level(&full) - 0.5).abs() < 1e-4);
}
