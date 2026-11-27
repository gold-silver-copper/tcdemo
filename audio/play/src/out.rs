//! One output per process: every deck of music, every sound effect and every
//! game synth goes out through one [`Out`].
//!
//! Two threads do the work, and the rule between them is what keeps the
//! sound from dropping out:
//! - **The audio callback** (cpal's real-time thread) owns a mixer: the music
//!   frames, read from a lock-free ring; up to [`VOICES`] effect voices
//!   ([`Clip`] + [`Hear`]); up to [`SOURCES`] game synths ([`Source`]); the
//!   master volume. It takes no lock, allocates nothing and frees nothing.
//!   Sounds and synths reach it through a bounded queue, at most [`DRAIN`]
//!   a callback (one that finds the queue full is refused, and its sender
//!   told); the volumes are numbers it reads, so one set is never lost;
//!   what it lets go of (a finished clip, a removed synth) goes back
//!   through a bounded ring and is dropped on the music thread.
//! - **The music thread** renders every attached deck ([`Render`]) ahead
//!   into that ring. fusion's player allocates as notes start and frees the
//!   song it swaps out, so music is never rendered on the callback. The
//!   music thread is also the one clock: while the device plays, the ring's
//!   room paces it; while there is no device (muted, none, lost and being
//!   opened again, or failed for good) it runs the decks at real time in
//!   silence, so music-driven games never freeze.
//!
//! A game holds its music as a [`Music`] (the deck behind a lock shared with
//! the music thread only) and reaches it with [`Music::with`]. Dropping the
//! `Music` detaches its deck. [`Out::manual`] has no threads at all: each
//! [`Out::advance`] renders every deck and runs the callback's own mixer
//! over them (effects, synths, volumes, the curve), for tests and headless
//! runs: what it gives is what the device would have been given.

use crate::SR;
use crate::device::{Output, State};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// Effect voices sounding at once; a sound past them takes the quietest one's place.
pub const VOICES: usize = 48;
/// Game synths running at once; one past them is dropped.
pub const SOURCES: usize = 16;
/// Commands taken in per audio callback, at most.
pub const DRAIN: usize = 64;
/// Commands waiting at most; past that a command is refused.
const QUEUE: usize = 256;
/// Things let go of by the callback, waiting to be dropped: room for every
/// voice and synth, and every command one callback takes in.
const TRASH: usize = VOICES + SOURCES + DRAIN;
/// Music frames rendered ahead of the device (46 ms): fusion's player now
/// and then takes 10-16 ms to render a chunk of 6 ms (a song swapped in, a
/// burst of notes starting), and the lead rides that out.
const LEAD: usize = 2048;
/// Music frames rendered at a time.
const CHUNK: usize = 256;
/// How often the music thread looks at the ring.
const NAP: Duration = Duration::from_millis(2);
/// The most the real-time clock catches up in one go, after a stall.
const CATCH_UP: f64 = 0.25;

/// Something the music thread plays: fills interleaved stereo at [`SR`].
pub trait Render: Send {
    fn render(&mut self, out: &mut [f32]);
}

/// An engine shared between what plays it and a window that edits it: a
/// window keeps one handle, the deck (or a mixer that renders several
/// engines on one deck) the other, and each renders under the lock.
impl<T: Render> Render for Arc<Mutex<T>> {
    fn render(&mut self, out: &mut [f32]) {
        if let Ok(mut t) = self.lock() {
            t.render(out);
        }
    }
}

/// A game's own synth, run on the audio callback: it adds its sound
/// (interleaved stereo at [`SR`]) to `out`. It must not lock, allocate or
/// free; it takes its settings from [`Knob`]s.
pub trait Source: Send {
    fn add(&mut self, out: &mut [f32]);
}

/// A number the game sets and a [`Source`] reads, without waiting. It is
/// always a number: what is not one (NaN, an infinity) is not taken, and the
/// last number said holds, so a synth gliding toward it never turns to NaN.
///
/// For events the game [`Knob::add`]s (blows that add up) or
/// [`Knob::raise`]s (an impact heard as its hardest) and the synth
/// [`Knob::take`]s: an event given while the synth takes is never lost.
#[derive(Clone, Debug, Default)]
pub struct Knob(Arc<AtomicU32>);

impl Knob {
    /// A knob at `value`, or at 0 when `value` is not a number.
    pub fn new(value: f32) -> Knob {
        let value = if value.is_finite() { value } else { 0.0 };
        Knob(Arc::new(AtomicU32::new(value.to_bits())))
    }

    pub fn set(&self, value: f32) {
        if value.is_finite() {
            self.0.store(value.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    /// Adds `event` (a number above zero; anything else is not taken) to
    /// what the synth has yet to take. The game's side: it may retry, never
    /// the synth's.
    pub fn add(&self, event: f32) {
        if !(event.is_finite() && event > 0.0) {
            return;
        }
        let _ = self
            .0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |bits| {
                let sum = f32::from_bits(bits) + event;
                sum.is_finite().then(|| sum.to_bits())
            });
    }

    /// Raises what the synth has yet to take to `impact` (a number above
    /// zero; anything else is not taken) when that is more: for an impact
    /// speed felt over several steps, heard as its hardest, not their sum.
    pub fn raise(&self, impact: f32) {
        if !(impact.is_finite() && impact > 0.0) {
            return;
        }
        let _ = self
            .0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |bits| {
                (impact > f32::from_bits(bits)).then(|| impact.to_bits())
            });
    }

    /// What has been added (or raised to) since the last take, leaving 0,
    /// in one step.
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Ordering::Relaxed))
    }
}

/// A sound to play as an effect: mono samples at [`SR`], shared.
#[derive(Clone, Debug)]
pub struct Clip(Arc<[f32]>);

impl Clip {
    pub fn new(samples: Vec<f32>) -> Clip {
        Clip(samples.into())
    }

    /// `seconds` of `f(t)`, `t` in seconds.
    pub fn render(seconds: f32, mut f: impl FnMut(f32) -> f32) -> Clip {
        let n = (seconds.max(0.0) * SR) as usize;
        Clip::new((0..n).map(|i| f(i as f32 / SR)).collect())
    }

    pub fn seconds(&self) -> f32 {
        self.0.len() as f32 / SR
    }
}

/// How an effect is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hear {
    /// Loudness, 1 as rendered.
    pub gain: f32,
    /// -1 left .. 1 right.
    pub pan: f32,
    /// Playback rate: 2 an octave up.
    pub pitch: f32,
    /// Seconds before it starts.
    pub delay: f32,
}

impl Default for Hear {
    fn default() -> Hear {
        Hear {
            gain: 1.0,
            pan: 0.0,
            pitch: 1.0,
            delay: 0.0,
        }
    }
}

enum Command {
    Play(Clip, Hear),
    /// A synth, the flag its [`Sound`] raises to take it off, and whether
    /// it is heard as part of the music ([`Out::add_music`]).
    Add(Box<dyn Source>, Arc<AtomicBool>, bool),
}

/// What the callback lets go of, dropped on the music thread.
#[expect(dead_code, reason = "held only to be dropped off the callback")]
enum Trash {
    Clip(Clip),
    Source(Box<dyn Source>, Arc<AtomicBool>),
}

struct Voice {
    clip: Clip,
    /// Where in the clip (in samples), and how far a frame moves it.
    at: f64,
    step: f64,
    /// Frames still to wait before it starts.
    wait: usize,
    left: f32,
    right: f32,
}

impl Voice {
    fn new(clip: Clip, hear: Hear) -> Voice {
        // Equal power: as loud panned as in the middle.
        let angle = (hear.pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        Voice {
            clip,
            at: 0.0,
            step: f64::from(hear.pitch.max(0.0)),
            wait: (hear.delay.max(0.0) * SR) as usize,
            left: hear.gain * angle.cos(),
            right: hear.gain * angle.sin(),
        }
    }

    /// Adds its sound to `out`; false once it has played to the end.
    fn add(&mut self, out: &mut [f32]) -> bool {
        let samples = &self.clip.0;
        for [l, r] in out.as_chunks_mut::<2>().0 {
            if self.wait > 0 {
                self.wait -= 1;
                continue;
            }
            let i = self.at as usize;
            let Some(&a) = samples.get(i) else {
                return false;
            };
            let b = samples.get(i + 1).copied().unwrap_or(0.0);
            let s = a + (b - a) * (self.at - i as f64) as f32;
            *l += s * self.left;
            *r += s * self.right;
            self.at += self.step;
        }
        self.step > 0.0 || self.wait > 0
    }
}

/// The output's curve, applied to every sample of the mix on its way to
/// the device: `x` kept under full scale, gently past 0.7, so several loud
/// sounds at once (a volley of gunshots) press into the top instead of
/// clipping. A mix made offline is as the device plays it once it has
/// been through this.
pub fn soft(x: f32) -> f32 {
    const KNEE: f32 = 0.7;
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * (1.0 - (-(a - KNEE) / (1.0 - KNEE)).exp()))
    }
}

/// Counts the callback publishes.
#[derive(Default)]
struct Stats {
    voices: AtomicUsize,
    sources: AtomicUsize,
    /// Callbacks that found less music in the ring than they needed, once
    /// the music thread had started.
    underruns: AtomicUsize,
    primed: AtomicBool,
    /// Music frames the device has taken from the ring, all told; when the
    /// last callback ran (nanoseconds from `epoch`) and how many frames it
    /// took. The three change together: `seq` is odd while the callback
    /// writes them, and a reader that saw it change reads them again.
    played: AtomicU64,
    called: AtomicU64,
    asked: AtomicU64,
    seq: AtomicU64,
    epoch: Option<Instant>,
}

/// Tries at reading [`Stats`]' three counts as one callback left them; the
/// callback holds them for a few stores, so the first try nearly always does.
const READS: usize = 1 << 16;

impl Stats {
    fn new() -> Stats {
        Stats {
            epoch: Some(Instant::now()),
            ..Stats::default()
        }
    }

    fn nanos(&self) -> u64 {
        self.epoch.map_or(0, |e| {
            u64::try_from(e.elapsed().as_nanos()).unwrap_or(u64::MAX)
        })
    }

    /// The callback took `frames` of music: what it tells the readers, all
    /// at once. Gives the frames played before them.
    fn took(&self, frames: u64) -> u64 {
        let seq = self.seq.load(Ordering::Relaxed);
        self.seq.store(seq.wrapping_add(1), Ordering::Relaxed);
        std::sync::atomic::fence(Ordering::Release);
        self.called.store(self.nanos(), Ordering::Relaxed);
        self.asked.store(frames, Ordering::Relaxed);
        let before = self.played.fetch_add(frames, Ordering::Release);
        self.seq.store(seq.wrapping_add(2), Ordering::Release);
        before
    }

    /// Music frames heard by now: those taken up to the last callback, and
    /// as much of what it took as has played since. None only if the
    /// callback was writing at every one of [`READS`] tries.
    fn heard(&self) -> Option<f64> {
        for _ in 0..READS {
            let seq = self.seq.load(Ordering::Acquire);
            let played = self.played.load(Ordering::Relaxed) as f64;
            let asked = self.asked.load(Ordering::Relaxed) as f64;
            let called = self.called.load(Ordering::Relaxed);
            std::sync::atomic::fence(Ordering::Acquire);
            if seq.is_multiple_of(2) && self.seq.load(Ordering::Relaxed) == seq {
                let since = self.nanos().saturating_sub(called) as f64 * 1e-9;
                return Some(played - asked + (since * f64::from(SR)).min(asked));
            }
            std::hint::spin_loop();
        }
        None
    }
}

/// The callback's own state: nothing here is shared or locked.
struct Mixer {
    commands: Consumer<Command>,
    trash: Producer<Trash>,
    voices: [Option<Voice>; VOICES],
    /// The synths, each with its flag and whether it is the music's.
    sources: Vec<(Box<dyn Source>, Arc<AtomicBool>, bool)>,
    /// The master volume and the music's own, as they are and where the
    /// game last set them.
    volume: f32,
    target: Knob,
    music: f32,
    music_target: Knob,
    stats: Arc<Stats>,
}

impl Mixer {
    fn new(commands: Consumer<Command>, trash: Producer<Trash>, stats: Arc<Stats>) -> Mixer {
        Mixer {
            commands,
            trash,
            voices: std::array::from_fn(|_| None),
            sources: Vec::with_capacity(SOURCES),
            volume: 1.0,
            target: Knob::new(1.0),
            music: 1.0,
            music_target: Knob::new(1.0),
            stats,
        }
    }

    /// Fills `out` (interleaved stereo): the music `music` writes and the
    /// synths heard as part of it, at the music's volume, then the voices
    /// and the other synths on top, all at the master volume.
    fn fill(&mut self, out: &mut [f32], music: impl FnOnce(&mut [f32])) {
        music(out);
        self.drain();
        self.synths(out, true);
        let (target, music_target) = (self.target.get(), self.music_target.get());
        for frame in out.as_chunks_mut::<2>().0 {
            self.music += (music_target - self.music) * (1.0 / 441.0);
            for s in frame {
                *s *= self.music;
            }
        }
        for slot in &mut self.voices {
            if let Some(v) = slot
                && !v.add(out)
                && self.trash.slots() > 0
                && let Some(v) = slot.take()
            {
                retire(&mut self.trash, Trash::Clip(v.clip));
            }
        }
        self.synths(out, false);
        for frame in out.as_chunks_mut::<2>().0 {
            // A volume change glides over about 10 ms.
            self.volume += (target - self.volume) * (1.0 / 441.0);
            for s in frame {
                // Whatever a clip, a synth or a deck handed over, the device
                // gets a number: what is not one is silence.
                let x = soft(*s * self.volume);
                *s = if x.is_finite() { x } else { 0.0 };
            }
        }
        let busy = self.voices.iter().filter(|v| v.is_some()).count();
        self.stats.voices.store(busy, Ordering::Relaxed);
        self.stats
            .sources
            .store(self.sources.len(), Ordering::Relaxed);
    }

    /// Runs the synths that are the music's (`music`) or the others into
    /// `out`; those taken off are handed back, as there is room.
    fn synths(&mut self, out: &mut [f32], music: bool) {
        let mut i = 0;
        while let Some((source, gone, of_music)) = self.sources.get_mut(i) {
            if *of_music != music {
                i += 1;
            } else if !gone.load(Ordering::Relaxed) {
                source.add(out);
                i += 1;
            } else if self.trash.slots() > 0 {
                let (source, gone, _) = self.sources.swap_remove(i);
                retire(&mut self.trash, Trash::Source(source, gone));
            } else {
                i += 1;
            }
        }
    }

    /// Takes in at most [`DRAIN`] commands, and only while whatever one of
    /// them lets go of has room to go.
    fn drain(&mut self) {
        for _ in 0..DRAIN {
            if self.trash.slots() == 0 {
                return;
            }
            let Ok(command) = self.commands.pop() else {
                return;
            };
            match command {
                Command::Play(clip, hear) => {
                    let voice = Voice::new(clip, hear);
                    let slot = match self.voices.iter().position(Option::is_none) {
                        Some(free) => free,
                        None => quietest(&self.voices),
                    };
                    if let Some(slot) = self.voices.get_mut(slot)
                        && let Some(old) = slot.replace(voice)
                    {
                        retire(&mut self.trash, Trash::Clip(old.clip));
                    }
                }
                Command::Add(source, gone, music) => {
                    if self.sources.len() < SOURCES && !gone.load(Ordering::Relaxed) {
                        self.sources.push((source, gone, music));
                    } else {
                        retire(&mut self.trash, Trash::Source(source, gone));
                    }
                }
            }
        }
    }
}

/// With every voice sounding, the one a new sound takes the place of: the
/// quietest, and of those as quiet the one furthest through its clip.
fn quietest(voices: &[Option<Voice>]) -> usize {
    // (Every slot is sounding when this is asked; an empty one would go first.)
    let key = |v: &Option<Voice>| {
        v.as_ref().map_or((0.0, 1.0), |v| {
            let level = v.left.abs().max(v.right.abs());
            (level, v.at / v.clip.0.len().max(1) as f64)
        })
    };
    let quieter = |a: &Option<Voice>, b: &Option<Voice>| {
        let ((la, ta), (lb, tb)) = (key(a), key(b));
        la.total_cmp(&lb).then(tb.total_cmp(&ta))
    };
    voices
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| quieter(a, b))
        .map_or(0, |(i, _)| i)
}

/// Hands `t` to the music thread to drop. The callers check for room
/// first; were there none, it is leaked rather than freed here.
fn retire(trash: &mut Producer<Trash>, t: Trash) {
    if let Err(rtrb::PushError::Full(t)) = trash.push(t) {
        std::mem::forget(t);
    }
}

/// A deck the music thread plays, and the ring position (in frames) where
/// the last chunk it rendered ends: set under the deck's lock, so that read
/// under the same lock it matches the deck's own position.
#[derive(Clone)]
struct Track {
    id: u64,
    deck: Arc<Mutex<dyn Render>>,
    upto: Arc<AtomicU64>,
}

/// A manual output's mixer, run by [`Out::advance`] as the callback runs
/// it, and the ring it hands what it lets go of to.
struct Manual {
    mixer: Mixer,
    trash: Consumer<Trash>,
}

struct Inner {
    /// The decks the music thread plays.
    tracks: Mutex<Vec<Track>>,
    /// To the callback's mixer; None with nothing to hear.
    commands: Option<Mutex<Producer<Command>>>,
    /// The master volume and the music's own, read by the callback.
    volume: Knob,
    music_volume: Knob,
    output: Option<Output>,
    stats: Arc<Stats>,
    /// Tells the callback to stop, once the last handle is gone.
    stop: Arc<AtomicBool>,
    next: AtomicU64,
    /// No threads: everything advances when the owner says
    /// ([`Out::advance`]), through this mixer.
    manual: Option<Mutex<Manual>>,
    /// Where the device and the decks are, in music frames.
    clock: crate::time::Clock,
    /// Frames a manual output's decks have rendered, all told.
    advanced: AtomicU64,
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let short = self.stats.underruns.load(Ordering::Relaxed);
        if short > 0 {
            eprintln!("sound: the music fell behind the device {short} times (heard as gaps)");
        }
    }
}

/// The process's sound output, cheap to clone and hand to whoever makes
/// sound (a game that hosts others hands them its own).
#[derive(Clone)]
pub struct Out {
    inner: Arc<Inner>,
}

impl Out {
    /// The system's output, or with `GAMETA_MUTE` set or no device, decks
    /// played in silence at real time.
    pub fn start() -> Out {
        if std::env::var_os("GAMETA_MUTE").is_some() {
            return Out::silent();
        }
        Out::threaded(|source| crate::device::stream(SR as u32, source))
    }

    /// No device: decks played in silence at real time, as with no device.
    pub fn silent() -> Out {
        Out::threaded(|_| None)
    }

    /// No device and no threads: each [`Out::advance`] renders what the
    /// device would have played. For tests and headless runs, which drive
    /// time themselves.
    pub fn manual() -> Out {
        let (commands, taken) = RingBuffer::new(QUEUE);
        let (thrown, trash) = RingBuffer::new(TRASH);
        let stats = Arc::new(Stats::new());
        let mixer = Mixer::new(taken, thrown, Arc::clone(&stats));
        let volumes = (mixer.target.clone(), mixer.music_target.clone());
        let manual = Manual { mixer, trash };
        let inner = Inner::new(
            None,
            Some(Mutex::new(commands)),
            volumes,
            stats,
            Arc::default(),
            Some(Mutex::new(manual)),
            crate::time::Clock::new(),
        );
        Out {
            inner: Arc::new(inner),
        }
    }

    /// An output whose audio callback `open` starts (giving `None` when
    /// nothing will play), and the music thread behind it.
    pub(crate) fn threaded(
        open: impl FnOnce(Box<dyn FnMut(&mut [f32]) -> bool + Send>) -> Option<Output>,
    ) -> Out {
        let epoch = Instant::now();
        Out::threaded_at(open, Box::new(move || epoch.elapsed().as_secs_f64()))
    }

    /// [`Out::threaded`] with the music thread keeping time, while nothing
    /// plays, by `now` (seconds from any fixed moment, never going back).
    fn threaded_at(
        open: impl FnOnce(Box<dyn FnMut(&mut [f32]) -> bool + Send>) -> Option<Output>,
        now: Now,
    ) -> Out {
        let (commands, taken) = RingBuffer::new(QUEUE);
        let (thrown, trash) = RingBuffer::new(TRASH);
        let (ahead, mut ring) = RingBuffer::new(LEAD * 2);
        let stats = Arc::new(Stats::new());
        let stop = Arc::new(AtomicBool::new(false));
        let clock = crate::time::Clock::new();
        let mut mixer = Mixer::new(taken, thrown, Arc::clone(&stats));
        let volumes = (mixer.target.clone(), mixer.music_target.clone());
        let (halt, counts, told) = (Arc::clone(&stop), Arc::clone(&stats), clock.clone());
        let output = open(Box::new(move |out: &mut [f32]| {
            if halt.load(Ordering::Relaxed) {
                return false;
            }
            mixer.fill(out, |music| {
                let (took, short) = ring.pop_partial_slice(music);
                let took = took.len() as u64 / 2;
                if !short.is_empty() && counts.primed.load(Ordering::Relaxed) {
                    counts.underruns.fetch_add(1, Ordering::Relaxed);
                }
                short.fill(0.0);
                // The synths that run after the music read where it is.
                told.tell_now(counts.took(took));
            });
            true
        }));
        let commands = output.as_ref().map(|_| Mutex::new(commands));
        let inner = Inner::new(output, commands, volumes, stats, stop, None, clock);
        let inner = Arc::new(inner);
        let weak = Arc::downgrade(&inner);
        let _ = std::thread::Builder::new()
            .name("music".into())
            .spawn(move || run_music(weak, ahead, trash, now));
        Out { inner }
    }

    /// Made by [`Out::manual`]: decks advance only when told.
    pub fn is_manual(&self) -> bool {
        self.inner.manual.is_some()
    }

    /// On an [`Out::manual`]: the next `frames` as the device would be
    /// given them (interleaved stereo), [`Out::advance_into`] a new buffer.
    /// On a real output, whose threads keep time, nothing.
    pub fn advance(&self, frames: usize) -> Vec<f32> {
        if !self.is_manual() {
            return Vec::new();
        }
        let mut out = vec![0.0f32; frames * 2];
        self.advance_into(&mut out);
        out
    }

    /// On an [`Out::manual`]: fills `out` (interleaved stereo) with the next
    /// frames as the device would be given them: every deck rendered a
    /// chunk at a time, as the music thread renders them, then the
    /// callback's own mixer over them (the music's volume, effects, synths,
    /// the master volume and the curve). It allocates and frees nothing
    /// that the device's path would not. On a real output, nothing is done.
    pub fn advance_into(&self, out: &mut [f32]) {
        let Some(manual) = &self.inner.manual else {
            return;
        };
        let (Ok(mut m), Ok(tracks)) = (manual.lock(), self.inner.tracks.lock()) else {
            return;
        };
        let (mut music, mut one) = ([0.0f32; CHUNK * 2], [0.0f32; CHUNK * 2]);
        for chunk in out.chunks_mut(CHUNK * 2) {
            let frames = chunk.len() as u64 / 2;
            let at = self.inner.advanced.fetch_add(frames, Ordering::Relaxed);
            self.inner.clock.tell_rendering(at);
            self.inner.clock.tell_now(at);
            let n = chunk.len();
            let (Some(music), Some(one)) = (music.get_mut(..n), one.get_mut(..n)) else {
                continue;
            };
            music.fill(0.0);
            for Track { deck, upto, .. } in tracks.iter() {
                one.fill(0.0);
                if let Ok(mut d) = deck.lock() {
                    d.render(one);
                    upto.store(at + frames, Ordering::Release);
                }
                for (m, s) in music.iter_mut().zip(one.iter()) {
                    *m += s;
                }
            }
            m.mixer.fill(chunk, |o| o.copy_from_slice(music));
        }
        drop(tracks);
        while m.trash.pop().is_ok() {}
    }

    /// Sound is coming out of a device right now.
    pub fn audible(&self) -> bool {
        self.state() == Some(State::Playing)
    }

    /// The device's state; None when there is none (muted, no device, manual).
    pub fn state(&self) -> Option<State> {
        self.inner.output.as_ref().map(Output::state)
    }

    /// Plays `render` from now on, beside whatever else plays.
    pub fn music<T: Render + 'static>(&self, render: T) -> Music<T> {
        let shared = Arc::new(Mutex::new(render));
        let id = self.inner.next.fetch_add(1, Ordering::Relaxed);
        let upto = Arc::new(AtomicU64::new(0));
        let deck: Arc<Mutex<dyn Render>> = shared.clone();
        if let Ok(mut tracks) = self.inner.tracks.lock() {
            tracks.push(Track {
                id,
                deck,
                upto: Arc::clone(&upto),
            });
        }
        Music {
            shared,
            id,
            upto,
            out: self.clone(),
        }
    }

    /// Sounds `clip` once as `hear` says (on a manual output, in its next
    /// [`Out::advance`]). False, and nothing is queued, when it won't be
    /// heard: the device isn't playing (so nothing piles up to burst out
    /// when it comes back), the queue is full, or one of `hear`'s numbers
    /// is not a number.
    pub fn play(&self, clip: &Clip, hear: Hear) -> bool {
        let Hear {
            gain,
            pan,
            pitch,
            delay,
        } = hear;
        [gain, pan, pitch, delay].iter().all(|v| v.is_finite())
            && (self.audible() || self.is_manual())
            && self.send(Command::Play(clip.clone(), hear))
    }

    /// Runs `source` on the audio callback until the handle is dropped.
    /// Dropping it always takes the source off, queue full or not.
    pub fn add(&self, source: impl Source + 'static) -> Sound {
        self.add_as(Box::new(source), false)
    }

    /// As [`Out::add`], heard as part of the music: added to the decks'
    /// music before the music's volume ([`Out::music_volume`]), so it
    /// follows that volume. Still run on the callback, so what it plays is
    /// heard in the next buffer, not behind the music rendered ahead.
    pub fn add_music(&self, source: impl Source + 'static) -> Sound {
        self.add_as(Box::new(source), true)
    }

    fn add_as(&self, source: Box<dyn Source>, music: bool) -> Sound {
        let gone = Arc::new(AtomicBool::new(false));
        let sounding = self.send(Command::Add(source, Arc::clone(&gone), music));
        Sound { gone, sounding }
    }

    /// Where the device and the decks are, in music frames: what a
    /// [`Source`] reads to place a sound on a deck's beat.
    pub fn clock(&self) -> crate::time::Clock {
        self.inner.clock.clone()
    }

    /// How long the device takes to play a callback's sound, as it last
    /// reported; None when it hasn't said (or there is none).
    pub fn latency(&self) -> Option<f32> {
        let o = self.inner.output.as_ref()?;
        o.latency().map(|d| d.as_secs_f32())
    }

    /// The music frame being heard now, as [`crate::time::Clock`] counts
    /// them (the frame the device plays, between two callbacks by the time
    /// since the last), before the device's own latency ([`Out::latency`]):
    /// what a game keeps its own time by, so that what it does lands on
    /// what is heard. On a manual output, the frames its decks have been
    /// advanced by. None when nothing is heard (no device, or it is down).
    pub fn heard(&self) -> Option<f64> {
        if self.is_manual() {
            return Some(self.inner.advanced.load(Ordering::Relaxed) as f64);
        }
        self.audible().then(|| self.inner.stats.heard()).flatten()
    }

    /// The master volume, 1 as rendered; glides there. Never lost: it is
    /// a number the callback reads, not a command in its queue. A volume
    /// that is not a number is not taken: the last said holds.
    pub fn volume(&self, volume: f32) {
        if volume.is_finite() {
            self.inner.volume.set(volume.max(0.0));
        }
    }

    /// The music's own volume, under the master's, 1 as rendered; glides
    /// there. Voices and synths are not touched by it. As [`Out::volume`],
    /// one that is not a number is not taken.
    pub fn music_volume(&self, volume: f32) {
        if volume.is_finite() {
            self.inner.music_volume.set(volume.max(0.0));
        }
    }

    /// Decks attached now.
    pub fn decks(&self) -> usize {
        self.inner.tracks.lock().map_or(0, |t| t.len())
    }

    /// Effect voices and synths sounding, as the callback last saw them.
    pub fn sounding(&self) -> (usize, usize) {
        let s = &self.inner.stats;
        (
            s.voices.load(Ordering::Relaxed),
            s.sources.load(Ordering::Relaxed),
        )
    }

    /// Callbacks that ran short of music since the start (the music thread
    /// fell behind).
    pub fn underruns(&self) -> usize {
        self.inner.stats.underruns.load(Ordering::Relaxed)
    }

    fn send(&self, command: Command) -> bool {
        let Some(commands) = &self.inner.commands else {
            return false;
        };
        // The game side's lock: several game threads may share one Out.
        commands.lock().is_ok_and(|mut c| c.push(command).is_ok())
    }

    fn detach(&self, id: u64) {
        // The deck is dropped here or on the music thread, never the callback.
        let gone = self.inner.tracks.lock().ok().and_then(|mut t| {
            let i = t.iter().position(|d| d.id == id)?;
            Some(t.swap_remove(i))
        });
        drop(gone);
    }
}

impl Inner {
    fn new(
        output: Option<Output>,
        commands: Option<Mutex<Producer<Command>>>,
        (volume, music_volume): (Knob, Knob),
        stats: Arc<Stats>,
        stop: Arc<AtomicBool>,
        manual: Option<Mutex<Manual>>,
        clock: crate::time::Clock,
    ) -> Inner {
        Inner {
            tracks: Mutex::new(Vec::new()),
            commands,
            volume,
            music_volume,
            output,
            stats,
            stop,
            next: AtomicU64::new(0),
            manual,
            clock,
            advanced: AtomicU64::new(0),
        }
    }
}

/// Whole chunks the decks are owed in silence, `secs` after it began with
/// `done` frames rendered since: the time passed, at most [`CATCH_UP`]
/// seconds of it at once (the rest is owed still).
fn chunks_owed(secs: f64, done: u64) -> u64 {
    let owed = secs * f64::from(SR) - done as f64;
    owed.min(CATCH_UP * f64::from(SR)).max(0.0) as u64 / CHUNK as u64
}

/// The time the music thread keeps while nothing plays: seconds from any
/// fixed moment.
type Now = Box<dyn Fn() -> f64 + Send>;

/// The music thread: renders the decks into the ring while the device
/// plays, at the time `now` keeps in silence otherwise; drops what the
/// callback let go.
fn run_music(inner: Weak<Inner>, mut ring: Producer<f32>, mut trash: Consumer<Trash>, now: Now) {
    let mut decks: Vec<Track> = Vec::new();
    // Frames pushed into the ring, all told.
    let mut pushed = 0u64;
    let (mut mix, mut one) = (vec![0.0f32; CHUNK * 2], vec![0.0f32; CHUNK * 2]);
    // The clock while nothing plays: since when, frames done.
    let mut clock: Option<(f64, u64)> = None;
    loop {
        let Some(inner) = inner.upgrade() else {
            return;
        };
        let playing = inner
            .output
            .as_ref()
            .is_some_and(|o| o.state() == State::Playing);
        let due = if playing {
            clock = None;
            ring.slots() / 2 / CHUNK
        } else {
            let (since, done) = clock.get_or_insert_with(|| (now(), 0));
            let owed = chunks_owed(now() - *since, *done);
            *done += owed * CHUNK as u64;
            owed as usize
        };
        if due > 0
            && let Ok(tracks) = inner.tracks.lock()
        {
            decks.clear();
            decks.extend(tracks.iter().cloned());
        }
        for _ in 0..due {
            mix.fill(0.0);
            inner.clock.tell_rendering(pushed);
            for Track { deck, upto, .. } in &decks {
                one.fill(0.0);
                if let Ok(mut d) = deck.lock() {
                    d.render(&mut one);
                    upto.store(pushed + CHUNK as u64, Ordering::Release);
                }
                for (m, s) in mix.iter_mut().zip(&one) {
                    *m += s;
                }
            }
            if playing {
                // It fits: `due` counted the ring's room.
                let _ = ring.push_partial_slice(&mix);
                pushed += CHUNK as u64;
            }
        }
        inner.stats.primed.store(true, Ordering::Relaxed);
        while let Ok(t) = trash.pop() {
            drop(t);
        }
        // A detached deck may end here, off the callback.
        decks.clear();
        drop(inner);
        std::thread::sleep(NAP);
    }
}

/// A deck (or anything [`Render`]) playing on an [`Out`]; dropping it takes
/// it off.
pub struct Music<T> {
    shared: Arc<Mutex<T>>,
    id: u64,
    upto: Arc<AtomicU64>,
    out: Out,
}

impl<T> Music<T> {
    /// Reads or changes the deck. The music thread renders it under the
    /// same lock, a chunk at a time, so keep the work here short.
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.shared.lock().ok().map(|mut d| f(&mut d))
    }

    /// Reads or changes the deck unless the music thread is rendering it
    /// right now (then None, and nothing is done): for a game's frame,
    /// which must never wait on the music.
    pub fn try_with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.shared.try_lock().ok().map(|mut d| f(&mut d))
    }

    /// The deck itself, under the lock [`Music::with`] takes.
    pub fn lock(&self) -> Option<std::sync::MutexGuard<'_, T>> {
        self.shared.lock().ok()
    }

    pub fn out(&self) -> &Out {
        &self.out
    }

    /// Seconds between what this deck has rendered (its position now) and
    /// what the device has played of it, not counting the device's own
    /// latency ([`Out::latency`]): the music rendered ahead, in the ring and
    /// in the callback playing now. Read it while holding [`Music::lock`]
    /// for a figure that matches the deck's position. None when nothing
    /// is heard.
    pub fn lag(&self) -> Option<f32> {
        if !self.out.audible() {
            return None;
        }
        let upto = self.upto.load(Ordering::Acquire) as f64;
        let heard = self.out.inner.stats.heard()?;
        Some(((upto - heard).max(0.0) / f64::from(SR)) as f32)
    }
}

impl<T> Drop for Music<T> {
    fn drop(&mut self) {
        self.out.detach(self.id);
    }
}

/// A [`Source`] running on an [`Out`]; dropping it takes it off.
pub struct Sound {
    /// Raised on drop; the callback takes the source off when it sees it.
    gone: Arc<AtomicBool>,
    sounding: bool,
}

impl Sound {
    /// False when the source could not be sent (nothing plays, or the
    /// queue is full). The callback also drops one past [`SOURCES`].
    pub fn sounding(&self) -> bool {
        self.sounding
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.gone.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests;
