//! What the sequencer promises, held on a probe: an instrument of the
//! test's own that says when it was struck, with what and for how long,
//! and sounds a plain tone while its note lasts.
//!
//! Every render here runs where allocating or freeing fails the test
//! ([`run`]): the music thread allocates and frees nothing while it
//! renders, whatever the song does.

use super::*;
use assert_no_alloc::{assert_no_alloc, violation_count};
use instruments::Instrument;
use std::sync::Mutex;

/// The tempo most tests play at: 22,050 frames a beat, to the frame.
const BPM: f32 = 120.0;
const BEAT: usize = 22_050;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Strike {
    sound: Sound,
    loud: f32,
    /// How long it was told to last.
    frames: u64,
    /// The frames the probe had rendered when it was struck.
    at: u64,
}

struct Seen {
    strikes: Vec<Strike>,
    hushes: usize,
    rendered: u64,
}

type Watch = Arc<Mutex<Seen>>;

/// A tone of `hz` at a fifth of the note's loudness, for as long as the
/// note was told to last.
struct Probe {
    seen: Watch,
    left: u64,
    amp: f32,
    phase: f32,
    hz: f32,
    holds: bool,
}

impl Voice for Probe {
    fn strike(&mut self, sound: Sound, loud: f32, frames: u64) {
        (self.left, self.amp) = (frames, loud * 0.2);
        let mut seen = self.seen.lock().unwrap();
        let at = seen.rendered;
        // (Room was made for them: the music thread allocates nothing.)
        assert!(seen.strikes.len() < seen.strikes.capacity());
        seen.strikes.push(Strike {
            sound,
            loud,
            frames,
            at,
        });
    }

    fn render(&mut self, out: &mut [f32]) {
        let frames = out.as_chunks_mut::<2>().0;
        for [l, r] in frames.iter_mut() {
            if self.left > 0 {
                let x = self.amp * self.phase.sin();
                *l += x;
                *r += x;
                self.left -= 1;
            }
            self.phase =
                (self.phase + std::f32::consts::TAU * self.hz / SR) % std::f32::consts::TAU;
        }
        self.seen.lock().unwrap().rendered += frames.len() as u64;
    }

    fn hush(&mut self) {
        self.left = 0;
        self.seen.lock().unwrap().hushes += 1;
    }

    fn holds(&self) -> bool {
        self.holds
    }
}

fn probe_at(hz: f32, holds: bool) -> (Sounding, Watch) {
    let seen = Arc::new(Mutex::new(Seen {
        strikes: Vec::with_capacity(8192),
        hushes: 0,
        rendered: 0,
    }));
    let probe = Probe {
        seen: Arc::clone(&seen),
        left: 0,
        amp: 0.0,
        phase: 0.0,
        hz,
        holds,
    };
    (Sounding::Own(Box::new(probe)), seen)
}

const OPEN: Strip = Strip {
    level: 1.0,
    mute: false,
    solo: false,
};

/// A track on a probe, its strip open.
fn track(id: u64, notes: Vec<Note>, holds: bool) -> (Track, Watch) {
    let (sound, seen) = probe_at(1000.0, holds);
    (Track::new(id, sound, OPEN, notes.into()), seen)
}

fn note(at: u32, len: u32) -> Note {
    Note {
        at,
        len,
        sound: Sound::Pitch(60.0),
        loud: 1.0,
    }
}

/// A playing deck at [`BPM`] with `tracks`.
fn deck(bars: u32, tracks: Vec<Track>) -> Seq {
    let mut seq = Seq::new(BPM, bars);
    seq.playing = true;
    for t in tracks {
        assert!(seq.add(usize::MAX, t).is_none());
    }
    seq
}

/// Runs `work` as the music thread would: an allocation or a free inside
/// it fails the test. (The workspace builds `assert_no_alloc` to count and
/// warn, not to abort, so the count is what is asserted.)
fn unallocating<R>(work: impl FnOnce() -> R) -> R {
    let before = violation_count();
    let done = assert_no_alloc(work);
    let made = violation_count() - before;
    assert_eq!(made, 0, "{made} allocations or frees where none is allowed");
    done
}

#[test]
fn an_allocation_where_none_is_allowed_is_counted() {
    // What every other test here leans on: the guard does see one.
    let before = violation_count();
    let boxed = assert_no_alloc(|| Box::new(7u64));
    assert!(violation_count() > before, "an allocation went unseen");
    let before = violation_count();
    assert_no_alloc(|| drop(boxed));
    assert!(violation_count() > before, "a free went unseen");
    let before = violation_count();
    assert_eq!(unallocating(|| 2 + 2), 4);
    assert_eq!(violation_count(), before, "and plain work is not counted");
}

#[test]
#[should_panic(expected = "where none is allowed")]
fn a_render_that_allocates_fails_its_test() {
    struct Greedy;
    impl Voice for Greedy {
        fn strike(&mut self, _: Sound, _: f32, _: u64) {}
        fn render(&mut self, out: &mut [f32]) {
            let copy = out.to_vec();
            drop(copy);
        }
        fn hush(&mut self) {}
    }
    let greedy = Track::new(
        1,
        Sounding::Own(Box::new(Greedy)),
        OPEN,
        Arc::from(Vec::new()),
    );
    run(&mut deck(1, vec![greedy]), 64);
}

/// Renders `frames`, `chunk` at a time, where allocating fails the test.
fn run_by(seq: &mut Seq, frames: usize, chunk: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; frames * 2];
    for piece in out.chunks_mut(chunk * 2) {
        unallocating(|| seq.render(piece));
    }
    out
}

fn run(seq: &mut Seq, frames: usize) -> Vec<f32> {
    run_by(seq, frames, 256)
}

fn strikes(seen: &Watch) -> Vec<Strike> {
    seen.lock().unwrap().strikes.clone()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

/// Frames `from..to` of a stereo buffer.
fn span(out: &[f32], from: usize, to: usize) -> &[f32] {
    &out[from * 2..to * 2]
}

/// Numbers below `below`, the same every run.
struct Lot(u64);

impl Lot {
    fn draw(&mut self, below: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as u32) % below.max(1)
    }
}

// ---- when notes start ----

#[test]
fn every_note_starts_on_the_frame_its_tick_falls_on_as_it_was_written() {
    let mut lot = Lot(3);
    let mut at = 0;
    let mut notes = Vec::new();
    while at < 8 * TICKS {
        notes.push(Note {
            at,
            len: 1 + lot.draw(400),
            sound: Sound::Stroke(30.0 + lot.draw(60) as f32, lot.draw(3) as u8),
            loud: 0.1 + lot.draw(9) as f32 * 0.1,
        });
        // From one tick (23 frames) to most of a beat apart.
        at += 1 + lot.draw(700);
    }
    let (t, seen) = track(1, notes.clone(), false);
    let mut seq = deck(2, vec![t]);
    run(&mut seq, 8 * BEAT);
    let struck = strikes(&seen);
    assert_eq!(struck.len(), notes.len(), "every note, once");
    for (s, n) in struck.iter().zip(&notes) {
        let exact = f64::from(n.at) / f64::from(TICKS) * BEAT as f64;
        let late = s.at as f64 - exact;
        assert!(
            (-0.01..1.0).contains(&late),
            "tick {}: {late} frames late",
            n.at
        );
        assert_eq!((s.sound, s.loud), (n.sound, n.loud));
        let lasts = (f64::from(n.len) / f64::from(TICKS) * BEAT as f64).max(64.0) as u64;
        assert_eq!(s.frames, lasts, "tick {}: as long as written", n.at);
    }
    // And the deck's own account of them is the same.
    let logged: Vec<Struck> = seq.struck(0).collect();
    assert_eq!(seq.logged as usize, notes.len());
    for (l, n) in logged
        .iter()
        .zip(notes.iter().skip(notes.len() - logged.len()))
    {
        let beat = f64::from(n.at) / f64::from(TICKS);
        assert_eq!(
            (l.track, l.sound, l.loud, l.beat),
            (1, n.sound, n.loud, beat)
        );
    }
}

#[test]
fn a_song_plays_the_same_however_its_frames_are_asked_for() {
    let build = || {
        let mut lot = Lot(11);
        let notes: Vec<Note> = (0..60).map(|i| note(i * 97 + lot.draw(40), 200)).collect();
        let (t, seen) = track(1, notes.clone(), false);
        let mut song_track = song::Track::new(2, "pad", Instrument::Patch("darkpad"));
        song_track.clips.push(song::Clip {
            at: 0,
            bars: 2,
            notes: notes.iter().step_by(5).copied().collect(),
            frozen: false,
        });
        let mut seq = deck(2, vec![t]);
        seq.looping = true;
        assert!(seq.put(1, &song_track));
        (seq, seen)
    };
    let frames = 2 * BEAT;
    let (mut seq, seen) = build();
    let whole = run_by(&mut seq, frames, frames);
    let want = strikes(&seen);
    assert!(want.len() > 10, "{} strikes", want.len());
    assert!(rms(&whole) > 1e-3, "it sounds");
    for chunk in [1, 7, 256, 257, 1000] {
        let (mut seq, seen) = build();
        let got = run_by(&mut seq, frames, chunk);
        assert_eq!(
            strikes(&seen),
            want,
            "{chunk} frames at a time: the same strikes"
        );
        assert!(got == whole, "{chunk} frames at a time: the same samples");
    }
}

#[test]
fn crowded_notes_start_within_a_grain_and_a_render_is_cut_into_bounded_pieces() {
    // At 400 beats a minute a tick is under 7 frames: closer than the grain.
    let notes: Vec<Note> = (0..800).map(|i| note(i, 1)).collect();
    let (t, seen) = track(1, notes, false);
    let mut seq = deck(1, vec![t]);
    seq.bpm = 400.0;
    let per_tick = 60.0 / 400.0 * f64::from(SR) / f64::from(TICKS);
    let mut out = vec![0.0f32; 2 * 500];
    for _ in 0..10 {
        unallocating(|| seq.render(&mut out));
        // A note every 7 frames: nearly a piece a grain, never more, and
        // a note or two a piece.
        let most = 500 / GRAIN + 2;
        assert!(
            seq.pieces > 40 && seq.pieces <= most,
            "{} pieces for 500 frames",
            seq.pieces
        );
        assert!(
            seq.started >= seq.pieces && seq.started <= 2 * most,
            "{} notes started",
            seq.started
        );
    }
    let struck = strikes(&seen);
    let due = (5000.0 / per_tick) as usize;
    assert!(
        struck.len() >= due - 2 && struck.len() <= due + 1,
        "{} of {due} due",
        struck.len()
    );
    for (i, s) in struck.iter().enumerate() {
        let late = s.at as f64 - i as f64 * per_tick;
        assert!(
            (-0.01..GRAIN as f64 + 1.0).contains(&late),
            "note {i}: {late} frames late"
        );
    }
}

#[test]
fn a_track_starts_a_bounded_number_of_notes_at_one_moment() {
    let mut notes: Vec<Note> = (0..40).map(|_| note(0, 100)).collect();
    notes.push(note(TICKS, 100));
    let (t, seen) = track(1, notes, false);
    let mut seq = deck(1, vec![t]);
    run_by(&mut seq, GRAIN, GRAIN);
    assert_eq!(
        (seq.pieces, seq.started),
        (1, AT_ONCE),
        "the pile's share, in one piece"
    );
    run(&mut seq, 2 * BEAT - GRAIN);
    let struck = strikes(&seen);
    assert_eq!(
        struck.len(),
        AT_ONCE + 1,
        "the rest of the pile is passed over"
    );
    assert_eq!(
        struck.last().map(|s| s.at),
        Some(BEAT as u64),
        "and the next note is on time"
    );
}

#[test]
fn the_deck_remembers_the_last_notes_it_started_and_no_more() {
    let notes: Vec<Note> = (0..300).map(|i| note(i * 10, 5)).collect();
    let (t, _) = track(9, notes, false);
    let mut seq = deck(1, vec![t]);
    assert_eq!(seq.struck(0).count(), 0);
    run(&mut seq, 4 * BEAT);
    assert_eq!(seq.logged, 300);
    let all: Vec<Struck> = seq.struck(0).collect();
    assert_eq!(all.len(), LOG, "the oldest are forgotten");
    let beats: Vec<f64> = all.iter().map(|s| s.beat).collect();
    let want: Vec<f64> = (300 - LOG as u32..300)
        .map(|i| f64::from(i * 10) / f64::from(TICKS))
        .collect();
    assert_eq!(beats, want, "oldest first");
    assert_eq!(
        seq.struck(290).count(),
        10,
        "only those after the ones already seen"
    );
    assert_eq!(seq.struck(300).count(), 0);
    assert_eq!(seq.struck(u64::MAX).count(), 0);
}

// ---- the song's end ----

#[test]
fn a_song_being_made_stops_at_its_end_and_lets_go_of_what_sounds() {
    let (t, seen) = track(1, vec![note(0, 100), note(3 * TICKS, 8 * TICKS)], false);
    let mut seq = deck(1, vec![t]);
    assert_eq!(seq.end(), 4.0);
    assert_eq!(length(&seq), 2.0);
    let out = run(&mut seq, 3 * 4 * BEAT / 2);
    assert!(!seq.playing);
    assert!(
        (seq.beat - 4.0).abs() < 1e-6,
        "it rests on its last beat: {}",
        seq.beat
    );
    assert_eq!(strikes(&seen).len(), 2);
    assert_eq!(
        seen.lock().unwrap().hushes,
        1,
        "the note held past the end is let go"
    );
    assert!(
        rms(span(&out, 3 * BEAT + 2000, 4 * BEAT)) > 1e-3,
        "it played to the end"
    );
    assert!(
        peak(span(&out, 4 * BEAT + 4000, 6 * BEAT)) < 1e-4,
        "and no further"
    );
    // Stopped, it renders silence and stays where it is.
    let after = run(&mut seq, 1000);
    assert!(after.iter().all(|s| *s == 0.0));
    assert!((seq.beat - 4.0).abs() < 1e-6);
    assert_eq!(seq.tracks[0].meter, 0.0);
}

#[test]
fn a_games_music_comes_round_and_every_round_lasts_its_bars_to_the_frame() {
    let (t, seen) = track(1, vec![note(0, 100), note(2 * TICKS, 100)], false);
    let mut seq = deck(1, vec![t]);
    seq.looping = true;
    // A tempo whose beat is no whole number of frames.
    seq.bpm = 133.0;
    let round = 4.0 * 60.0 / 133.0 * f64::from(SR);
    run(&mut seq, (round * 6.3) as usize);
    assert!(seq.playing && (0.0..4.0).contains(&seq.beat));
    let struck = strikes(&seen);
    assert_eq!(struck.len(), 13);
    for (i, s) in struck.iter().enumerate() {
        let exact = (i / 2) as f64 * round + (i % 2) as f64 * round / 2.0;
        let late = s.at as f64 - exact;
        assert!(
            (-0.01..1.0).contains(&late),
            "strike {i}: {late} frames late"
        );
    }
    assert_eq!(
        seen.lock().unwrap().hushes,
        0,
        "what rings goes on ringing over the turn"
    );
}

#[test]
fn a_song_of_no_bars_and_a_tempo_that_is_no_tempo_do_not_hang_or_spoil_the_sound() {
    for looping in [false, true] {
        let (t, seen) = track(1, vec![note(0, 100)], false);
        let mut seq = deck(0, vec![t]);
        seq.looping = looping;
        let out = run(&mut seq, 2000);
        assert!(!seq.playing, "there is nothing to play");
        assert!(out.iter().all(|s| *s == 0.0));
        assert!(strikes(&seen).is_empty());
        assert_eq!(length(&seq), 0.0);
    }
    for bpm in [0.0, -120.0, f32::NAN, f32::INFINITY, 1e9] {
        let (t, _) = track(1, vec![note(0, 100)], false);
        let mut seq = deck(1, vec![t]);
        (seq.bpm, seq.looping) = (bpm, true);
        let out = run(&mut seq, 3000);
        assert!(out.iter().all(|s| s.is_finite()), "{bpm} bpm");
        assert!(length(&seq).is_finite());
    }
}

// ---- strips, places and sends ----

/// Three probes playing one long note each; `set` arranges their strips.
fn meters(set: impl FnOnce(&mut Seq)) -> [f32; 3] {
    let tracks = (1..=3).map(|id| track(id, vec![note(0, 4 * TICKS)], false).0);
    let mut seq = deck(1, tracks.collect());
    set(&mut seq);
    run(&mut seq, 4000);
    [
        seq.tracks[0].meter,
        seq.tracks[1].meter,
        seq.tracks[2].meter,
    ]
}

#[test]
fn a_strip_sets_how_loud_its_track_is_and_mute_and_solo_who_is_heard() {
    // The probe's tone peaks at 0.2.
    let near = |a: f32, b: f32| (a - b).abs() < 0.004;
    let m = meters(|_| {});
    assert!(m.iter().all(|x| near(*x, 0.2)), "{m:?}");
    let m = meters(|s| {
        s.strip(1).unwrap().level = 0.5;
        s.tracks[1].trim = 0.25;
        s.strip(3).unwrap().mute = true;
    });
    assert!(near(m[0], 0.1) && near(m[1], 0.05) && m[2] == 0.0, "{m:?}");
    let m = meters(|s| s.strip(2).unwrap().solo = true);
    assert!(m[0] == 0.0 && near(m[1], 0.2) && m[2] == 0.0, "{m:?}");
    let m = meters(|s| {
        s.strip(1).unwrap().solo = true;
        s.strip(3).unwrap().solo = true;
        s.strip(3).unwrap().mute = true;
    });
    assert!(
        near(m[0], 0.2) && m[1] == 0.0 && m[2] == 0.0,
        "mute wins over solo: {m:?}"
    );
    let mut seq = deck(1, Vec::new());
    assert!(seq.strip(1).is_none());
}

#[test]
fn a_track_is_as_loud_wherever_it_sits_and_all_to_one_side_at_the_edge() {
    let sides = |pan: f32| {
        let (mut t, _) = track(1, vec![note(0, 4 * TICKS)], false);
        t.pan = pan;
        let mut seq = deck(1, vec![t]);
        let out = run(&mut seq, BEAT);
        let (l, r): (Vec<f32>, Vec<f32>) = out.chunks(2).skip(4000).map(|f| (f[0], f[1])).unzip();
        (rms(&l), rms(&r))
    };
    let (ml, mr) = sides(0.0);
    assert!((ml - mr).abs() < 1e-6 && ml > 0.05);
    let middle = ml * ml + mr * mr;
    for pan in [-1.0, -0.5, 0.3, 1.0, 9.0] {
        let (l, r) = sides(pan);
        let power = l * l + r * r;
        assert!(
            (power / middle - 1.0).abs() < 0.02,
            "pan {pan}: power {power} for {middle}"
        );
        if pan <= -1.0 {
            assert!(r < 1e-6 && l > mr, "pan {pan}: {l} {r}");
        } else if pan >= 1.0 {
            assert!(l < 1e-6 && r > ml, "pan {pan}: {l} {r}");
        } else {
            assert_eq!(l > r, pan < 0.0, "pan {pan}: {l} {r}");
        }
    }
}

#[test]
fn a_soft_passage_stays_as_soft_as_it_is_played() {
    let level = |loud: f32| {
        let n = Note {
            loud,
            ..note(0, 4 * TICKS)
        };
        let (t, _) = track(1, vec![n], false);
        let out = run(&mut deck(1, vec![t]), BEAT);
        rms(span(&out, 4000, BEAT))
    };
    let (soft, twice) = (level(0.1), level(0.2));
    // The probe's tone at 0.02: the master rides nothing.
    assert!((soft / (0.02 / SQRT_2) - 1.0).abs() < 0.1, "{soft}");
    assert!((twice / soft - 2.0).abs() < 0.05, "{twice} for {soft}");
}

#[test]
fn the_loudest_band_leaves_under_the_ceiling() {
    let tracks = (1..=12).map(|id| {
        let notes = (0..16).map(|i| Note {
            loud: 4.0,
            ..note(i * TICKS / 4, TICKS)
        });
        track(id, notes.collect(), false).0
    });
    let mut seq = deck(1, tracks.collect());
    let out = run(&mut seq, 4 * BEAT);
    assert!(peak(&out) <= 0.9, "peak {}", peak(&out));
    assert!(rms(&out) > 0.1, "and it is loud: {}", rms(&out));
}

/// A short note sent to the room and the echo as said; the sound left
/// between a second and a second and a half after it.
fn tail(room: f32, space: f32, echo: f32) -> f32 {
    let (mut t, _) = track(1, vec![note(0, 200)], false);
    t.room = room;
    let mut seq = deck(2, vec![t]);
    seq.space = space;
    seq.set_bus(song::Bus {
        echo,
        ..song::Bus::default()
    });
    let out = run(&mut seq, 3 * BEAT);
    rms(span(&out, 2 * BEAT, 3 * BEAT))
}

#[test]
fn only_what_a_track_sends_reaches_the_room_and_the_echo() {
    assert!(tail(0.0, 1.0, 1.0) < 1e-6, "nothing sent, nothing rings");
    assert!(tail(0.5, 1.0, 0.0) > 1e-4, "the room rings on");
    assert!(tail(0.5, 0.0, 0.0) < 1e-6, "dry, the room is not heard");
    assert!(tail(0.5, 0.0, 1.0) > 1e-4, "the echo repeats what was sent");
}

#[test]
fn the_bus_is_kept_in_bounds_and_the_echo_follows_the_tempo() {
    let mut seq = Seq::new(BPM, 1);
    let bus = |lofi, echo, level| song::Bus { lofi, echo, level };
    let nan = f32::NAN;
    for (given, kept) in [
        (bus(0.3, 0.6, 2.0), bus(0.3, 0.6, 2.0)),
        (bus(-1.0, -1.0, -1.0), bus(0.0, 0.0, 0.0)),
        (bus(7.0, 7.0, 7.0), bus(1.0, 1.0, 4.0)),
        (bus(nan, nan, nan), bus(0.0, 0.0, 1.0)),
        (
            bus(f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY),
            bus(0.0, 0.0, 1.0),
        ),
    ] {
        unallocating(|| seq.set_bus(given));
        assert_eq!(seq.bus, kept, "{given:?}");
        // Whatever the bus says, the echo dies away: it keeps under
        // all of what it repeats, and more of it the more echo is asked.
        let keeps = seq.echo.feedback;
        assert!((0.0..0.9).contains(&keeps), "{given:?}: keeps {keeps}");
        assert_eq!(keeps > 0.3, kept.echo > 0.5, "{given:?}: keeps {keeps}");
    }
    // A dotted eighth at the tempo played, whoever sets the tempo, within
    // what the echo's line holds.
    for (bpm, seconds) in [
        (120.0, 0.375),
        (60.0, 0.75),
        (90.0, 0.5),
        (1.0, 1.9),
        (0.0, 1.9),
        (6000.0, 0.05),
    ] {
        seq.bpm = bpm;
        run(&mut seq, 16);
        assert!(
            (seq.echo.time - seconds * SR).abs() < 0.5,
            "{bpm} bpm: {} frames",
            seq.echo.time
        );
    }
}

#[test]
fn the_bus_level_scales_the_band_and_its_tape_darkens_the_top() {
    let played = |bus: song::Bus, hz: f32| {
        let (sound, _) = probe_at(hz, false);
        let n = Note {
            loud: 0.25,
            ..note(0, 4 * TICKS)
        };
        let mut seq = deck(1, vec![Track::new(1, sound, OPEN, vec![n].into())]);
        seq.set_bus(bus);
        let out = run(&mut seq, BEAT);
        rms(span(&out, 6000, BEAT))
    };
    let plain = song::Bus::default();
    let as_made = played(plain, 1000.0);
    let half = played(
        song::Bus {
            level: 0.5,
            ..plain
        },
        1000.0,
    );
    let none = played(
        song::Bus {
            level: 0.0,
            ..plain
        },
        1000.0,
    );
    assert!((half / as_made - 0.5).abs() < 0.02, "{half} for {as_made}");
    assert!(none < 1e-9);
    let (bright, dark) = (
        played(plain, 9000.0),
        played(song::Bus { lofi: 1.0, ..plain }, 9000.0),
    );
    assert!(
        dark < 0.8 * bright,
        "9 kHz through the tape: {dark} for {bright}"
    );
}

#[test]
fn numbers_that_are_not_numbers_on_a_track_or_the_deck_do_not_reach_the_mix() {
    let wild = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    for bad in wild {
        for field in 0..5 {
            let (mut spoiled, _) = track(1, vec![note(0, 4 * TICKS)], false);
            let (sound_track, _) = track(2, vec![note(0, 4 * TICKS)], false);
            let mut seq = deck(1, vec![sound_track]);
            match field {
                0 => spoiled.pan = bad,
                1 => spoiled.room = bad,
                2 => spoiled.trim = bad,
                3 => spoiled.strip.level = bad,
                _ => seq.space = bad,
            }
            seq.add(0, spoiled);
            let out = run(&mut seq, 2000);
            assert!(out.iter().all(|s| s.is_finite()), "field {field} = {bad}");
            // Put right, the band is heard again: nothing it plays
            // through kept the bad number.
            seq.space = 1.0;
            drop(seq.remove(1));
            let out = run(&mut seq, 4000);
            assert!(rms(span(&out, 2000, 4000)) > 0.05, "field {field} = {bad}");
        }
    }
}

// ---- sleeping and waking ----

#[test]
fn a_track_shut_for_a_second_sleeps_and_costs_nothing_until_its_strip_opens() {
    let beats = (0..16).map(|i| note(i * TICKS, 100)).collect();
    let (t, seen) = track(1, beats, false);
    let mut seq = deck(4, vec![t]);
    seq.looping = true;
    seq.strip(1).unwrap().mute = true;
    // Shut but awake, it plays on unheard: opened, it would be mid-phrase.
    let out = run(&mut seq, SLEEP as usize);
    assert!(out.iter().all(|s| *s == 0.0));
    assert_eq!(strikes(&seen).len(), 2);
    assert_eq!(seen.lock().unwrap().hushes, 0);
    // Asleep: let go once, no more notes started.
    run(&mut seq, BEAT);
    assert_eq!(seen.lock().unwrap().hushes, 1);
    let started = strikes(&seen).len();
    assert_eq!(started, 2, "the third beat came after it slept");
    let logged = seq.logged;
    // What it let go of still fades, unheard: it is rendered a while yet.
    let fading = seen.lock().unwrap().rendered;
    let out = run(&mut seq, 1000);
    assert_eq!(seen.lock().unwrap().rendered, fading + 1000);
    assert!(out.iter().all(|s| *s == 0.0));
    // Having let go, it is no longer rendered at all.
    run(&mut seq, LET_GO as usize);
    let rendered = seen.lock().unwrap().rendered;
    run(&mut seq, 2 * BEAT);
    assert_eq!(seen.lock().unwrap().rendered, rendered);
    assert_eq!((strikes(&seen).len(), seq.logged), (started, logged));
    assert_eq!(seq.tracks[0].meter, 0.0);

    // Opened between two notes, a struck instrument waits for its next.
    run(&mut seq, 5000);
    let now = seen.lock().unwrap().rendered;
    seq.strip(1).unwrap().mute = false;
    run(&mut seq, 100);
    assert_eq!(strikes(&seen).len(), started, "waking is not a hit");
    run(&mut seq, BEAT);
    let woke = strikes(&seen);
    assert_eq!(woke.len(), started + 1);
    assert!(woke[started].at - now <= BEAT as u64);
    assert!(seq.tracks[0].meter > 0.1);
}

#[test]
fn a_track_shut_by_anothers_solo_or_a_closed_fader_sleeps_the_same() {
    for how in 0..2 {
        let (a, seen) = track(1, vec![note(0, 100)], false);
        let (b, _) = track(2, Vec::new(), false);
        let mut seq = deck(4, vec![a, b]);
        match how {
            0 => seq.strip(2).unwrap().solo = true,
            _ => seq.strip(1).unwrap().level = 0.0,
        }
        run(&mut seq, SLEEP as usize + 600);
        assert_eq!(seen.lock().unwrap().hushes, 1, "case {how}");
    }
}

#[test]
fn woken_an_instrument_that_holds_its_notes_sounds_what_is_left_of_them() {
    let drum = Note {
        sound: Sound::Drum(0, 0.0),
        ..note(0, 16 * TICKS)
    };
    // Over by the time it wakes; still sounding then; a drum; not begun yet.
    let notes = vec![
        note(0, TICKS),
        note(0, 12 * TICKS),
        drum,
        note(15 * TICKS, TICKS),
    ];
    let (t, seen) = track(1, notes, true);
    let mut seq = deck(4, vec![t]);
    seq.strip(1).unwrap().mute = true;
    run(&mut seq, 6 * BEAT);
    assert_eq!(
        strikes(&seen).len(),
        3,
        "the three at the start, before it slept"
    );
    seq.strip(1).unwrap().mute = false;
    run(&mut seq, 256);
    let struck = strikes(&seen);
    assert_eq!(struck.len(), 4, "the held note alone is sounded again");
    let again = struck[3];
    assert_eq!(again.sound, Sound::Pitch(60.0));
    let left = 6.0 * BEAT as f64;
    assert!(
        (again.frames as f64 - left).abs() < 300.0,
        "{} frames of {left} left",
        again.frames
    );
    assert!(seq.tracks[0].meter > 0.1, "and is heard at once");
}

#[test]
fn a_note_held_over_the_rounds_turn_is_sounded_again_in_the_next_round() {
    // From the last beat of a one-bar round, three beats long.
    let (t, seen) = track(1, vec![note(3 * TICKS, 3 * TICKS)], true);
    let mut seq = deck(1, vec![t]);
    seq.looping = true;
    seq.strip(1).unwrap().mute = true;
    // Into the second round's second beat: asleep since the first's third.
    run(&mut seq, 5 * BEAT);
    assert!(strikes(&seen).is_empty(), "asleep before its note came");
    seq.strip(1).unwrap().mute = false;
    run(&mut seq, 256);
    let struck = strikes(&seen);
    assert_eq!(struck.len(), 1);
    let left = BEAT as f64;
    assert!(
        (struck[0].frames as f64 - left).abs() < 300.0,
        "{} frames of {left}",
        struck[0].frames
    );

    // In its first round there is no round before to hold a note over.
    let (t, seen) = track(1, vec![note(3 * TICKS, 3 * TICKS)], true);
    let mut seq = deck(1, vec![t]);
    seq.looping = true;
    seq.strip(1).unwrap().mute = true;
    run(&mut seq, 5 * BEAT / 2);
    seq.strip(1).unwrap().mute = false;
    run(&mut seq, 256);
    assert!(strikes(&seen).is_empty());
}

/// A deck with one track of the rack's `patch` playing `notes`, shut.
fn racked(patch: &'static str, notes: Vec<Note>) -> Seq {
    let mut t = song::Track::new(1, patch, Instrument::Patch(patch));
    t.strip = Strip { mute: true, ..OPEN };
    t.clips.push(song::Clip {
        at: 0,
        bars: 4,
        notes: notes.into(),
        frozen: false,
    });
    let mut seq = Seq::new(BPM, 4);
    seq.playing = true;
    assert!(seq.put(0, &t), "the rack has a channel free");
    seq
}

#[test]
fn on_the_rack_a_pad_woken_sounds_the_note_begun_while_it_slept_and_a_kit_nothing() {
    // One long note from the fourth beat: the track has slept a beat by then.
    let mut pad = racked("darkpad", vec![note(3 * TICKS, 12 * TICKS)]);
    let quiet = run(&mut pad, 5 * BEAT);
    assert!(quiet.iter().all(|s| *s == 0.0));
    pad.strip(1).unwrap().mute = false;
    let out = run(&mut pad, BEAT);
    assert!(
        rms(&out) > 1e-4 && pad.tracks[0].meter > 0.0,
        "the pad is heard: {}",
        rms(&out)
    );

    let hit = Note {
        sound: Sound::Drum(0, 0.0),
        ..note(3 * TICKS, 12 * TICKS)
    };
    let mut kit = racked("kit", vec![hit]);
    run(&mut kit, 5 * BEAT);
    kit.strip(1).unwrap().mute = false;
    let out = run(&mut kit, BEAT);
    assert!(
        peak(&out) < 1e-6,
        "a drum woken is not hit again: {}",
        peak(&out)
    );
}

// ---- tracks coming, going and written again ----

#[test]
fn notes_written_again_play_from_where_the_song_is_and_the_old_come_back() {
    let old: Arc<[Note]> = vec![note(0, 100), note(TICKS, 100), note(2 * TICKS, 100)].into();
    let (sound, seen) = probe_at(1000.0, false);
    let mut seq = deck(1, vec![Track::new(1, sound, OPEN, Arc::clone(&old))]);
    run(&mut seq, BEAT + BEAT / 2);
    assert_eq!(strikes(&seen).len(), 2);

    let new: Arc<[Note]> = vec![note(0, 100), note(TICKS + 10, 100), note(3 * TICKS, 100)].into();
    let mut back = None;
    unallocating(|| back = seq.write(1, Arc::clone(&new)));
    assert!(
        Arc::ptr_eq(&back.unwrap(), &old),
        "to be dropped by who wrote"
    );
    assert!(Arc::ptr_eq(seq.notes(1).unwrap(), &new));
    run(&mut seq, 2 * BEAT);
    let struck = strikes(&seen);
    assert_eq!(struck.len(), 3, "only the new note still to come is played");
    assert_eq!(struck[2].at, 3 * BEAT as u64);

    // No such track: the notes themselves come back.
    let lost: Arc<[Note]> = vec![note(0, 1)].into();
    let sent = Arc::clone(&lost);
    let back = unallocating(|| seq.write(77, sent));
    assert!(Arc::ptr_eq(&back.unwrap(), &lost), "not freed on the deck");
    assert!(seq.notes(77).is_none());
}

#[test]
fn a_track_added_mid_song_plays_on_from_there_and_one_removed_comes_back() {
    let (a, _) = track(1, Vec::new(), false);
    let mut seq = deck(2, vec![a]);
    run(&mut seq, 2 * BEAT + 10);
    let beats = (0..8).map(|i| note(i * TICKS, 100)).collect();
    let (b, seen) = track(2, beats, false);
    seq.add(0, b);
    let (c, _) = track(3, Vec::new(), false);
    seq.add(99, c);
    let order: Vec<u64> = seq.tracks.iter().map(|t| t.id).collect();
    assert_eq!(order, [2, 1, 3], "each where it was put, or last");
    run(&mut seq, 2 * BEAT);
    let struck = strikes(&seen);
    assert_eq!(
        struck.len(),
        2,
        "beats three and four, not the ones gone by"
    );
    assert_eq!(struck[0].at, BEAT as u64 - 10);

    let mut gone = None;
    unallocating(|| gone = seq.remove(2));
    let (track, rig) = gone.expect("it was there");
    assert_eq!(track.id, 2);
    assert!(
        rig.is_none(),
        "a voice of its own leaves nothing on the rack"
    );
    assert!(seq.remove(2).is_none());
    run(&mut seq, BEAT);
    assert_eq!(strikes(&seen).len(), 2, "taken out, it plays no more");
}

#[test]
fn every_instrument_in_the_list_plays_every_stroke_on_a_voice_of_its_own_without_allocating() {
    let all = Instrument::all();
    assert!(all.len() >= 40, "{} instruments", all.len());
    assert!(all.iter().any(|i| i.rack().is_some()) && all.iter().any(|i| i.rack().is_none()));
    let mut seq = Seq::new(480.0, 1);
    (seq.playing, seq.looping) = (true, true);
    for (i, instrument) in all.iter().enumerate() {
        let name = instrument.name();
        // Every stroke it has by name and one past them, a plain pitch,
        // a drum and a drum no kit has.
        let strokes = instrument.strokes().len() as u8;
        let mut sounds: Vec<Sound> = (0..=strokes)
            .map(|k| Sound::Stroke(52.0 + f32::from(k), k))
            .collect();
        sounds.extend([
            Sound::Pitch(64.0),
            Sound::Drum(1, 0.0),
            Sound::Drum(250, -3.0),
        ]);
        let step = 4 * TICKS / sounds.len() as u32;
        let notes: Arc<[Note]> = sounds
            .iter()
            .enumerate()
            .map(|(k, sound)| Note {
                at: k as u32 * step,
                len: step,
                sound: *sound,
                loud: 0.9,
            })
            .collect();
        // Made off the deck, as a playing deck takes a track.
        let voice = instrument
            .voice(3 + i as u32)
            .unwrap_or_else(|| panic!("{name} has no voice"));
        let id = i as u64 + 1;
        seq.seek(0.0);
        let before = seq.logged;
        drop(seq.add(0, Track::new(id, Sounding::Own(voice), OPEN, notes)));
        // The bar (half a second) and a little of the next round.
        let out = run(&mut seq, 22_050 + 2000);
        assert!(out.iter().all(|s| s.is_finite()), "{name}");
        assert!(peak(&out) > 1e-4, "{name} is heard: {}", peak(&out));
        assert!(
            seq.logged - before >= sounds.len() as u64,
            "{name}: every note started"
        );
        unallocating(|| seq.hush());
        let let_go = run(&mut seq, 64);
        assert!(let_go.iter().all(|s| s.is_finite()), "{name}");
        let gone = unallocating(|| seq.remove(id));
        assert!(gone.is_some());
    }
}

/// The kinds of instrument a track sounds on: a voice of the rack, voices
/// of their own (plucked and held), one of wheels' modelled ones.
fn kinds() -> [Instrument; 4] {
    let modelled = Instrument::named("struck marimba").expect("a modelled instrument");
    assert!(matches!(modelled, Instrument::Model(_)));
    let kinds = [
        Instrument::Patch("marimba"),
        Instrument::Keys(instruments::storm::Keys::Harpsichord),
        Instrument::Pads(instruments::storm::PadKind::Dark),
        modelled,
    ];
    assert!(kinds[0].rack().is_some() && kinds[1..].iter().all(|k| k.rack().is_none()));
    kinds
}

/// A song of `bars` bars with one track of `instrument`, playing a C of
/// half a beat on each of `beats` at its loudness.
fn solo_song(instrument: Instrument, bars: usize, beats: &[(u32, f32)]) -> Song {
    let mut t = song::Track::new(1, "solo", instrument);
    (t.pan, t.room, t.strip) = (0.0, 0.0, OPEN);
    t.clips.push(song::Clip {
        at: 0,
        bars: bars as u32,
        notes: beats
            .iter()
            .map(|(beat, loud)| Note {
                at: beat * TICKS,
                len: TICKS / 2,
                sound: Sound::Pitch(72.0),
                loud: *loud,
            })
            .collect(),
        frozen: false,
    });
    Song {
        bpm: BPM,
        chords: vec![0; bars],
        tracks: vec![t],
        ..Song::default()
    }
}

/// Decibels of a level against another.
fn db(level: f32, against: f32) -> f32 {
    20.0 * (level.max(1e-9) / against.max(1e-9)).log10()
}

fn left_right(out: &[f32]) -> (f32, f32) {
    let (l, r): (Vec<f32>, Vec<f32>) = out.chunks(2).map(|f| (f[0], f[1])).unzip();
    (rms(&l), rms(&r))
}

#[test]
fn pan_places_every_kind_of_instrument() {
    for instrument in kinds() {
        let name = instrument.name();
        let at = |pan: f32| {
            let mut song = solo_song(instrument, 1, &[(0, 0.9), (1, 0.9)]);
            song.tracks[0].pan = pan;
            left_right(&run(&mut Seq::of(&song), 2 * BEAT))
        };
        let ((ll, lr), (rl, rr)) = (at(-1.0), at(1.0));
        assert!(
            db(ll, lr) > 20.0,
            "{name} at the left: {ll} left, {lr} right"
        );
        assert!(
            db(rr, rl) > 20.0,
            "{name} at the right: {rl} left, {rr} right"
        );
        let (ml, mr) = at(0.0);
        assert!(
            db(ml, mr).abs() < 3.0 && ml > 1e-4,
            "{name} in the middle: {ml} {mr}"
        );
    }
}

#[test]
fn the_send_to_the_room_is_heard_on_every_kind_of_instrument() {
    for instrument in kinds() {
        // One note, and what is left more than two seconds after it.
        let tail = |room: f32| {
            let mut song = solo_song(instrument, 2, &[(0, 0.9)]);
            song.tracks[0].room = room;
            let out = run(&mut Seq::of(&song), 6 * BEAT);
            rms(span(&out, 9 * BEAT / 2, 6 * BEAT))
        };
        let (dry, wet) = (tail(0.0), tail(1.0));
        assert!(
            db(wet, dry) > 8.0,
            "{}: {wet} sent, {dry} dry",
            instrument.name()
        );
    }
}

#[test]
fn the_tape_darkens_a_voice_of_the_rack_and_one_of_its_own() {
    // How much of the sound is in its top: the mean step between samples
    // two apart, against the mean level.
    let top = |out: &[f32]| {
        let steps: f32 = out.windows(5).step_by(2).map(|w| (w[4] - w[0]).abs()).sum();
        steps
            / out
                .iter()
                .step_by(2)
                .map(|x| x.abs())
                .sum::<f32>()
                .max(1e-9)
    };
    for name in ["harpsichord", "harpsichord keys"] {
        let instrument = Instrument::named(name).expect("in the list");
        let mut song = solo_song(instrument, 1, &[(0, 0.9), (1, 0.9)]);
        // (A bright one: its high C.)
        let high: Vec<Note> = song.tracks[0].clips[0]
            .notes
            .iter()
            .map(|n| Note {
                sound: Sound::Pitch(84.0),
                ..*n
            })
            .collect();
        song.tracks[0].clips[0].notes = high.into();
        let plain = run(&mut Seq::of(&song), 2 * BEAT);
        song.bus.lofi = 1.0;
        let taped = run(&mut Seq::of(&song), 2 * BEAT);
        assert!(
            top(&taped) < 0.8 * top(&plain),
            "{name}: {} taped, {} plain",
            top(&taped),
            top(&plain)
        );
    }
    assert!(Instrument::named("harpsichord").unwrap().rack().is_some());
    assert!(
        Instrument::named("harpsichord keys")
            .unwrap()
            .rack()
            .is_none()
    );
}

#[test]
fn a_soft_passage_after_a_loud_one_sounds_as_it_does_alone_on_every_kind_of_instrument() {
    let loud: Vec<(u32, f32)> = (0..8).map(|b| (b, 0.9)).collect();
    let soft: Vec<(u32, f32)> = (8..16).map(|b| (b, 0.09)).collect();
    for instrument in kinds() {
        // The soft passage's last two seconds.
        let heard = |beats: &[(u32, f32)]| {
            let out = run(&mut Seq::of(&solo_song(instrument, 4, beats)), 16 * BEAT);
            rms(span(&out, 12 * BEAT, 16 * BEAT))
        };
        let (after, alone) = (heard(&[loud.clone(), soft.clone()].concat()), heard(&soft));
        assert!(alone > 1e-5, "{} is heard", instrument.name());
        assert!(
            db(after, alone).abs() < 1.5,
            "{}: {after} after the loud passage, {alone} alone",
            instrument.name()
        );
    }
}

#[test]
fn a_ride_reads_every_kind_of_instrument_as_written_and_no_fader_moves_it() {
    for instrument in kinds() {
        let name = instrument.name();
        // Two tracks a fifth apart, quiet, on every beat of two bars.
        let beats: Vec<(u32, f32)> = (0..8).map(|b| (b, 0.3)).collect();
        let mut song = solo_song(instrument, 2, &beats);
        let mut second = song.tracks[0].clone();
        second.id = 2;
        let fifth: Vec<Note> = second.clips[0]
            .notes
            .iter()
            .map(|n| Note {
                sound: Sound::Pitch(79.0),
                ..*n
            })
            .collect();
        second.clips[0].notes = fifth.into();
        song.tracks.push(second);
        let ridden = |shut: bool| {
            let mut seq = Seq::of(&song);
            seq.looping = true;
            seq.ride(2.8);
            if shut {
                seq.strip(2).unwrap().level = 0.0;
            }
            seq.warm();
            seq
        };
        let mut open = ridden(false);
        let read = open.ride.1;
        assert!(
            read > 1.0 && read <= 2.8,
            "{name}: a quiet band read at {read}"
        );
        // A track shut from the start is read as written all the same.
        let mut shut = ridden(true);
        assert!(
            db(shut.ride.1, read).abs() < 0.5,
            "{name}: {} with a track shut, {read} open",
            shut.ride.1
        );
        // Faders moved while it plays, and the shut track opened, move nothing.
        run(&mut open, BEAT);
        open.strip(1).unwrap().level *= 0.1;
        open.strip(2).unwrap().level = 0.0;
        run(&mut open, 3 * BEAT);
        assert_eq!(open.ride.1, read, "{name}: the faders moved the ride");
        let was = shut.ride.1;
        run(&mut shut, BEAT);
        shut.strip(2).unwrap().level = 1.0;
        run(&mut shut, 3 * BEAT);
        assert_eq!(shut.ride.1, was, "{name}: the track opening moved the ride");
    }
}

#[test]
fn a_ride_reads_every_track_however_late_and_in_whatever_order_it_enters() {
    // Tracks of probes entering four beats apart, each one note of four
    // beats at its loudness: (beat, loudness).
    let gain = |entries: &[(u32, f32)]| {
        let tracks = entries.iter().enumerate().map(|(i, (beat, loud))| {
            let n = Note {
                loud: *loud,
                ..note(beat * TICKS, 4 * TICKS)
            };
            track(i as u64 + 1, vec![n], false).0
        });
        let mut seq = deck(10, tracks.collect());
        seq.ride(8.0);
        seq.warm();
        seq.ride.1
    };
    let quiet = |from: u32| (0..8).map(move |i| (from + 4 * i, 0.1f32));
    let last: Vec<(u32, f32)> = quiet(0).chain([(32, 1.0)]).collect();
    let first: Vec<(u32, f32)> = [(0, 1.0)].into_iter().chain(quiet(4)).collect();
    let eight: Vec<(u32, f32)> = quiet(0).collect();
    // A probe's tone at loudness x has a power of (0.2 x)^2 / 2.
    let power = |entries: &[(u32, f32)]| entries.iter().map(|(_, x)| 0.02 * x * x).sum::<f32>();
    for entries in [&last, &first, &eight] {
        let want = MASTER.target / power(entries).sqrt();
        let got = gain(entries);
        assert!(
            (got / want - 1.0).abs() < 0.03,
            "{got} for {want}: {entries:?}"
        );
    }
    assert!(
        gain(&last) < 0.5 * gain(&eight),
        "the loudest, entering last, is read"
    );
}

#[test]
fn a_real_pad_woken_sounds_its_held_note_and_a_real_kit_adds_no_hit() {
    // One note from the start, sixteen beats long; the track shut by
    // another's solo for two and a half seconds, then heard again.
    let woken = |instrument: Instrument, sound: Sound| {
        let mut song = solo_song(instrument, 4, &[(0, 0.9)]);
        let held = Note {
            len: 16 * TICKS,
            sound,
            ..song.tracks[0].clips[0].notes[0]
        };
        song.tracks[0].clips[0].notes = vec![held].into();
        song.tracks.push(song::Track::new(2, "rest", instrument));
        let mut seq = Seq::of(&song);
        run(&mut seq, 256);
        seq.strip(2).unwrap().solo = true;
        run(&mut seq, 5 * BEAT);
        seq.strip(2).unwrap().solo = false;
        // Past what a release would have left: a second on.
        run(&mut seq, 2 * BEAT);
        peak(&run(&mut seq, 2 * BEAT))
    };
    let pad = woken(
        Instrument::Pads(instruments::storm::PadKind::Dark),
        Sound::Pitch(57.0),
    );
    assert!(pad > 0.01, "the held note is silent after the solo: {pad}");
    let kick = instruments::drum("k").expect("the kick's word");
    for kit in [
        Instrument::Kit,
        Instrument::named("drum kit").expect("in the list"),
    ] {
        let hit = woken(kit, kick);
        assert!(hit < 0.01, "{} struck again: {hit}", kit.name());
    }
}

#[test]
fn the_path_of_an_export_is_taken_before_anything_is_rendered() {
    use std::sync::atomic::{AtomicU8, Ordering};
    /// Looks, at its first render, whether the file is there yet.
    struct Looks(std::path::PathBuf, Arc<AtomicU8>);
    impl Voice for Looks {
        fn strike(&mut self, _: Sound, _: f32, _: u64) {}
        fn render(&mut self, _: &mut [f32]) {
            if self.1.load(Ordering::SeqCst) == 0 {
                self.1
                    .store(if self.0.exists() { 1 } else { 2 }, Ordering::SeqCst);
            }
        }
        fn hush(&mut self) {}
    }
    let path = std::env::temp_dir().join(format!("mixer-taken-{}.wav", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let saw = Arc::new(AtomicU8::new(0));
    let looks = Looks(path.clone(), Arc::clone(&saw));
    let mut seq = deck(
        1,
        vec![Track::new(
            1,
            Sounding::Own(Box::new(looks)),
            OPEN,
            Arc::from(Vec::new()),
        )],
    );
    export(&mut seq, 0.1, &path).unwrap();
    assert_eq!(
        saw.load(Ordering::SeqCst),
        1,
        "the file was there before the first frame"
    );
    // So whoever comes second, while the first still renders or after, is refused.
    assert!(export(&mut seq, 0.1, &path).is_err());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn on_the_rack_a_pad_woken_in_the_next_round_sounds_the_note_held_over_the_turn() {
    // A one-bar round; the note starts on its last beat and lasts three.
    let over = |wake_after: usize| {
        let mut t = song::Track::new(1, "pad", Instrument::Patch("darkpad"));
        t.strip = Strip { mute: true, ..OPEN };
        t.clips.push(song::Clip {
            at: 0,
            bars: 1,
            notes: vec![note(3 * TICKS, 3 * TICKS)].into(),
            frozen: false,
        });
        let mut seq = Seq::new(BPM, 1);
        (seq.playing, seq.looping) = (true, true);
        assert!(seq.put(0, &t));
        let quiet = run(&mut seq, wake_after);
        assert!(quiet.iter().all(|s| *s == 0.0));
        seq.strip(1).unwrap().mute = false;
        let out = run(&mut seq, BEAT / 2);
        rms(&out)
    };
    // Asleep from the third beat, the note begun on the fourth, the round
    // turned: woken on the second round's second beat, a beat of it is left.
    assert!(
        over(5 * BEAT) > 1e-4,
        "the held note is heard: {}",
        over(5 * BEAT)
    );
    // Woken in the first round before the note has come: nothing.
    assert!(over(5 * BEAT / 2) < 1e-6);
    // And a note from the round's first beat, begun in the round the track
    // slept into: shut from the start, asleep by the third beat, the round
    // turned, the note begun anew; woken a beat later it is heard.
    let mut t = song::Track::new(1, "pad", Instrument::Patch("pad"));
    t.strip = Strip { mute: true, ..OPEN };
    t.clips.push(song::Clip {
        at: 0,
        bars: 1,
        notes: vec![note(0, 3 * TICKS)].into(),
        frozen: false,
    });
    let mut seq = Seq::new(BPM, 1);
    (seq.playing, seq.looping) = (true, true);
    assert!(seq.put(0, &t));
    run(&mut seq, 5 * BEAT);
    seq.strip(1).unwrap().mute = false;
    let out = run(&mut seq, BEAT);
    assert!(rms(&out) > 1e-4, "{}", rms(&out));
    // Woken once the note is over (the second round's fourth beat is its
    // next start, so just before it): nothing of the old one.
    assert!(over(6 * BEAT + BEAT / 4) < 1e-6);
}

#[test]
fn a_track_put_on_a_channel_hands_back_the_strings_that_were_there() {
    let strings = Instrument::Patch("guitar")
        .rack()
        .expect("a patch of the rack");
    let pad = Instrument::Patch("darkpad")
        .rack()
        .expect("a patch of the rack");
    let on = |id: u64, patch: Patch| {
        Track::new(
            id,
            Sounding::rack(0, patch, false),
            OPEN,
            Arc::from(Vec::new()),
        )
    };
    let mut seq = Seq::new(BPM, 1);
    assert!(
        seq.add(0, on(1, strings)).is_none(),
        "the channel held none"
    );
    assert!(
        seq.add(0, on(2, strings)).is_some(),
        "the first track's strings"
    );
    assert!(
        seq.add(0, on(3, pad)).is_some(),
        "a voice without strings takes them off too"
    );
    assert!(seq.add(0, on(4, pad)).is_none());
}

#[test]
fn the_rack_gives_each_track_a_channel_until_it_has_none_left() {
    let mut seq = Seq::new(BPM, 1);
    assert_eq!(seq.free_channel(), Some(0));
    let strings = song::Track::new(100, "strings", Instrument::Patch("guitar"));
    assert!(seq.put(0, &strings));
    let pad = |id: u64| song::Track::new(id, "pad", Instrument::Patch("darkpad"));
    for id in 1..CHANNELS as u64 {
        assert_eq!(seq.free_channel(), Some(id as usize));
        assert!(seq.put(usize::MAX, &pad(id)));
    }
    assert_eq!(seq.free_channel(), None);
    assert!(
        !seq.put(usize::MAX, &pad(50)),
        "one more is silent, and says so"
    );
    assert!(!seq.tracks.last().unwrap().heard());
    assert!(seq.tracks.iter().filter(|t| t.heard()).count() == CHANNELS);
    // An instrument of its own needs no channel.
    assert!(seq.put(usize::MAX, &song::Track::new(60, "kit", Instrument::Kit)));
    run(&mut seq, 600);

    // A channel given back is free again, with the strings that played on it.
    let (_, rig) = seq.remove(100).unwrap();
    assert!(
        rig.is_some(),
        "the guitar's own rig comes back to be dropped"
    );
    assert_eq!(seq.free_channel(), Some(0));
    let (_, rig) = seq.remove(3).unwrap();
    assert!(rig.is_none());
    assert!(seq.put(0, &pad(51)) && seq.put(0, &strings));
    assert_eq!(seq.free_channel(), None);
}

#[test]
fn a_deck_made_of_a_song_plays_its_tracks_as_the_song_has_them() {
    let mut s = Song {
        bpm: 97.0,
        chords: vec![0; 6],
        bus: song::Bus {
            lofi: 0.5,
            echo: 0.25,
            level: 2.0,
        },
        ..Song::default()
    };
    for (id, instrument) in [
        (4, Instrument::Kit),
        (8, Instrument::Patch("darkpad")),
        (6, Instrument::Guitars),
    ] {
        let mut t = song::Track::new(id, "t", instrument);
        (t.pan, t.room) = (-0.5, 0.75);
        t.strip = Strip {
            level: 0.4,
            mute: id == 6,
            solo: false,
        };
        t.clips.push(song::Clip {
            at: 0,
            bars: 6,
            notes: vec![note(0, TICKS), note(TICKS, TICKS)].into(),
            frozen: false,
        });
        s.tracks.push(t);
    }
    let mut seq = Seq::of(&s);
    assert_eq!(
        (seq.bpm, seq.bars, seq.playing, seq.looping),
        (97.0, 6, true, false)
    );
    assert_eq!(seq.bus, s.bus);
    assert_eq!((seq.beat, seq.space), (0.0, 1.0));
    for (t, from) in seq.tracks.iter().zip(&s.tracks) {
        assert_eq!(
            (t.id, t.strip, t.pan, t.room),
            (from.id, from.strip, from.pan, from.room)
        );
        assert_eq!(t.trim, from.instrument.trim());
        assert!(t.heard());
        assert!(
            Arc::ptr_eq(seq.notes(t.id).unwrap(), &from.notes()),
            "the song's own notes"
        );
    }
    let out = run(&mut seq, BEAT);
    assert!(rms(&out) > 1e-4 && out.iter().all(|s| s.is_finite()));
    assert_eq!(
        seq.logged, 3,
        "the muted track's note is started too: it is awake"
    );
    assert!(seq.tracks[0].meter > 0.0 && seq.tracks[2].meter == 0.0);
}

#[test]
fn seeking_goes_to_a_beat_of_the_song_and_lets_go_of_what_sounds() {
    let beats = (0..8).map(|i| note(i * TICKS, 4 * TICKS)).collect();
    let (t, seen) = track(1, beats, false);
    let mut seq = deck(2, vec![t]);
    run(&mut seq, 100);
    seq.seek(5.0);
    assert_eq!(seq.beat, 5.0);
    assert_eq!(seen.lock().unwrap().hushes, 1);
    run(&mut seq, 100);
    let struck = strikes(&seen);
    assert_eq!(
        struck.len(),
        2,
        "the note written on the beat plays from it"
    );
    assert_eq!(seq.struck(1).next().map(|s| s.beat), Some(5.0));
    for (to, lands) in [
        (-3.0, 0.0),
        (99.0, 8.0),
        (f64::INFINITY, 8.0),
        (f64::NEG_INFINITY, 0.0),
    ] {
        seq.seek(to);
        assert_eq!(seq.beat, lands, "sought {to}");
    }
    // Nowhere is not a place: the song stays where it is, and plays on.
    seq.seek(2.5);
    seq.seek(f64::NAN);
    assert_eq!(seq.beat, 2.5);
    let before = strikes(&seen).len();
    run(&mut seq, BEAT);
    assert_eq!(strikes(&seen).len(), before + 1);
}

// ---- warming and the ride ----

#[test]
fn warming_leaves_the_song_where_and_as_it_was() {
    let notes: Arc<[Note]> = vec![note(0, TICKS), note(4 * TICKS, TICKS)].into();
    let (sound, seen) = probe_at(1000.0, false);
    let mut seq = deck(2, vec![Track::new(1, sound, OPEN, Arc::clone(&notes))]);
    seq.playing = false;
    seq.seek(3.0);
    seq.warm();
    assert_eq!((seq.beat, seq.playing, seq.looping), (3.0, false, false));
    assert!(Arc::ptr_eq(seq.notes(1).unwrap(), &notes));
    assert_eq!((seq.logged, seq.pieces, seq.started), (0, 0, 0));
    assert!(
        strikes(&seen).is_empty(),
        "no note of the song was played to warm it"
    );
    assert!(
        seen.lock().unwrap().rendered >= 88_000,
        "its instrument was run"
    );
    seq.playing = true;
    run(&mut seq, 2 * BEAT);
    assert_eq!(strikes(&seen).len(), 1, "and it plays on from where it was");
}

/// A deck of probes, one a tone at `loud` from each beat of `from`,
/// ridden by `range` and warmed.
fn ridden(range: f32, loud: f32, from: &[u32], set: impl FnOnce(&mut Seq)) -> Seq {
    let tracks = from.iter().enumerate().map(|(i, beat)| {
        let n = Note {
            loud,
            ..note(beat * TICKS, 4 * TICKS)
        };
        track(i as u64 + 1, vec![n], false).0
    });
    let mut seq = deck(8, tracks.collect());
    set(&mut seq);
    unallocating(|| seq.ride(range));
    seq.warm();
    seq
}

#[test]
fn a_ride_brings_one_song_as_loud_as_another_and_no_further_than_its_range() {
    let gain = |seq: &Seq| seq.ride.1;
    let near = |a: f32, b: f32| (a / b - 1.0).abs() < 0.03;
    // A tone at 0.2 has a power of 0.02: its root is what the ride reads.
    let target = MASTER.target;
    let loud = ridden(8.0, 1.0, &[0], |_| {});
    let soft = ridden(8.0, 0.25, &[0], |_| {});
    assert!(
        near(gain(&loud), target / (0.2 / SQRT_2)),
        "{}",
        gain(&loud)
    );
    assert!(
        near(gain(&soft), target / (0.05 / SQRT_2)),
        "{}",
        gain(&soft)
    );
    // Two tracks, the second entering later, are both read.
    let two = ridden(8.0, 0.25, &[0, 8], |_| {});
    assert!(near(gain(&two), target / 0.05), "{}", gain(&two));
    // The range bounds it either way; none asked, none given.
    assert_eq!(gain(&ridden(2.0, 0.05, &[0], |_| {})), 2.0);
    assert_eq!(gain(&ridden(1.5, 4.0, &[0], |_| {})), 1.0 / 1.5);
    assert_eq!(gain(&ridden(1.0, 0.25, &[0], |_| {})), 1.0);
    // A band that plays nothing is left as it is.
    assert_eq!(gain(&ridden(8.0, 0.25, &[], |_| {})), 1.0);

    // It reads the band as written: faders moved since, a mute, a solo
    // change nothing; the bus's level does.
    let moved = ridden(8.0, 0.25, &[0, 8], |seq| {
        seq.strip(1).unwrap().level = 0.1;
        seq.strip(2).unwrap().mute = true;
    });
    assert!(near(gain(&moved), gain(&two)), "{}", gain(&moved));
    assert_eq!(
        moved.tracks[0].strip.level, 0.1,
        "and the strips are as they were set"
    );
    assert!(moved.tracks[1].strip.mute);
    let half = ridden(16.0, 0.25, &[0], |seq| {
        seq.set_bus(song::Bus {
            level: 0.5,
            ..song::Bus::default()
        });
    });
    assert!(near(gain(&half), 2.0 * gain(&soft)), "{}", gain(&half));
}

#[test]
fn a_ridden_song_is_heard_at_its_gain_from_its_first_note() {
    let mut plain = ridden(1.0, 0.25, &[0], |_| {});
    let mut ridden = ridden(8.0, 0.25, &[0], |seq| seq.seek(0.0));
    assert_eq!((ridden.beat, ridden.logged), (0.0, 0));
    assert!(ridden.playing && !ridden.looping);
    let (a, b) = (run(&mut plain, BEAT), run(&mut ridden, BEAT));
    assert!(
        peak(span(&b, 0, 64)) < 0.3 && rms(span(&b, 0, 4000)) > 0.01,
        "nothing of the reading is left"
    );
    let ratio = rms(span(&b, 6000, BEAT)) / rms(span(&a, 6000, BEAT));
    // The target over the root of the tone's power, as worked out above.
    let gain = MASTER.target / (0.05 / SQRT_2);
    assert!((ratio / gain - 1.0).abs() < 0.05, "{ratio} for {gain}");
    assert_eq!(ridden.logged, 1);
    // The ride never undoes what moves a fader: halved, the track is half
    // as loud under the same ride.
    ridden.strip(1).unwrap().level = 0.5;
    ridden.seek(0.0);
    let c = run(&mut ridden, BEAT);
    let halved = rms(span(&c, 6000, BEAT)) / rms(span(&b, 6000, BEAT));
    assert!((halved - 0.5).abs() < 0.03, "{halved}");
}

// ---- the music thread allocates nothing ----

#[test]
fn a_band_of_real_instruments_plays_takes_over_and_is_written_again_without_allocating() {
    let all = Instrument::all();
    let racked = all.iter().filter(|i| i.rack().is_some()).step_by(7).take(3);
    let own = all.iter().filter(|i| i.rack().is_none()).step_by(4).take(4);
    let mut s = Song {
        bpm: 240.0,
        chords: vec![0; 1],
        ..Song::default()
    };
    for (i, instrument) in racked.chain(own).enumerate() {
        let drums = instrument.kind() == instruments::Kind::Drums;
        let notes = (0..8u32).map(|k| Note {
            at: k * TICKS / 2,
            len: TICKS / 2,
            sound: if drums {
                Sound::Drum((k % 4) as u8, 0.0)
            } else {
                Sound::Pitch(40.0 + (i as u32 * 7 + k) as f32)
            },
            loud: 0.8,
        });
        let mut t = song::Track::new(i as u64 + 1, instrument.name(), *instrument);
        t.room = 0.4;
        t.clips.push(song::Clip {
            at: 0,
            bars: 1,
            notes: notes.collect(),
            frozen: false,
        });
        s.tracks.push(t);
    }
    assert!(s.tracks.len() >= 6, "{} instruments", s.tracks.len());
    s.bus = song::Bus {
        lofi: 0.5,
        echo: 0.5,
        level: 1.0,
    };
    // Made and warmed elsewhere; from its first render on, the music
    // thread's: `run` fails on any allocation.
    let mut seq = Seq::of(&s);
    seq.looping = true;
    seq.ride(4.0);
    seq.warm();
    let rewrites: Vec<Arc<[Note]>> = s
        .tracks
        .iter()
        .map(|t| {
            t.notes()
                .iter()
                .rev()
                .map(|n| Note {
                    at: 4 * TICKS - TICKS / 2 - n.at,
                    ..*n
                })
                .collect()
        })
        .collect();
    let mut old: Vec<Option<Arc<[Note]>>> = vec![None; rewrites.len()];
    let mut gone = None;
    let mut loudest = 0.0f32;
    let mut out = vec![0.0f32; 2 * 300];
    unallocating(|| {
        for round in 0..250usize {
            seq.render(&mut out);
            assert!(out.iter().all(|s| s.is_finite()));
            loudest = loudest.max(peak(&out));
            let id = (round % rewrites.len()) as u64 + 1;
            match round % 50 {
                10 => {
                    if let (Some(notes), Some(slot)) =
                        (rewrites.get(id as usize - 1), old.get_mut(id as usize - 1))
                    {
                        *slot = seq.write(id, Arc::clone(notes));
                    }
                }
                20 => {
                    if let Some(strip) = seq.strip(id) {
                        strip.mute = !strip.mute;
                    }
                }
                30 => seq.set_bus(song::Bus {
                    lofi: 0.1 * (round % 7) as f32,
                    echo: 0.1 * (round % 5) as f32,
                    level: 1.0,
                }),
                40 if round > 150 => seq.seek(1.0),
                45 if round > 200 => gone = seq.remove(2),
                _ => {}
            }
        }
    });
    assert!(
        loudest > 0.05 && loudest <= 0.9,
        "it played, under the ceiling: {loudest}"
    );
    assert!(seq.logged > 50, "{} notes started", seq.logged);
    assert!(
        old.iter().any(|o| o.is_some()) && gone.is_some(),
        "what was let go came back to be dropped here"
    );
}

// ---- offline ----

#[test]
fn an_offline_render_is_as_long_as_asked_and_as_the_device_would_play_it() {
    let (t, _) = track(1, vec![note(0, 4 * TICKS)], false);
    let mut seq = deck(1, vec![t]);
    let out = render(&mut seq, 0.5);
    assert_eq!(out.len(), BEAT * 2);
    assert!(rms(&out) > 0.05 && out.iter().all(|s| s.abs() < 1.0));
    assert!(
        (seq.beat - 1.0).abs() < 1e-6,
        "the deck moved on by what was rendered"
    );
    // Past the end there is silence, not an error.
    let out = render(&mut seq, 3.0);
    assert_eq!(out.len(), 6 * BEAT * 2);
    assert!(!seq.playing && peak(span(&out, 4 * BEAT, 6 * BEAT)) < 1e-4);
    assert!(render(&mut seq, 0.0).is_empty());
    for bad in [-1.0, f32::NAN, f32::INFINITY, MAX_SECONDS * 1.01] {
        assert!(render(&mut seq, bad).is_empty(), "{bad} seconds");
    }
    assert_eq!(frames_of(MAX_SECONDS), Ok(3600 * 44_100));
}

#[test]
fn an_export_is_a_wav_of_the_render_and_never_writes_over_a_file() {
    let dir = std::env::temp_dir().join(format!("mixer-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("song.wav");
    let _ = std::fs::remove_file(&path);
    let fresh = || deck(1, vec![track(1, vec![note(0, 4 * TICKS)], false).0]);

    for bad in [-1.0, f32::NAN, MAX_SECONDS + 1.0] {
        let said = export(&mut fresh(), bad, &path).unwrap_err();
        assert!(said.contains("seconds"), "{said}");
        assert!(!path.exists(), "nothing is made for a length that is none");
    }
    export(&mut fresh(), 0.25, &path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes.len(), 44 + (0.25 * SR) as usize * 4);
    let rendered = render(&mut fresh(), 0.25);
    let mut same = 0;
    for (b, s) in bytes[44..].as_chunks::<2>().0.iter().zip(&rendered) {
        let written = f32::from(i16::from_le_bytes(*b)) / 32767.0;
        assert!((written - s).abs() < 1e-4);
        same += 1;
    }
    assert_eq!(same, rendered.len());

    let said = export(&mut fresh(), 0.5, &path).unwrap_err();
    assert!(said.contains("there already"), "{said}");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        bytes,
        "the file there is untouched"
    );
    let nowhere = dir.join("no-such-dir").join("song.wav");
    let said = export(&mut fresh(), 0.25, &nowhere).unwrap_err();
    assert!(said.contains("no-such-dir"), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_buffer_with_a_sample_over_leaves_it_silent() {
    let (t, _) = track(1, vec![note(0, 4 * TICKS)], false);
    let mut seq = deck(1, vec![t]);
    let mut out = vec![9.0f32; 2001];
    unallocating(|| seq.render(&mut out));
    assert_eq!(out[2000], 0.0);
    assert!(rms(&out[..2000]) > 0.0);
    assert!(
        (seq.beat - 1000.0 / BEAT as f64).abs() < 1e-9,
        "a thousand whole frames went by"
    );
    // One sample is no frame at all.
    let mut one = [9.0f32];
    unallocating(|| seq.render(&mut one));
    assert_eq!(one, [0.0]);
    assert!((seq.beat - 1000.0 / BEAT as f64).abs() < 1e-9);
}

// ---- ducking, inserts and groups ----

/// A probe that sounds nothing: a tone of no pitch.
fn silent(id: u64, notes: Vec<Note>) -> Track {
    let (sound, _) = probe_at(0.0, false);
    Track::new(id, sound, OPEN, notes.into())
}

/// A probe at `hz`, `loud`, one long note over the deck's first bar.
fn tone(id: u64, hz: f32, loud: f32) -> Track {
    let (sound, _) = probe_at(hz, false);
    let n = Note {
        loud,
        ..note(0, 4 * TICKS)
    };
    Track::new(id, sound, OPEN, vec![n].into())
}

/// The master's look-ahead: what the band is late by at its output.
const LATE: usize = 132;

#[test]
fn a_ducked_track_dips_right_after_its_triggers_note_and_comes_back() {
    // A kick that sounds nothing strikes on beat 1 (loud) and beat 2
    // (soft); the bass ducks by 70% from notes at least half loud.
    let kick = silent(
        1,
        vec![
            note(TICKS, 10),
            Note {
                loud: 0.3,
                ..note(2 * TICKS, 10)
            },
        ],
    );
    let mut seq = deck(1, vec![kick, tone(2, 1000.0, 1.0)]);
    assert!(seq.duck(2, Some(Duck::by(1, 0.7, 0.15).above(0.5))));
    assert!(!seq.duck(9, Some(Duck::by(1, 0.7, 0.15))), "no such track");
    let out = run(&mut seq, 3 * BEAT);
    let after = |ms: f32| BEAT + LATE + (ms * 44.1) as usize;
    let before = rms(span(&out, BEAT / 2, BEAT));
    let dipped = rms(span(&out, after(5.0), after(10.0)));
    let back = rms(span(&out, after(300.0), after(450.0)));
    let soft = rms(span(&out, 2 * BEAT + LATE + 220, 2 * BEAT + LATE + 440));
    assert!(before > 0.05, "{before}");
    assert!(
        (0.25..0.5).contains(&(dipped / before)),
        "dipped to {}",
        dipped / before
    );
    // Not at once: the first half millisecond is barely touched.
    let first = peak(span(&out, after(0.0), after(0.5)));
    assert!(first > 0.8 * peak(span(&out, BEAT / 2, BEAT)), "{first}");
    assert!(back / before > 0.97, "back to {}", back / before);
    assert!(
        (soft / before - 1.0).abs() < 0.02,
        "a soft note ducks nothing: {}",
        soft / before
    );
    // Each track's level is there to read by its id.
    assert!(seq.meter(2).is_some_and(|m| m > 0.1));
    assert_eq!(seq.meter(1), Some(0.0));
    assert_eq!(seq.meter(9), None);
}

#[test]
fn a_groups_compressor_brings_a_loud_group_down_and_leaves_a_quiet_one() {
    // Two tones summed in "drums"; with and without its compressor.
    let level = |loud: f32, glue: Option<Glue>| {
        let mut seq = deck(1, vec![tone(1, 1000.0, loud), tone(2, 1500.0, loud)]);
        let glue = glue.map(|g| Glue { attack: 0.001, ..g });
        assert_eq!(
            seq.group(
                "drums",
                Group {
                    glue,
                    ..Group::default()
                }
            ),
            0
        );
        assert!(seq.route(1, Some("drums")) && seq.route(2, Some("drums")));
        assert!(!seq.route(1, Some("bass")), "no such group");
        let out = run(&mut seq, BEAT);
        (peak(span(&out, BEAT / 2, BEAT)), seq.group_meter("drums"))
    };
    let glue = Glue {
        threshold: 0.1,
        ratio: 8.0,
        ..Glue::default()
    };
    let (loud, meter) = level(1.5, None);
    let (squeezed, squeezed_meter) = level(1.5, Some(glue));
    assert!(loud > 0.4, "{loud}");
    assert!(squeezed < 0.5 * loud, "{squeezed} for {loud}");
    assert!(squeezed_meter.unwrap() < 0.5 * meter.unwrap());
    let made_up = level(
        1.5,
        Some(Glue {
            makeup: 2.0,
            ..glue
        }),
    )
    .0;
    assert!(
        (made_up / squeezed - 2.0).abs() < 0.05,
        "{made_up} for {squeezed}"
    );
    // Under its threshold it is not touched.
    let (quiet, _) = level(0.1, None);
    let (quiet_glued, _) = level(
        0.1,
        Some(Glue {
            threshold: 0.5,
            ..glue
        }),
    );
    assert!(
        (quiet_glued / quiet - 1.0).abs() < 1e-3,
        "{quiet_glued} for {quiet}"
    );
    assert_eq!(deck(1, Vec::new()).group_meter("drums"), None);
}

#[test]
fn a_groups_sends_reach_the_room_its_tracks_do_not_send_to() {
    let tail = |room: f32| {
        let mut seq = deck(2, vec![silent(9, Vec::new())]);
        let (mut t, _) = track(1, vec![note(0, 200)], false);
        t.room = 0.0;
        seq.add(0, t);
        seq.group(
            "music",
            Group {
                room,
                ..Group::default()
            },
        );
        seq.route(1, Some("music"));
        let out = run(&mut seq, 3 * BEAT);
        rms(span(&out, 2 * BEAT, 3 * BEAT))
    };
    assert!(tail(0.0) < 1e-6 && tail(0.5) > 1e-4);
}

#[test]
fn inserts_cut_the_lows_and_highs_asked_for_and_drive_rounds_a_tone_off() {
    let with = |hz: f32, inserts: Inserts| {
        let mut t = tone(1, hz, 1.0);
        t.set_inserts(inserts);
        let out = run(&mut deck(1, vec![t]), BEAT);
        let s = span(&out, BEAT / 2, BEAT).to_vec();
        (rms(&s), peak(&s))
    };
    let (low, _) = with(200.0, Inserts::default());
    let (cut, _) = with(
        200.0,
        Inserts {
            low_cut: 2000.0,
            ..Inserts::default()
        },
    );
    assert!(db(cut, low) < -30.0, "{} dB", db(cut, low));
    let (high, _) = with(4000.0, Inserts::default());
    let (cut, _) = with(
        4000.0,
        Inserts {
            high_cut: 400.0,
            ..Inserts::default()
        },
    );
    assert!(db(cut, high) < -30.0, "{} dB", db(cut, high));
    // A sine's peak is 1.41 times its RMS; driven, it is rounded toward
    // a square's 1, and a tone this quiet comes up.
    let (clean, clean_peak) = with(500.0, Inserts::default());
    let (driven, driven_peak) = with(
        500.0,
        Inserts {
            drive: 1.0,
            ..Inserts::default()
        },
    );
    assert!((clean_peak / clean - SQRT_2).abs() < 0.02);
    assert!(
        driven_peak / driven < 1.3 && driven > clean,
        "{}",
        driven_peak / driven
    );
    // Crushed to three bits, a tone peaking at 0.2 steps between levels
    // a quarter apart: its peak is the nearest, 0.25 (and the edge of a
    // step through the master's low cut).
    let (_, crushed_peak) = with(
        500.0,
        Inserts {
            bits: 3.0,
            ..Inserts::default()
        },
    );
    assert!(
        (0.24..0.3).contains(&crushed_peak) && (clean_peak - 0.2).abs() < 0.01,
        "{crushed_peak} for {clean_peak}"
    );
}

/// A band of a kick, a bass ducked by it, a pad driven and cut, all in
/// a compressed group with sends; or the same band with every part of
/// that off.
fn produced(on: bool) -> Seq {
    let kick = (0..8).map(|i| note(i * TICKS / 2, 100)).collect();
    let (kick, _) = track(1, kick, false);
    let (sound, _) = probe_at(300.0, false);
    let bass = Track::new(2, sound, OPEN, vec![note(0, 8 * TICKS)].into());
    let (mut pad, _) = track(3, (0..4).map(|i| note(i * TICKS, TICKS)).collect(), false);
    pad.room = 0.4;
    let mut seq = deck(2, vec![kick, bass, pad]);
    seq.set_bus(song::Bus {
        echo: 0.4,
        ..song::Bus::default()
    });
    let (duck, inserts, group) = if on {
        let glue = Glue {
            threshold: 0.15,
            ..Glue::default()
        };
        let group = Group {
            level: 0.9,
            glue: Some(glue),
            room: 0.2,
            echo: 0.3,
        };
        let inserts = Inserts {
            low_cut: 150.0,
            drive: 0.6,
            bits: 6.0,
            hold: 11_025.0,
            high_cut: 3000.0,
        };
        (Duck::by(1, 0.7, 0.15), inserts, group)
    } else {
        (Duck::by(1, 0.0, 0.15), Inserts::default(), Group::default())
    };
    seq.duck(2, Some(duck));
    seq.inserts(3, inserts);
    seq.group("band", group);
    for id in 1..=3 {
        seq.route(id, Some("band"));
    }
    seq
}

#[test]
fn ducking_inserts_and_groups_off_leave_the_band_as_it_was() {
    let plain = {
        let mut seq = produced(false);
        for id in 1..=3 {
            seq.route(id, None);
            seq.duck(id, None);
        }
        run(&mut seq, 2 * BEAT)
    };
    assert!(rms(&plain) > 1e-3);
    let off = run(&mut produced(false), 2 * BEAT);
    assert!(off == plain, "to the sample");
    let on = run(&mut produced(true), 2 * BEAT);
    assert!(on != plain);
}

#[test]
fn a_produced_band_plays_the_same_however_its_frames_are_asked_for() {
    let frames = 3 * BEAT;
    let whole = run_by(&mut produced(true), frames, frames);
    for chunk in [1, 7, 256, 257, 1000] {
        let got = run_by(&mut produced(true), frames, chunk);
        assert!(got == whole, "{chunk} frames at a time: the same samples");
    }
}
