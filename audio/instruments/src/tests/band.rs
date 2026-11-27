//! The band's sound: a pool of struck voices, their choke groups, the
//! guitar buses, the room and the echo; one voice; the buzzing string.

use super::{all_finite, frames, left, level, loudest, on_the_music_thread, pitch, right, rises};
use crate::SR;
use crate::synth::blocks::{Pluck, STRING_MAX, t60_radius};
use crate::synth::voice::MODES;
use crate::synth::{
    GUITARS, Mode, NoiseLayer, Note, POLY, Pass, Patch, Room, StringLayer, Synth, Tone, Voice,
    Wave, m,
};

const ROOM: Room = Room {
    size: 1.0,
    decay: 1.5,
    tone: 6000.0,
    predelay: 0.0,
    wet: 0.3,
};

/// A sine held `hold` seconds: over a tenth of a second after that.
fn beep(hz: f32, hold: f32) -> Patch {
    Patch {
        freq: hz,
        tone: Tone {
            amp: 0.5,
            wave: Wave::Sine,
            hold,
            release: 0.02,
            cut: 8000.0,
            ..Tone::NONE
        },
        ..Patch::SILENT
    }
}

/// A bar that rings for seconds.
fn bar(hz: f32) -> Patch {
    Patch {
        freq: hz,
        ..Patch::SILENT
    }
    .with_modes(&[m(1.0, 1.0, 6.0), m(2.76, 0.4, 3.0)])
}

fn note(patch: Patch) -> Note {
    Note {
        patch,
        wait: 0,
        gain: 0.5,
        pan: 0.0,
        reverb: 0.0,
        echo: 0.0,
        group: 0,
        guitar: 0,
    }
}

fn band() -> Synth {
    Synth::new(SR, ROOM, 0.5)
}

fn mix(synth: &mut Synth, seconds: f32) -> Vec<f32> {
    let mut out = vec![0.0; 2 * frames(seconds)];
    synth.render(&mut out);
    all_finite(&out, "the band's mix");
    out
}

#[test]
fn a_note_takes_a_voice_and_ends_with_its_sound() {
    let mut synth = band();
    assert_eq!((synth.sr(), synth.sounding()), (SR, 0));
    assert_eq!(loudest(&mix(&mut synth, 0.05)), 0.0);
    for k in 0..5 {
        synth.play(note(beep(300.0 + 50.0 * k as f32, 0.05)));
        assert_eq!(synth.sounding(), k + 1);
    }
    let out = mix(&mut synth, 0.1);
    assert!(loudest(&out) > 0.01 && loudest(&out) < 1.0);
    drop(mix(&mut synth, 0.15));
    assert_eq!(
        synth.sounding(),
        0,
        "a note's voice is free once its sound is over"
    );

    // More notes than voices: the pool is what it was made with.
    for k in 0..POLY + 40 {
        synth.play(note(bar(200.0 + k as f32)));
        assert!(synth.sounding() <= POLY);
    }
    assert_eq!(synth.sounding(), POLY);
    let out = mix(&mut synth, 0.05);
    assert!(
        loudest(&out) > 0.01 && loudest(&out) < 1.0,
        "the limiter holds {}",
        loudest(&out)
    );
    // Let go, they fade at once.
    synth.release_all();
    drop(mix(&mut synth, 0.1));
    assert_eq!(synth.sounding(), 0);
    // The volume is the last thing in the chain.
    synth.play(note(bar(300.0)));
    synth.volume = 0.0;
    assert_eq!(loudest(&mix(&mut synth, 0.05)), 0.0);
}

#[test]
fn a_note_waits_its_samples() {
    for wait in [0u32, 63, 64, 1000, 4801] {
        let mut synth = band();
        synth.play(Note {
            wait,
            ..note(beep(1000.0, 0.05))
        });
        assert_eq!(synth.sounding(), 1, "a waiting note has its voice");
        let out = mix(&mut synth, 0.25);
        let Some(first) = out.iter().position(|s| *s != 0.0).map(|at| at / 2) else {
            panic!("a note waiting {wait} never plays");
        };
        // The master looks ahead a few milliseconds: not before, and soon after.
        let wait = wait as usize;
        assert!(
            (wait..wait + frames(0.02)).contains(&first),
            "a note waiting {wait} starts at {first}"
        );
    }
    // Let go before its sample, it never plays.
    let mut synth = band();
    synth.play(Note {
        wait: 2000,
        group: 5,
        ..note(beep(1000.0, 0.05))
    });
    assert_eq!(synth.sounding_in(5), 1);
    synth.release_all();
    assert_eq!((synth.sounding_in(5), synth.sounding()), (0, 0));
    assert_eq!(loudest(&mix(&mut synth, 0.1)), 0.0);
}

#[test]
fn a_new_strike_chokes_its_group_at_the_sample_it_starts() {
    let mut synth = band();
    let grouped = |hz: f32, wait: u32| Note {
        group: 3,
        wait,
        ..note(bar(hz))
    };
    // A chord's strings are one strike: they ring together.
    synth.begin_strike();
    synth.play(grouped(200.0, 0));
    synth.play(grouped(300.0, 0));
    synth.play(Note {
        group: 4,
        ..note(bar(250.0))
    });
    drop(mix(&mut synth, 0.1));
    assert_eq!(synth.sounding_in(3), 2);
    // The next strike damps them, and leaves the other groups alone.
    synth.begin_strike();
    synth.play(grouped(400.0, 0));
    drop(mix(&mut synth, 0.1));
    assert_eq!((synth.sounding_in(3), synth.sounding_in(4)), (1, 1));
    // A strike still waiting has damped nothing yet.
    synth.begin_strike();
    synth.play(grouped(500.0, 9600));
    drop(mix(&mut synth, 0.1));
    assert_eq!(
        synth.sounding_in(3),
        2,
        "choked before the new note's sample"
    );
    drop(mix(&mut synth, 0.2));
    assert_eq!(synth.sounding_in(3), 1);
    // Notes of no group never choke each other.
    for _ in 0..3 {
        synth.begin_strike();
        synth.play(note(bar(600.0)));
        drop(mix(&mut synth, 0.05));
    }
    assert_eq!(synth.sounding_in(0), 3);
    assert_eq!(synth.sounding(), 5);
}

#[test]
fn a_note_is_panned_sent_to_the_room_and_echoed() {
    let heard = |set: &dyn Fn(&mut Synth, &mut Note)| {
        let mut synth = band();
        let mut n = Note {
            pan: -1.0,
            ..note(beep(700.0, 0.03))
        };
        set(&mut synth, &mut n);
        synth.play(n);
        mix(&mut synth, 0.5)
    };
    let late = |sound: &[f32]| level(&sound[2 * frames(0.3)..2 * frames(0.4)]);
    // Dry and hard left: nothing on the right, and nothing once it is over.
    let dry = heard(&|_, _| {});
    assert!(loudest(&left(&dry)) > 0.01);
    assert_eq!(loudest(&right(&dry)), 0.0);
    assert!(late(&dry) < 1e-6);
    // Sent to the room, it rings on both sides; a longer room rings longer.
    let wet = heard(&|_, n| n.reverb = 0.8);
    assert!(loudest(&right(&wet)) > 1e-4 && late(&wet) > 1e-5);
    let long = heard(&|synth, n| {
        n.reverb = 0.8;
        synth.tune_room(Room { decay: 8.0, ..ROOM });
    });
    assert!(
        late(&long) > 1.5 * late(&wet),
        "{} in a long room, {} in a short",
        late(&long),
        late(&wet)
    );
    let none = heard(&|synth, n| {
        n.reverb = 0.8;
        synth.tune_room(Room { wet: 0.0, ..ROOM });
    });
    assert!(late(&none) < 1e-6, "a room turned down is not heard");
    // Echoed, it comes again after the echo's time.
    let echoed = heard(&|synth, n| {
        n.echo = 1.0;
        synth.set_echo(0.3, 0.4);
    });
    assert!(
        late(&echoed) > 1e-3,
        "the echo's repeat is {}",
        late(&echoed)
    );
    // Any echo time is taken.
    for seconds in [-1.0, 0.0, 1e-9, 500.0] {
        let out = heard(&|synth, n| {
            n.echo = 1.0;
            synth.set_echo(seconds, 0.5);
        });
        assert!(loudest(&out) < 1.0);
    }
}

#[test]
fn a_guitar_note_plays_through_its_parts_amp() {
    let string = Patch {
        freq: 110.0,
        bus: 1,
        string: StringLayer {
            amp: 1.0,
            t60: 2.0,
            bright: 0.7,
            buzz: 0.0,
            pos: 0.15,
        },
        ..Patch::SILENT
    };
    let play = |guitar: u8, pan: f32, reverb: f32| {
        let mut synth = band();
        synth.play(Note {
            guitar,
            pan,
            reverb,
            echo: 0.3,
            ..note(string)
        });
        mix(&mut synth, 0.2)
    };
    // The amp is before the pan: hard left, the right speaker is silent.
    let out = play(0, -1.0, 0.0);
    assert!(loudest(&left(&out)) > 0.01, "{}", loudest(&left(&out)));
    assert!(loudest(&right(&out)) < 1e-4, "{}", loudest(&right(&out)));
    // Centred, the near side is at full level: as loud as hard left.
    let middle = play(0, 0.0, 0.0);
    assert!((level(&left(&middle)) / level(&left(&out)) - 1.0).abs() < 0.2);
    // Each part has an amp of its own, a little different; a part past the
    // last shares one.
    assert_ne!(play(0, 0.0, 0.5), play(1, 0.0, 0.5));
    assert_eq!(play(1, 0.0, 0.5), play(1 + GUITARS as u8, 0.0, 0.5));
    // The amp rings on after the string is let go, then rests.
    let mut synth = band();
    synth.play(Note { ..note(string) });
    drop(mix(&mut synth, 0.1));
    synth.release_all();
    drop(mix(&mut synth, 0.1));
    assert_eq!(synth.sounding(), 0);
    drop(mix(&mut synth, 1.0));
    assert!(loudest(&mix(&mut synth, 0.05)) < 1e-3);
    // More drive is more gain.
    let mut clean = Synth::new(SR, ROOM, 0.0);
    let mut driven = Synth::new(SR, ROOM, 1.0);
    for synth in [&mut clean, &mut driven] {
        synth.play(Note {
            gain: 0.05,
            ..note(string)
        });
    }
    assert!(level(&mix(&mut driven, 0.2)) > 1.5 * level(&mix(&mut clean, 0.2)));
}

#[test]
fn a_new_piece_sets_the_room_and_the_master_where_they_are() {
    let mut synth = band();
    let other = Room {
        size: 2.5,
        decay: 4.0,
        tone: 2000.0,
        predelay: 0.03,
        wet: 0.6,
    };
    synth.set_room(other, 0.9);
    assert_eq!(synth.room, other);
    // Tuned, the room keeps the size and predelay it was built with.
    synth.tune_room(ROOM);
    assert_eq!(
        synth.room,
        Room {
            size: other.size,
            predelay: other.predelay,
            ..ROOM
        }
    );
    // A darker tone than any, or none: still a room.
    for tone in [0.0, 1e9, -5.0] {
        synth.tune_room(Room { tone, ..ROOM });
        synth.set_room(Room { tone, ..ROOM }, 2.0);
    }
    // The make-up gain is heard; the tape colours the sound.
    let heard = |gain: f32, tape: f32| {
        let mut synth = band();
        synth.set_master(gain, tape);
        assert_eq!(synth.master, gain);
        synth.play(Note {
            gain: 0.05,
            ..note(beep(500.0, 0.3))
        });
        mix(&mut synth, 0.3)
    };
    let plain = heard(1.0, 0.0);
    assert!(level(&heard(2.0, 0.0)) > 1.5 * level(&plain));
    for tape in [0.5, 1.0, 7.0] {
        let worn = heard(1.0, tape);
        assert_ne!(worn, plain);
        assert!(level(&worn) > 0.3 * level(&plain) && loudest(&worn) < 1.0);
    }
    assert_eq!(heard(1.0, -3.0), plain, "tape below none is none");

    // A song is taken, played and let go on the music thread.
    let mut out = vec![0.0; 2 * 3000];
    on_the_music_thread(|| {
        synth.set_room(other, 0.3);
        synth.tune_room(ROOM);
        synth.set_master(1.2, 0.5);
        synth.set_echo(0.25, 0.4);
        for k in 0..POLY as u32 + 10 {
            synth.begin_strike();
            let patch = Patch {
                bus: (k % 2) as u8,
                ..bar(100.0 + k as f32)
            };
            let n = Note {
                wait: k * 7,
                group: (k % 4) as u8,
                echo: 0.5,
                reverb: 0.5,
                ..note(patch)
            };
            synth.play(Note {
                guitar: k as u8,
                pan: k as f32 / 60.0 - 1.0,
                ..n
            });
        }
        synth.render(&mut out);
        synth.release_all();
        synth.render(&mut out);
    });
    all_finite(&out, "the band's mix");
}

fn run(voice: &mut Voice, count: usize) -> Vec<f32> {
    let mut out = vec![0.0; count];
    voice.render_mono(&mut out);
    out
}

#[test]
fn a_voice_is_live_from_its_start_to_the_end_of_its_sound() {
    let mut v = Voice::new(SR, 1);
    assert!(!v.live && v.weight() < 0.0);
    assert_eq!(loudest(&run(&mut v, 500)), 0.0);
    v.choke(0.01);
    assert!(!v.live);

    // A patch of nothing is silence, and over at once.
    v.start(Patch::SILENT, 0, 1.0, (1.0, 1.0), 0.0, 0);
    assert!(v.live);
    assert_eq!(loudest(&run(&mut v, frames(0.06))), 0.0);
    assert!(!v.live);

    // A note weighs its gain at first and less as it rings out.
    let patch = Patch {
        gain: 0.5,
        ..beep(400.0, 0.1)
    };
    v.start(patch, 100, 0.8, (1.0, 0.5), 0.25, 2);
    assert!((v.weight() - 0.4).abs() < 1e-6 && v.group == 2 && v.wait == 100);
    let (mut dry, mut wet) = (vec![0.0; 2 * 2000], vec![0.0; 2 * 2000]);
    v.render(&mut dry, &mut wet);
    all_finite(&dry, "a voice");
    assert_eq!(loudest(&dry[..200]), 0.0, "it waits its samples");
    assert!(loudest(&dry[200..]) > 0.01);
    // Panned and sent as it was started.
    for ([dl, dr], [wl, wr]) in dry.as_chunks::<2>().0.iter().zip(wet.as_chunks::<2>().0) {
        assert!((dr - dl * 0.5).abs() < 1e-7);
        assert!((wl - dl * 0.25).abs() < 1e-7 && (wr - dr * 0.25).abs() < 1e-7);
    }
    let weight = v.weight();
    assert!(weight > 0.0 && weight < 0.4);
    // Damped, it is the cheapest to take, fades over the time given, and
    // a second damping changes nothing.
    v.choke(0.01);
    let fading = v.weight();
    assert!(fading < 0.1 * weight);
    v.choke(5.0);
    let tail = run(&mut v, frames(0.012));
    assert!(
        !v.live && v.weight() < 0.0,
        "a voice damped over 10 ms still sounds after 12"
    );
    assert!(loudest(&tail[..100]) > 1e-3 && loudest(&tail[tail.len() - 60..]) == 0.0);

    // Undamped, it lasts as long as its patch can ring, and no longer.
    let lasts = 0.005 + 0.1 + 0.02 * 2.0 + 0.05;
    v.start(patch, 0, 0.8, (1.0, 1.0), 0.0, 0);
    drop(run(&mut v, frames(lasts) - 10));
    assert!(v.live);
    drop(run(&mut v, 20));
    assert!(!v.live);
    // One still waiting when it is damped never starts.
    v.start(patch, 50, 0.8, (1.0, 1.0), 0.0, 0);
    v.choke(0.01);
    assert!(!v.live);
    // The same seed's voice plays the same.
    let play = |seed: u32| {
        let mut v = Voice::new(SR, seed);
        let patch = Patch {
            noise: NoiseLayer {
                amp: 0.5,
                decay: 0.05,
                ..NoiseLayer::NONE
            },
            ..Patch::SILENT
        };
        v.start(patch, 0, 1.0, (1.0, 1.0), 0.0, 0);
        run(&mut v, 2000)
    };
    assert_eq!(play(4), play(4));
    assert_ne!(play(4), play(5));
}

#[test]
fn every_layer_of_a_patch_sounds_alone() {
    let tone = |wave: Wave| Tone {
        amp: 0.5,
        wave,
        hold: 0.2,
        cut: 3000.0,
        ..Tone::NONE
    };
    let noise = NoiseLayer {
        amp: 0.6,
        attack: 0.002,
        decay: 0.05,
        ..NoiseLayer::NONE
    };
    let string = StringLayer {
        amp: 1.0,
        t60: 1.0,
        ..StringLayer::NONE
    };
    let struck = Patch {
        freq: 300.0,
        ..Patch::SILENT
    }
    .with_modes(&[m(1.0, 1.0, 0.5)]);
    let layers: Vec<(&str, Patch)> = vec![
        ("a struck body", struck),
        (
            "a body with a crack",
            Patch {
                strike_noise: 1.0,
                mallet: 0.0005,
                ..struck
            },
        ),
        (
            "a body that glides down",
            Patch {
                glide: 2.0,
                glide_time: 0.05,
                ..struck
            },
        ),
        (
            "a body that glides up in no time",
            Patch {
                glide: 0.5,
                glide_time: 0.0,
                ..struck
            },
        ),
        (
            "a body with a rattle",
            Patch {
                rattle: 1.0,
                ..struck
            },
        ),
        (
            "a crack in no time",
            Patch {
                mallet: 0.0,
                strike_noise: 1.0,
                ..struck
            },
        ),
        (
            "noise",
            Patch {
                noise,
                ..Patch::SILENT
            },
        ),
        (
            "noise, band",
            Patch {
                noise: NoiseLayer {
                    pass: Pass::Band,
                    ..noise
                },
                ..Patch::SILENT
            },
        ),
        (
            "noise, high",
            Patch {
                noise: NoiseLayer {
                    pass: Pass::High,
                    ..noise
                },
                ..Patch::SILENT
            },
        ),
        (
            "claps",
            Patch {
                noise: NoiseLayer {
                    bursts: 4,
                    gap: 0.01,
                    ..noise
                },
                ..Patch::SILENT
            },
        ),
        (
            "grains",
            Patch {
                noise: NoiseLayer {
                    grain: 70.0,
                    ..noise
                },
                ..Patch::SILENT
            },
        ),
        (
            "noise with no times",
            Patch {
                noise: NoiseLayer {
                    attack: 0.0,
                    decay: 0.0,
                    ..noise
                },
                ..Patch::SILENT
            },
        ),
        (
            "a string",
            Patch {
                string,
                ..Patch::SILENT
            },
        ),
        (
            "a buzzing string",
            Patch {
                string: StringLayer {
                    buzz: 1.0,
                    pos: 0.0,
                    ..string
                },
                ..Patch::SILENT
            },
        ),
        (
            "a saw",
            Patch {
                tone: tone(Wave::Saw),
                ..Patch::SILENT
            },
        ),
        (
            "a square",
            Patch {
                tone: tone(Wave::Square),
                ..Patch::SILENT
            },
        ),
        (
            "a sine",
            Patch {
                tone: tone(Wave::Sine),
                ..Patch::SILENT
            },
        ),
        (
            "drawbars",
            Patch {
                tone: tone(Wave::Organ),
                ..Patch::SILENT
            },
        ),
        (
            "drawbars far up",
            Patch {
                freq: 9000.0,
                tone: tone(Wave::Organ),
                ..Patch::SILENT
            },
        ),
        (
            "twin saws",
            Patch {
                tone: Tone {
                    detune: 12.0,
                    ..tone(Wave::Saw)
                },
                ..Patch::SILENT
            },
        ),
        (
            "a wobbling sine",
            Patch {
                tone: Tone {
                    vib: 30.0,
                    vib_rate: 6.0,
                    ..tone(Wave::Sine)
                },
                ..Patch::SILENT
            },
        ),
        (
            "a vowel",
            Patch {
                tone: Tone {
                    vowel: Some(2.0),
                    ..tone(Wave::Saw)
                },
                ..Patch::SILENT
            },
        ),
        (
            "a filter that closes",
            Patch {
                tone: Tone {
                    fenv: 6.0,
                    fdecay: 0.0,
                    ..tone(Wave::Saw)
                },
                ..Patch::SILENT
            },
        ),
        (
            "a tone with no times",
            Patch {
                tone: Tone {
                    attack: 0.0,
                    hold: 0.0,
                    release: 0.0,
                    ..tone(Wave::Saw)
                },
                ..Patch::SILENT
            },
        ),
    ];
    for (what, patch) in layers {
        for freq in [patch.freq, 20.0, 15_000.0] {
            let mut v = Voice::new(SR, 9);
            v.start(Patch { freq, ..patch }, 0, 1.0, (1.0, 1.0), 0.0, 0);
            let out = run(&mut v, 3000);
            all_finite(&out, what);
            let top = loudest(&out);
            assert!(top < 8.0, "{what} at {freq} Hz peaks at {top}");
            if freq == patch.freq {
                assert!(top > 1e-3, "{what} is silent ({top})");
            }
        }
    }
    // A sine sounds its pitch.
    let mut v = Voice::new(SR, 9);
    v.start(
        Patch {
            freq: 500.0,
            tone: tone(Wave::Sine),
            ..Patch::SILENT
        },
        0,
        1.0,
        (1.0, 1.0),
        0.0,
        0,
    );
    let heard = rises(&run(&mut v, frames(0.1)));
    assert!(
        (49..=51).contains(&heard),
        "500 Hz for a tenth of a second rose {heard} times"
    );
}

#[test]
fn a_patch_takes_the_modes_it_has_room_for() {
    let many: Vec<Mode> = (1..=MODES + 5)
        .map(|k| m(k as f32, 1.0 / k as f32, 2.0))
        .collect();
    let full = Patch::SILENT.with_modes(&many);
    assert_eq!(full.modes.as_slice(), &many[..MODES]);
    let two = full.with_modes(&[m(9.0, 0.5, 0.1), m(7.0, 0.25, 0.2)]);
    assert_eq!(two.modes[..2], [m(9.0, 0.5, 0.1), m(7.0, 0.25, 0.2)]);
    assert_eq!(two.modes[2..], full.modes[2..], "the rest are as they were");
    assert_eq!(full.with_modes(&[]), full);
    // A hand on the head: every mode shorter, nothing else changed.
    let damped = full.damped(0.25);
    for (d, f) in damped.modes.iter().zip(full.modes) {
        assert_eq!((d.ratio, d.amp, d.t60), (f.ratio, f.amp, f.t60 * 0.25));
    }
    assert_eq!(
        Patch {
            modes: full.modes,
            ..damped
        },
        full
    );
    assert_eq!(
        m(2.0, 0.5, 1.5),
        Mode {
            ratio: 2.0,
            amp: 0.5,
            t60: 1.5
        }
    );
}

#[test]
fn a_plucked_string_is_in_tune_and_dies_away() {
    // A decay time as a pole: after that time, a thousandth is left.
    for (t60, sr) in [(0.01, 48_000.0), (1.0, 48_000.0), (5.0, 44_100.0)] {
        let r = t60_radius(t60, sr);
        assert!(r > 0.0 && r < 1.0);
        assert!((r.powf(t60 * sr) - 1e-3).abs() < 1e-4);
    }
    assert_eq!((t60_radius(0.0, SR), t60_radius(-1.0, SR)), (0.0, 0.0));

    let pluck = |freq: f32, t60: f32, buzz: f32, count: usize| {
        let mut string = Pluck::new(SR);
        string.pluck(
            freq,
            t60,
            0.8,
            buzz,
            |i, len| if i < len / 2 { 1.0 } else { -1.0 },
        );
        (0..count).map(|_| string.run()).collect::<Vec<f32>>()
    };
    for freq in [40.0, 82.4, 220.0, 440.0, 1000.0] {
        for buzz in [0.0, 0.6] {
            let out = pluck(freq, 2.0, buzz, frames(0.5));
            all_finite(&out, "a string");
            assert!(loudest(&out) <= 1.0);
            // Half a second holds few periods of a low string: count them
            // to within two.
            let heard = pitch(&out[..frames(if freq < 80.0 { 0.5 } else { 0.2 })]);
            assert!(
                (heard - freq).abs() < (0.06 * freq).max(4.5),
                "a string of {freq} Hz sounds {heard}"
            );
            let (early, late) = (level(&out[..4800]), level(&out[out.len() - 4800..]));
            assert!(early > 0.05 && late < early, "{early} then {late}");
        }
    }
    // A short string is gone when a long one still rings.
    let (short, long) = (pluck(220.0, 0.05, 0.0, 9600), pluck(220.0, 3.0, 0.0, 9600));
    assert!(level(&short[4800..]) < 0.01 * level(&long[4800..]));
    // Any pitch, decay, brightness and bridge is a string: lower than the
    // longest, it is the longest.
    for freq in [-10.0, 0.0, 1.0, 29.0, 30.0, 23_000.0, 1e9, f32::INFINITY] {
        for t60 in [0.0, 0.3, 1e6] {
            let mut string = Pluck::new(SR);
            let mut filled = 0;
            string.pluck(freq, t60, 5.0, -2.0, |_, len| {
                assert!((2..STRING_MAX).contains(&len));
                filled += 1;
                0.5
            });
            assert!(filled >= 2);
            string.tune(freq * 1.5, t60);
            let out: Vec<f32> = (0..4000).map(|_| string.run()).collect();
            all_finite(&out, "a string");
            assert!(
                loudest(&out) <= 1.0,
                "a string of {freq} Hz, {t60} s: {}",
                loudest(&out)
            );
        }
    }
    // Retuned while it rings, it sounds the new pitch.
    let mut string = Pluck::new(SR);
    string.pluck(
        200.0,
        3.0,
        0.8,
        0.0,
        |i, len| if i < len / 2 { 1.0 } else { -1.0 },
    );
    (0..2000).for_each(|_| {
        string.run();
    });
    string.tune(300.0, 3.0);
    (0..2000).for_each(|_| {
        string.run();
    });
    let out: Vec<f32> = (0..frames(0.2)).map(|_| string.run()).collect();
    let heard = rises(&out) as f32 * 5.0;
    assert!(
        (heard / 300.0 - 1.0).abs() < 0.05,
        "tuned to 300 Hz it sounds {heard}"
    );
}
