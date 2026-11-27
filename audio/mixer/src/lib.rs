//! The sequencer: the one deck on the output, and the only thing that
//! makes sound. It owns the song's clock and plays every track's notes
//! through the track's instrument, each note from the sample its tick
//! falls on. Every track, whatever it sounds on, goes the same way: its
//! strip (level, mute, solo), its pan, and its send to the one room and
//! the song's echo; then the whole band through the song's tape and one
//! master (low cut, glue, limiter). A track may also be ducked by another
//! track's notes, go through inserts of its own before its strip, and be
//! summed with others in a group with its own fader, compressor and sends
//! before the master ([`fx`]): none of it is there until asked for. The
//! master rides no loudness unless
//! told to ([`Seq::ride`]: a game's door does): a soft passage stays as
//! soft as it is played.
//!
//! On the music thread it allocates, frees and waits for nothing: a
//! track's notes are swapped in whole behind an `Arc` under the deck's
//! lock, and what they replace comes back to be dropped by the caller.

use dsp::SR;
use dsp::{Cassette, Guitar, Master, MasterSettings, PingPong, Reverb};
use instruments::{CHANNELS, Channel, Patch, Play, Synth, Voice, rig};
use play::Render;
use song::{BAR, Note, Song, Sound, TICKS};
use std::f32::consts::SQRT_2;
use std::path::Path;
use std::sync::Arc;

pub use fx::{Duck, Glue, Group, Inserts};
pub use song::Strip;

pub mod fx;

/// Tests count allocations inside `assert_no_alloc` scopes (the render on
/// the music thread); everywhere else this passes straight on.
#[cfg(test)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

/// The most frames rendered at a time: a buffer is cut into pieces no
/// longer than this, so the scratch buffers are made once.
const PIECE: usize = 256;
/// The master: a low cut, a glue that only touches the loudest peaks
/// (from 3 dB under full scale), and a limiter whose ceiling is the
/// loudest sample the mix leaves at (-1 dB), riding nothing.
const MASTER: MasterSettings = MasterSettings {
    glue: 0.7,
    ratio: 2.0,
    range: 1.0,
    ..MasterSettings::BAND
};
/// The one room: the rack's own mix had it, about four seconds long. It
/// allocates. A door's hits are put in one as the band's room.
pub fn room() -> Reverb {
    let mut room = Reverb::new(SR);
    room.decay(1.2 + 0.55 * 5.0);
    room.damp = 0.25 + 0.3 * 0.45;
    room
}

/// Seconds a ride reads each track over before a song plays, from its own
/// first notes.
const READ_SECONDS: f32 = 1.0;
/// How much of a track's send reaches the room.
pub const SEND: f32 = 0.86;

/// What a track sounds on.
pub enum Sounding {
    /// A channel of the rack, set to this (with the rig a string voice
    /// plays on).
    Rack(usize, Box<Channel>, Option<Box<Guitar>>),
    /// A voice of its own.
    Own(Box<dyn Voice>),
}

impl Sounding {
    /// Channel `ch` of the rack as `patch` (its track's strip places it
    /// and sends it to the room).
    pub fn rack(ch: usize, patch: Patch, mono: bool) -> Sounding {
        let channel = Channel {
            patch,
            gain: 0.6,
            pan: 0.0,
            verb: 0.0,
            echo: 0.0,
            mono,
            mute: false,
            level: 0.0,
        };
        let strings = match patch {
            Patch::Str(p) => Some(Box::new(rig(p, ch))),
            _ => None,
        };
        Sounding::Rack(ch, Box::new(channel), strings)
    }
}

/// A track as it plays.
pub struct Track {
    pub id: u64,
    pub strip: Strip,
    /// Where it sits, -1 left .. 1 right, and how much of it goes to the
    /// room, 0..1.
    pub pan: f32,
    pub room: f32,
    /// Its instrument's trim ([`instruments::Instrument::trim`]).
    pub trim: f32,
    /// Its level as written (its strip's when it was made): what a ride
    /// reads it at, whatever its fader does since ([`Seq::ride`]).
    written: f32,
    /// While the band is read as written ([`Seq::warm`]): its energy at
    /// that level over the frames it played, and how many frames.
    read: (f32, usize),
    /// How loud it is lately (a peak follower), after its strip.
    pub meter: f32,
    /// What ducks it, its inserts, and the group it is summed in (its
    /// place in the deck's groups; none: straight to the master).
    duck: Option<fx::Ducking>,
    chain: fx::Chain,
    group: Option<usize>,
    /// The loudest note it started at the moment notes last started.
    hit: f32,
    sound: Sounding,
    /// Its notes, in the order of their ticks.
    notes: Arc<[Note]>,
    /// The first note not played yet.
    next: usize,
    /// Frames it has been silent at its strip, and the tick it fell
    /// asleep on (of this round: below zero, in one before).
    quiet: u64,
    slept: i64,
    /// Its instrument holds a note for as long as it is written
    /// ([`instruments::Voice::holds`]; on the rack, a pad).
    holds: bool,
}

impl Track {
    pub fn new(id: u64, sound: Sounding, strip: Strip, notes: Arc<[Note]>) -> Track {
        let holds = match &sound {
            Sounding::Own(v) => v.holds(),
            Sounding::Rack(..) => false,
        };
        Track {
            id,
            strip,
            pan: 0.0,
            room: 0.0,
            trim: 1.0,
            written: strip.level,
            read: (0.0, 0),
            meter: 0.0,
            duck: None,
            chain: fx::Chain::default(),
            group: None,
            hit: 0.0,
            sound,
            notes,
            next: 0,
            quiet: 0,
            slept: 0,
            holds,
        }
    }

    /// Silent at its strip long enough to sleep ([`SLEEP`]).
    fn asleep(&self) -> bool {
        self.quiet > SLEEP
    }

    /// Asleep long enough for what it let go of to have faded: no longer
    /// rendered ([`LET_GO`]).
    fn still(&self) -> bool {
        self.quiet > SLEEP + LET_GO
    }

    /// `track` as a deck plays it, its instrument made anew: a voice of
    /// the rack on channel `channel` (a free one of the deck it is for),
    /// any other instrument on a voice of its own. It allocates.
    pub fn of(track: &song::Track, channel: Option<usize>) -> Track {
        let seed = (track.id as u32).wrapping_mul(2_654_435_761);
        let sound = match track.instrument.rack() {
            Some(patch) => channel.map(|ch| Sounding::rack(ch, patch, track.mono)),
            None => track.instrument.voice(seed).map(Sounding::Own),
        };
        // A track with nothing to sound on is a silent channel past the rack's.
        let sound = sound.unwrap_or_else(|| Sounding::rack(CHANNELS, Patch::Kit, false));
        let mut t = Track {
            pan: track.pan,
            room: track.room,
            trim: track.instrument.trim(),
            ..Track::new(track.id, sound, track.strip, track.notes())
        };
        if let Sounding::Rack(..) = t.sound {
            t.holds = track.instrument.kind() == instruments::Kind::Pad;
        }
        t
    }

    /// Whether it has something to sound on.
    pub fn heard(&self) -> bool {
        !matches!(&self.sound, Sounding::Rack(ch, ..) if *ch >= CHANNELS)
    }

    /// It is ducked as `duck` says from now on (none: never).
    pub fn set_duck(&mut self, duck: Option<Duck>) {
        self.duck = duck.map(fx::Ducking::new);
    }

    pub fn duck(&self) -> Option<Duck> {
        self.duck.map(|d| d.set)
    }

    /// It goes through `inserts` from now on; its filters keep what they
    /// hold, so nothing jumps.
    pub fn set_inserts(&mut self, inserts: Inserts) {
        self.chain.set(inserts);
    }
}

/// What a deck hands back to be dropped off the music thread.
pub type Dropped = Option<(Track, Option<Guitar>)>;

/// The fewest frames rendered between two moments notes start at: notes
/// closer together than this (a sixth of a millisecond) start together,
/// so a buffer is cut into a bounded number of pieces however its notes
/// crowd.
pub const GRAIN: usize = 8;
/// The most notes a track starts at one moment; more than its instrument
/// has voices for would only cut each other off.
pub const AT_ONCE: usize = 16;

/// How near a moment a frame may be and still be it, in frames: what the
/// clock's arithmetic may be off by.
const NEAR: f64 = 1e-3;

/// Notes the deck remembers having started, at most.
pub const LOG: usize = 256;
/// Frames a track is silent at its strip (level 0, muted, or another
/// soloed) before it sleeps: what it rang with is let go, it starts no
/// notes and is not rendered until its strip opens again. A song's
/// roles out of the band by intensity, or held shut, cost nothing then.
/// Woken, a track whose instrument holds its notes (a pad, a drone, a
/// bowed or blown lead: [`instruments::Voice::holds`]) sounds again those
/// that would be sounding, for what is left of them; a struck or plucked
/// one (a drum, a plucked string) sounds nothing until its next note, as
/// sounding one again would be a new hit.
pub const SLEEP: u64 = 44_100;
/// Frames a sleeping track is still rendered (unheard) after it has let
/// go, so what it let go of fades as its instrument lets go (a choke, a
/// release) before it is stopped: stopped mid-fade, the rest of it would
/// sound when the track woke.
pub const LET_GO: u64 = 44_100;

/// A note as the deck started it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Struck {
    /// The track that played it.
    pub track: u64,
    /// What it sounded: for a kit, which drum ([`Sound::Drum`]).
    pub sound: Sound,
    pub loud: f32,
    /// The beat of the song it started on.
    pub beat: f64,
}

/// The song as it plays: its tempo, length and position, and its tracks.
pub struct Seq {
    pub bpm: f32,
    pub bars: u32,
    pub playing: bool,
    /// At the song's end it starts again (a game's music) instead of
    /// stopping (a song being made).
    pub looping: bool,
    /// How much of the room is heard: 1 as mixed, 0 dry.
    pub space: f32,
    /// The tape and echo the band plays through ([`Seq::set_bus`]).
    bus: song::Bus,
    /// Beats from the song's start, as rendered.
    pub beat: f64,
    pub tracks: Vec<Track>,
    /// The last [`LOG`] notes started, note `n` (counted from the first
    /// ever) at place `n % LOG`; and how many were started, ever.
    pub struck: Vec<Struck>,
    pub logged: u64,
    /// The pieces the last render was cut into, and the notes it started:
    /// what its work is bounded by, with the instruments' fixed voices.
    pub pieces: usize,
    pub started: usize,
    /// Frames until notes are next looked for: decided where notes last
    /// started, so the song plays the same however its frames are asked
    /// for.
    wait: usize,
    /// It has come round: the notes of a round before this one played.
    turned: bool,
    /// The voices of the rack, each channel a track's.
    rack: Synth,
    /// What each channel of the rack sounds in a piece ([`Synth::stems`]).
    stems: Vec<f32>,
    /// The one room every track is sent to, the echo, the tape and the
    /// master the band plays through.
    room: Reverb,
    echo: PingPong,
    tape: Cassette,
    master: Master,
    /// The ride ([`Seq::ride`]): how far it may go either way, and the
    /// song's gain; and whether the band is being read for it.
    ride: (f32, f32),
    reading: bool,
    scratch: Vec<f32>,
    /// What a piece sends to the room and to the echo.
    send: Vec<f32>,
    echoed: Vec<f32>,
    /// The groups tracks are summed in ([`Seq::group`]).
    groups: Vec<fx::Grouped>,
}

impl Seq {
    pub fn new(bpm: f32, bars: u32) -> Seq {
        Seq {
            bpm,
            bars,
            playing: false,
            looping: false,
            space: 1.0,
            bus: song::Bus::default(),
            beat: 0.0,
            tracks: Vec::new(),
            struck: vec![
                Struck {
                    track: 0,
                    sound: Sound::Pitch(0.0),
                    loud: 0.0,
                    beat: 0.0,
                };
                LOG
            ],
            logged: 0,
            pieces: 0,
            started: 0,
            wait: 0,
            turned: false,
            rack: instruments::rack(),
            stems: vec![0.0; CHANNELS * PIECE * 2],
            room: room(),
            echo: PingPong::new(SR),
            tape: Cassette::default(),
            master: Master::new(SR, MASTER),
            ride: (1.0, 1.0),
            reading: false,
            scratch: vec![0.0; PIECE * 2],
            send: vec![0.0; PIECE],
            echoed: vec![0.0; PIECE],
            groups: Vec::new(),
        }
    }

    /// A deck for `song` as it is now, from its start, playing.
    pub fn of(song: &Song) -> Seq {
        let mut seq = Seq::new(song.bpm, song.bars());
        seq.playing = true;
        seq.set_bus(song.bus);
        for t in &song.tracks {
            seq.put(seq.tracks.len(), t);
        }
        seq
    }

    /// The band plays through `bus` from now on: its tape, its echo (a
    /// dotted eighth at the tempo played, each track's send to the room
    /// sent to it as much as the bus says), and its level into the master.
    /// It allocates nothing: the music thread may call it.
    pub fn set_bus(&mut self, bus: song::Bus) {
        let within = |x: f32, most: f32, or: f32| {
            if x.is_finite() {
                x.clamp(0.0, most)
            } else {
                or
            }
        };
        self.bus = song::Bus {
            lofi: within(bus.lofi, 1.0, 0.0),
            echo: within(bus.echo, 1.0, 0.0),
            level: within(bus.level, 4.0, 1.0),
        };
        self.tape.set(SR, self.bus.lofi);
        self.echo();
    }

    /// How far the band's loudness is ridden toward one level, times
    /// either way: 1 (as made) not at all, as the studio plays a song. A
    /// game's door rides its music, so that one song sounds as loud as
    /// another under the game. The ride is one gain for the song, read by
    /// [`Seq::warm`] from the band as written (each track's own sound at
    /// the level it was made with, before its fader, mute or solo, a track
    /// shut from the start too) before a note is heard: it evens one song
    /// against another and never undoes what moves the faders (a game's
    /// intensity, a role held shut) or what the song itself does (a quiet
    /// section stays quiet). Set it before warming the deck. It allocates
    /// nothing.
    pub fn ride(&mut self, range: f32) {
        self.ride.0 = range.max(1.0);
    }

    /// The gain the bus puts on the band before the master: the bus's
    /// level and the ride's gain ([`Seq::ride`]).
    pub fn gain(&self) -> f32 {
        self.bus.level * if self.ride.0 > 1.0 { self.ride.1 } else { 1.0 }
    }

    /// The echo as the bus has it, a dotted eighth at the tempo played
    /// now.
    fn echo(&mut self) {
        let dotted = 0.75 * 60.0 / self.bpm.max(1.0);
        self.echo.time = dotted.clamp(0.05, 1.9) * SR;
        self.echo.feedback = 0.25 + 0.3 * self.bus.echo;
    }

    /// A channel of the rack no track plays on.
    pub fn free_channel(&self) -> Option<usize> {
        let used = |ch: usize| {
            let on = |t: &Track| matches!(&t.sound, Sounding::Rack(c, ..) if *c == ch);
            self.tracks.iter().any(on)
        };
        (0..CHANNELS).find(|ch| !used(*ch))
    }

    /// Makes `track`'s instrument and puts it at place `at` of the list,
    /// playing its notes on from where the song is. False when it is
    /// silent: its instrument is the rack's and every channel is taken.
    /// It allocates; a deck that is playing takes a track in two steps
    /// instead, [`Track::of`] off its lock and [`Seq::add`] under it.
    pub fn put(&mut self, at: usize, track: &song::Track) -> bool {
        let slot = Track::of(track, self.free_channel());
        let heard = slot.heard();
        drop(self.add(at, slot));
        heard
    }

    /// Runs two seconds of silence through everything it plays on and
    /// leaves the song where it was: every buffer it will write to has
    /// been written to once, so the pages are there before the music
    /// thread first touches them. A deck that rides ([`Seq::ride`]) first
    /// reads every track as written (each from its own first notes, every
    /// strip open) for the ride's gain. It allocates and takes a moment:
    /// call it where the deck is made, off the music thread.
    pub fn warm(&mut self) {
        if self.ride.0 > 1.0 {
            self.read_as_written();
        }
        let (beat, playing, looping, turned) = (self.beat, self.playing, self.looping, self.turned);
        let empty: Arc<[Note]> = Arc::from(Vec::new());
        let notes: Vec<Arc<[Note]>> = self
            .tracks
            .iter_mut()
            .map(|t| std::mem::replace(&mut t.notes, Arc::clone(&empty)))
            .collect();
        (self.playing, self.looping) = (true, true);
        let mut out = vec![0.0f32; PIECE * 2];
        for _ in 0..(2.0 * SR) as usize / PIECE {
            self.render(&mut out);
        }
        for (t, notes) in self.tracks.iter_mut().zip(notes) {
            t.notes = notes;
        }
        (self.playing, self.looping, self.turned) = (playing, looping, turned);
        self.seek(beat);
        (self.logged, self.pieces, self.started) = (0, 0, 0);
    }

    /// The ride's gain, from every track's power as written, read before
    /// the song plays: the band played, with every strip open, from the
    /// first notes of the tracks not read yet, for [`READ_SECONDS`], until
    /// every track is read (once for each time in the song a track first
    /// enters: each time reads those entering then, and the next is
    /// later); each track keeps its mean power over the first time it
    /// played. Then the strips, the clock and every room are as they were.
    /// It allocates: off the music thread.
    fn read_as_written(&mut self) {
        let (beat, playing, looping, turned) = (self.beat, self.playing, self.looping, self.turned);
        let strips: Vec<Strip> = self.tracks.iter().map(|t| t.strip).collect();
        for t in &mut self.tracks {
            t.strip = Strip {
                level: t.written,
                mute: false,
                solo: false,
            };
            t.quiet = 0;
        }
        (self.playing, self.looping, self.reading) = (true, true, true);
        let mut read: Vec<Option<f32>> = self
            .tracks
            .iter()
            .map(|t| t.notes.is_empty().then_some(0.0))
            .collect();
        let mut out = vec![0.0f32; PIECE * 2];
        // The first note of a track not read yet.
        let unread = |tracks: &[Track], read: &[Option<f32>]| {
            let unread = tracks.iter().zip(read).filter(|(_, r)| r.is_none());
            unread
                .filter_map(|(t, _)| t.notes.first().map(|n| n.at))
                .min()
        };
        while let Some(first) = unread(&self.tracks, &read) {
            self.seek(f64::from(first) / f64::from(TICKS));
            for t in &mut self.tracks {
                (t.quiet, t.read) = (0, (0.0, 0));
            }
            for _ in 0..(READ_SECONDS * SR) as usize / PIECE {
                self.render(&mut out);
            }
            // (Its mean power over the frames: what it plays.)
            for (t, r) in self.tracks.iter().zip(&mut read) {
                if r.is_none() && t.notes.first().is_some_and(|n| n.at <= first) {
                    *r = Some(t.read.0 / t.read.1.max(1) as f32);
                }
            }
        }
        self.reading = false;
        // What was read rings out (a pad's release, a string's ring) before
        // the song begins: silence until the band is silent, 2 s at most
        // (and the warming's own two seconds of silence after that).
        let empty: Arc<[Note]> = Arc::from(Vec::new());
        let notes: Vec<Arc<[Note]>> = self
            .tracks
            .iter_mut()
            .map(|t| std::mem::replace(&mut t.notes, Arc::clone(&empty)))
            .collect();
        self.hush();
        let quarter = (0.25 * SR) as usize / PIECE;
        for _ in 0..8 {
            let mut loudest = 0.0f32;
            for _ in 0..quarter {
                self.render(&mut out);
                loudest = out.iter().fold(loudest, |m, x| m.max(x.abs()));
            }
            if loudest < 1e-5 {
                break;
            }
        }
        for ((t, strip), notes) in self.tracks.iter_mut().zip(strips).zip(notes) {
            (t.strip, t.quiet, t.notes) = (strip, 0, notes);
        }
        // The rooms, the echo and the master hold nothing of what was read.
        (self.room, self.echo, self.master) = (room(), PingPong::new(SR), Master::new(SR, MASTER));
        self.echo();
        self.groups.iter_mut().for_each(fx::Grouped::rest);
        for t in &mut self.tracks {
            if let Some(d) = &mut t.duck {
                d.rest();
            }
        }
        let level = self.bus.level;
        let power = read.iter().flatten().sum::<f32>() * level * level;
        // (A band that plays nothing a ride could bring up is left as it is.)
        let floor = 0.001 * MASTER.target;
        let range = self.ride.0;
        self.ride.1 = if power > floor * floor {
            (MASTER.target / power.sqrt()).clamp(1.0 / range, range)
        } else {
            1.0
        };
        (self.playing, self.looping, self.turned) = (playing, looping, turned);
        self.seek(beat);
        (self.logged, self.pieces, self.started) = (0, 0, 0);
    }

    /// The notes started after the first `since` ever (the last [`LOG`]
    /// at most), oldest first.
    pub fn struck(&self, since: u64) -> impl Iterator<Item = Struck> + '_ {
        let from = since.max(self.logged.saturating_sub(LOG as u64));
        (from..self.logged).filter_map(|n| self.struck.get((n % LOG as u64) as usize).copied())
    }

    /// The song's last beat.
    pub fn end(&self) -> f64 {
        f64::from(self.bars) * f64::from(BAR)
    }

    /// Puts `track` at place `at` of the list, playing on from where the
    /// song is. What its channel of the rack held comes back.
    pub fn add(&mut self, at: usize, mut track: Track) -> Option<Guitar> {
        let mut old = None;
        if let Sounding::Rack(ch, channel, strings) = &mut track.sound {
            old = match strings.take() {
                Some(rig) => self.rack.put_rig(*ch, *rig),
                None => self.rack.take_rig(*ch),
            };
            self.rack.set_channel(*ch, **channel);
        }
        self.wait = 0;
        track.next = self.place(&track.notes);
        self.tracks.insert(at.min(self.tracks.len()), track);
        old
    }

    /// Takes track `id` out, the others playing on; it comes back, with
    /// what its channel of the rack held, to be dropped off the deck.
    pub fn remove(&mut self, id: u64) -> Option<(Track, Option<Guitar>)> {
        let i = self.tracks.iter().position(|t| t.id == id)?;
        let track = self.tracks.remove(i);
        let mut strings = None;
        if let Sounding::Rack(ch, ..) = &track.sound {
            self.rack.set_channel(*ch, Channel::default());
            strings = self.rack.take_rig(*ch);
        }
        Some((track, strings))
    }

    /// Track `id` plays `notes` from where the song is. What the deck
    /// lets go of comes back, to be dropped off the music thread: the
    /// notes the track had, or `notes` themselves when there is no such
    /// track.
    pub fn write(&mut self, id: u64, notes: Arc<[Note]>) -> Option<Arc<[Note]>> {
        self.wait = 0;
        let next = self.place(&notes);
        let Some(t) = self.tracks.iter_mut().find(|t| t.id == id) else {
            return Some(notes);
        };
        t.next = next;
        Some(std::mem::replace(&mut t.notes, notes))
    }

    /// The notes track `id` plays.
    pub fn notes(&self, id: u64) -> Option<&Arc<[Note]>> {
        self.tracks.iter().find(|t| t.id == id).map(|t| &t.notes)
    }

    pub fn strip(&mut self, id: u64) -> Option<&mut Strip> {
        self.tracks
            .iter_mut()
            .find(|t| t.id == id)
            .map(|t| &mut t.strip)
    }

    /// Track `id`, if the deck has it.
    pub fn track(&mut self, id: u64) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    /// How loud track `id` is lately: a peak follower after its inserts,
    /// its duck and its strip, falling over about a third of a second. It
    /// costs a look along the tracks: the music thread may read it.
    pub fn meter(&self, id: u64) -> Option<f32> {
        self.tracks.iter().find(|t| t.id == id).map(|t| t.meter)
    }

    /// Track `id` is ducked as `duck` says from now on (none: never).
    /// False when there is no such track. It allocates nothing.
    pub fn duck(&mut self, id: u64, duck: Option<Duck>) -> bool {
        self.track(id).map(|t| t.set_duck(duck)).is_some()
    }

    /// Track `id` goes through `inserts` from now on. False when there is
    /// no such track. It allocates nothing.
    pub fn inserts(&mut self, id: u64, inserts: Inserts) -> bool {
        self.track(id).map(|t| t.set_inserts(inserts)).is_some()
    }

    /// Group `name` is as `group` says from now on; its place among the
    /// groups comes back. A new group allocates: make it off the music
    /// thread. One already there takes the settings and allocates nothing.
    pub fn group(&mut self, name: &str, group: Group) -> usize {
        if let Some(at) = self.groups.iter().position(|g| g.name == name) {
            if let Some(g) = self.groups.get_mut(at) {
                g.set(group);
            }
            return at;
        }
        self.groups.push(fx::Grouped::new(name, group, PIECE));
        self.groups.len() - 1
    }

    /// Track `id` is summed in group `group` from now on (none: straight
    /// to the master). False, and nothing changes, when there is no such
    /// track or group. It allocates nothing.
    pub fn route(&mut self, id: u64, group: Option<&str>) -> bool {
        let at = match group {
            Some(name) => match self.groups.iter().position(|g| g.name == name) {
                Some(at) => Some(at),
                None => return false,
            },
            None => None,
        };
        self.track(id).map(|t| t.group = at).is_some()
    }

    /// How loud group `name` is lately, after its fader and compressor
    /// (as [`Seq::meter`] is for a track).
    pub fn group_meter(&self, name: &str) -> Option<f32> {
        self.groups.iter().find(|g| g.name == name).map(|g| g.meter)
    }

    /// The first of `notes` at or after where the song is.
    fn place(&self, notes: &[Note]) -> usize {
        let tick = (self.beat * f64::from(TICKS) - 1e-6).ceil().max(0.0) as u32;
        notes.partition_point(|n| n.at < tick)
    }

    /// Goes to `beat` (the nearest the song has): the notes written there
    /// play from it. A beat that is not a number is nowhere: the song stays
    /// where it is.
    pub fn seek(&mut self, beat: f64) {
        if beat.is_nan() {
            return;
        }
        self.beat = beat.clamp(0.0, self.end());
        self.wait = 0;
        self.hush();
        let tick = (self.beat * f64::from(TICKS) - 1e-6).ceil().max(0.0) as u32;
        for t in &mut self.tracks {
            t.next = t.notes.partition_point(|n| n.at < tick);
        }
    }

    /// Lets go of every note that sounds.
    pub fn hush(&mut self) {
        self.rack.release_all();
        for t in &mut self.tracks {
            if let Sounding::Own(v) = &mut t.sound {
                v.hush();
            }
        }
    }

    /// Starts every note due at the beat the song is on.
    fn strike(&mut self, spb: f64) {
        let now = self.beat + NEAR / spb;
        for t in &mut self.tracks {
            t.hit = 0.0;
            let mut at_once = 0;
            while let Some(n) = t.notes.get(t.next).copied() {
                if f64::from(n.at) / f64::from(TICKS) > now {
                    break;
                }
                t.next += 1;
                at_once += 1;
                if at_once > AT_ONCE || t.asleep() {
                    continue;
                }
                self.started += 1;
                if let Some(slot) = self.struck.get_mut((self.logged % LOG as u64) as usize) {
                    *slot = Struck {
                        track: t.id,
                        sound: n.sound,
                        loud: n.loud,
                        beat: f64::from(n.at) / f64::from(TICKS),
                    };
                }
                self.logged += 1;
                t.hit = t.hit.max(n.loud);
                let frames = (f64::from(n.len) / f64::from(TICKS) * spb).max(64.0) as u64;
                voice(&mut self.rack, &mut t.sound, &n, frames);
            }
        }
        // A track ducked by one that started a note dips from here.
        for i in 0..self.tracks.len() {
            let Some(by) = self.tracks.get(i).and_then(|t| t.duck).map(|d| d.set.by) else {
                continue;
            };
            let loud = self
                .tracks
                .iter()
                .find(|t| t.id == by)
                .map_or(0.0, |t| t.hit);
            if let Some(d) = self.tracks.get_mut(i).and_then(|t| t.duck.as_mut()) {
                d.hit(loud);
            }
        }
    }

    /// Frames until the next note of any track or the song's end, at most
    /// `most`.
    fn until(&self, spb: f64, most: usize) -> usize {
        let frames = |beat: f64| ((beat - self.beat) * spb - NEAR).ceil().max(0.0) as usize;
        let mut least = most.min(frames(self.end()));
        for t in &self.tracks {
            if let Some(n) = t.notes.get(t.next) {
                least = least.min(frames(f64::from(n.at) / f64::from(TICKS)));
            }
        }
        least
    }
}

/// Note `n` starts on `sound` (of a track on `rack`), to last `frames`.
fn voice(rack: &mut Synth, sound: &mut Sounding, n: &Note, frames: u64) {
    match sound {
        Sounding::Rack(ch, ..) => {
            let what = match n.sound {
                Sound::Pitch(p) | Sound::Stroke(p, _) => Play::Hz(dsp::hz(p)),
                Sound::Drum(word, tune) => Play::Word(word, tune),
            };
            rack.note(*ch, what, n.loud, frames);
        }
        Sounding::Own(v) => v.strike(n.sound, n.loud, frames),
    }
}

impl Render for Seq {
    fn render(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        // (Whoever sets the tempo, the echo follows it.)
        self.echo();
        if !self.playing {
            for t in &mut self.tracks {
                t.meter = 0.0;
            }
            for g in &mut self.groups {
                g.meter = 0.0;
            }
            return;
        }
        let soloing = self.tracks.iter().any(|t| t.strip.solo);
        let gain = |s: &Strip| {
            if !s.mute && (!soloing || s.solo) {
                s.level
            } else {
                0.0
            }
        };
        // A track silent long enough sleeps: what it rang with is let go.
        // Woken, one that holds its notes sounds again those still to
        // sound, also one of the round before that is held over the
        // round's turn (on the rack, which let nothing go, those begun
        // while it slept); a struck or plucked one, nothing: that would
        // be a hit.
        let frames = (out.len() / 2) as u64;
        let tick = (self.beat * f64::from(TICKS)).max(0.0) as i64;
        let round = (self.end() * f64::from(TICKS)).max(0.0) as i64;
        let turned = self.turned && round > 0;
        let per_tick = 60.0 / f64::from(self.bpm.max(1.0)) * f64::from(SR) / f64::from(TICKS);
        let rack = &mut self.rack;
        for t in &mut self.tracks {
            let was = t.asleep();
            t.quiet = if gain(&t.strip) > 0.0 {
                0
            } else {
                t.quiet + frames
            };
            if t.asleep() && !was {
                if let Sounding::Own(v) = &mut t.sound {
                    v.hush();
                }
                (t.meter, t.slept) = (0.0, tick);
            } else if was && !t.asleep() && t.holds {
                let from = match t.sound {
                    Sounding::Own(_) => i64::MIN,
                    Sounding::Rack(..) => t.slept,
                };
                // The notes of the round before, a round earlier, and
                // those of this round begun so far.
                let before = if turned { &*t.notes } else { &[] };
                let begun = t.notes.get(..t.next).unwrap_or_default();
                let rounds = [(before, round), (begun, 0)];
                for (n, earlier) in rounds.iter().flat_map(|(ns, r)| ns.iter().map(|n| (n, *r))) {
                    let at = i64::from(n.at) - earlier;
                    let left = at + i64::from(n.len) - tick;
                    if at >= from && left > 0 && !matches!(n.sound, Sound::Drum(..)) {
                        voice(
                            rack,
                            &mut t.sound,
                            n,
                            (left as f64 * per_tick).max(64.0) as u64,
                        );
                    }
                }
            }
        }
        (self.pieces, self.started) = (0, 0);
        let decay = (-1.0 / (0.3 * SR)).exp();
        let spb = 60.0 / f64::from(self.bpm.max(1.0)) * f64::from(SR);
        // Whole frames only: a sample over stays silent.
        let whole = out.len() - out.len() % 2;
        let (mut rest, _) = out.split_at_mut(whole);
        // (The ride: one gain for the song, read before it played.)
        let g = self.gain();
        while !rest.is_empty() {
            if self.wait == 0 {
                // Where notes start. The song's end is such a place: a
                // round lasts its bars to the frame, and what is over is
                // carried into the next.
                if (self.end() - self.beat) * spb < NEAR {
                    if self.looping && self.end() > 0.0 {
                        // Round again: what rings goes on ringing. A
                        // track asleep fell asleep a round earlier.
                        let round = (self.end() * f64::from(TICKS)) as i64;
                        self.beat = (self.beat - self.end()).max(0.0);
                        self.turned = true;
                        for t in &mut self.tracks {
                            t.next = 0;
                            t.slept = t.slept.saturating_sub(round);
                        }
                    } else {
                        self.playing = false;
                        self.hush();
                        break;
                    }
                }
                self.strike(spb);
                self.pieces += 1;
                // Notes closer than the grain start together, but the end
                // is the end.
                let to_end = ((self.end() - self.beat) * spb - NEAR).ceil().max(1.0);
                let grain = GRAIN.min(to_end as usize);
                self.wait = self.until(spb, PIECE).max(grain);
                if self.end() <= 0.0 {
                    self.wait = PIECE;
                }
            }
            let frames = self.wait.min(rest.len() / 2);
            self.wait -= frames;
            let (piece, later) = rest.split_at_mut(frames * 2);
            rest = later;
            let (Some(stems), Some(send), Some(echoed)) = (
                self.stems.get_mut(..CHANNELS * frames * 2),
                self.send.get_mut(..frames),
                self.echoed.get_mut(..frames),
            ) else {
                continue;
            };
            self.rack.stems(stems, frames);
            send.fill(0.0);
            echoed.fill(0.0);
            let fall = decay.powi(frames as i32);
            let echo = self.bus.echo;
            let reading = self.reading;
            for g in &mut self.groups {
                if let Some(sum) = g.sum.get_mut(..piece.len()) {
                    sum.fill(0.0);
                }
            }
            for t in &mut self.tracks {
                let still = t.still();
                // What it sounds, as it sounds in the middle.
                let dry: &[f32] = match &mut t.sound {
                    Sounding::Rack(ch, ..) => {
                        let at = *ch * frames * 2;
                        stems.get(at..at + frames * 2).unwrap_or_default()
                    }
                    Sounding::Own(_) if still => {
                        if let Some(d) = &mut t.duck {
                            d.rest();
                        }
                        continue;
                    }
                    Sounding::Own(v) => {
                        let Some(scratch) = self.scratch.get_mut(..piece.len()) else {
                            continue;
                        };
                        scratch.fill(0.0);
                        v.render(scratch);
                        scratch
                    }
                };
                // Its strip, its place (the same loudness wherever it
                // sits) and its send.
                let g = gain(&t.strip) * t.trim;
                let (pl, pr) = dsp::equal_power(t.pan);
                let (gl, gr) = (g * pl * SQRT_2, g * pr * SQRT_2);
                // (Both its sides: a voice of its own in the middle sends
                // what it sent to its own room before.)
                let to_room = g * t.room;
                if reading {
                    let written = t.written * t.trim;
                    let energy: f32 = dry.iter().map(|x| x * x).sum();
                    t.read = (
                        t.read.0 + 0.5 * energy * written * written,
                        t.read.1 + frames,
                    );
                }
                // Into its group, or straight on to the master.
                let into = t.group.and_then(|g| self.groups.get_mut(g));
                let to: &mut [f32] = match into.and_then(|g| g.sum.get_mut(..piece.len())) {
                    Some(sum) => sum,
                    None => &mut *piece,
                };
                let inserted = t.chain.on();
                let chain = &mut t.chain;
                let duck = &mut t.duck;
                let mut peak = 0.0f32;
                let frames = to.as_chunks_mut::<2>().0.iter_mut();
                let dry = dry.as_chunks::<2>().0.iter();
                for ((([l, r], [a, b]), s), e) in
                    frames.zip(dry).zip(send.iter_mut()).zip(echoed.iter_mut())
                {
                    let (a, b) = if inserted {
                        chain.run(*a, *b)
                    } else {
                        (*a, *b)
                    };
                    let d = duck.as_mut().map_or(1.0, fx::Ducking::next);
                    let (x, y) = (a * gl * d, b * gr * d);
                    *l += x;
                    *r += y;
                    let sent = (a + b) * to_room * d;
                    *s += sent;
                    *e += sent * echo;
                    peak = peak.max(x.abs().max(y.abs()));
                }
                t.meter = peak.max(t.meter * fall);
            }
            // Each group, through its fader and compressor, to the master
            // and its own sends.
            let mut grouped_echo = false;
            for g in &mut self.groups {
                let Some(sum) = g.sum.get(..piece.len()) else {
                    continue;
                };
                let (room, to_echo) = (g.set.room, g.set.echo);
                grouped_echo |= to_echo > 0.0;
                let mut peak = 0.0f32;
                let frames = piece.as_chunks_mut::<2>().0.iter_mut();
                let summed = sum.as_chunks::<2>().0.iter();
                for ((([l, r], [a, b]), s), e) in frames
                    .zip(summed)
                    .zip(send.iter_mut())
                    .zip(echoed.iter_mut())
                {
                    let gain = match &mut g.comp {
                        Some((c, makeup)) => g.set.level * c.gain(a.abs().max(b.abs())) * *makeup,
                        None => g.set.level,
                    };
                    let (x, y) = (a * gain, b * gain);
                    *l += x;
                    *r += y;
                    *s += (x + y) * room;
                    *e += (x + y) * to_echo;
                    peak = peak.max(x.abs().max(y.abs()));
                }
                g.meter = peak.max(g.meter * fall);
            }
            let far = self.space;
            let echoing = echo > 0.0 || grouped_echo;
            for (([l, r], s), e) in piece
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(send.iter())
                .zip(echoed.iter())
            {
                let (a, b) = self.room.run(*s * SEND);
                let (c, d) = if echoing {
                    self.echo.run(*e)
                } else {
                    (0.0, 0.0)
                };
                let (x, y) = self.tape.run(*l + a * far + c, *r + b * far + d);
                (*l, *r) = self.master.run(x * g, y * g);
            }
            self.beat += frames as f64 / spb;
        }
    }
}

/// The longest render and export, in seconds.
pub const MAX_SECONDS: f32 = 3600.0;

/// The frames `seconds` last, if that is a length a render has: a number,
/// not below nothing, [`MAX_SECONDS`] at most.
fn frames_of(seconds: f32) -> Result<usize, String> {
    if !(seconds.is_finite() && (0.0..=MAX_SECONDS).contains(&seconds)) {
        return Err(format!(
            "{seconds} seconds: a render lasts from 0 to {MAX_SECONDS} seconds"
        ));
    }
    Ok((f64::from(seconds) * f64::from(SR)) as usize)
}

/// `seconds` of `seq` rendered offline from where it is, as the device
/// plays it at full volume: through the output's curve ([`play::soft`]).
/// A length out of bounds ([`MAX_SECONDS`]) renders nothing.
pub fn render(seq: &mut Seq, seconds: f32) -> Vec<f32> {
    let frames = frames_of(seconds).unwrap_or(0);
    let mut out = vec![0.0f32; frames.saturating_mul(2)];
    for chunk in out.chunks_mut(PIECE * 2 * 16) {
        seq.render(chunk);
        for s in chunk {
            *s = play::soft(*s);
        }
    }
    out
}

/// How long `seq`'s song lasts, in seconds.
pub fn length(seq: &Seq) -> f32 {
    (seq.end() * 60.0 / f64::from(seq.bpm.max(1.0))) as f32
}

/// `seconds` of `seq` from where it is, to a new WAV file at `path`. A
/// file already there is never written over: the path is taken before
/// anything is rendered, and whoever takes it second is refused.
pub fn export(seq: &mut Seq, seconds: f32, path: &Path) -> Result<(), String> {
    frames_of(seconds)?;
    let fail = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::AlreadyExists => format!(
            "{} is there already: an export never writes over a file",
            path.display()
        ),
        _ => format!("{}: {e}", path.display()),
    };
    let mut file = play::wav::Writer::create_new(path).map_err(fail)?;
    let out = render(seq, seconds);
    let written = file.push(&out).and_then(|()| file.finish());
    if written.is_err() {
        // What could not be written whole is not left behind.
        let _ = std::fs::remove_file(path);
    }
    written.map_err(fail)
}

#[cfg(test)]
mod tests;
