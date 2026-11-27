//! The song: one per project or game. Its tempo, key and scale, its form
//! (sections with lengths), a chord for every bar (the chord lane every
//! writer follows), and its tracks: an instrument each, with a strip and
//! clips of plain notes. Notes are the common currency: every writer
//! writes them and every instrument plays them.
//!
//! Nothing here makes sound or writes music: `audio/writers` writes a
//! song's notes, `audio/mixer` plays them.

use instruments::Instrument;
pub use instruments::Sound;
use std::sync::{Arc, Mutex};

/// Ticks in a beat: a note's place and length are counted in these.
pub const TICKS: u32 = 960;
/// Beats in a bar.
pub const BAR: u32 = 4;
/// The most bars a section lasts and the most sections a form has: the
/// longest song is 1,536 bars, whose ticks are far inside a `u32`.
pub const MAX_SECTION_BARS: u32 = 64;
pub const MAX_SECTIONS: usize = 24;
/// The highest key: a MIDI note, an octave above the treble staff.
pub const MAX_KEY: i32 = 108;

/// A note on a timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    /// Ticks from the start (of the song, or of the clip that holds it).
    pub at: u32,
    /// Ticks it lasts.
    pub len: u32,
    pub sound: Sound,
    /// 0..1: how hard it is played.
    pub loud: f32,
}

/// A scale: semitones of each step above the tonic (fractions for the
/// tunings that have them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scale {
    pub name: String,
    pub steps: Vec<f32>,
}

/// The scales by name, as lists pick from them.
pub const SCALES: [(&str, &[f32]); 16] = [
    ("minor", &[0., 2., 3., 5., 7., 8., 10.]),
    ("major", &[0., 2., 4., 5., 7., 9., 11.]),
    ("dorian", &[0., 2., 3., 5., 7., 9., 10.]),
    ("phrygian", &[0., 1., 3., 5., 7., 8., 10.]),
    ("lydian", &[0., 2., 4., 6., 7., 9., 11.]),
    ("mixolydian", &[0., 2., 4., 5., 7., 9., 10.]),
    ("locrian", &[0., 1., 3., 5., 6., 8., 10.]),
    ("harmonic", &[0., 2., 3., 5., 7., 8., 11.]),
    ("hijaz", &[0., 1., 4., 5., 7., 8., 10.]),
    ("bhairav", &[0., 1., 4., 5., 7., 8., 11.]),
    ("bayati", &[0., 1.5, 3., 5., 7., 8., 10.]),
    ("rast", &[0., 2., 3.5, 5., 7., 9., 10.5]),
    ("pentatonic", &[0., 2., 4., 7., 9.]),
    ("minorpent", &[0., 3., 5., 7., 10.]),
    ("pelog", &[0., 1.2, 2.7, 5.4, 6.75, 7.85, 9.5]),
    ("slendro", &[0., 2.4, 4.8, 7.2, 9.6]),
];

impl Scale {
    /// The scale called `name` in [`SCALES`].
    pub fn named(name: &str) -> Option<Scale> {
        let (name, steps) = SCALES.iter().find(|(n, _)| *n == name)?;
        Some(Scale {
            name: (*name).to_string(),
            steps: steps.to_vec(),
        })
    }

    /// Semitones above the tonic of scale degree `d` (any integer).
    pub fn degree(&self, d: i32) -> f32 {
        let n = self.steps.len().max(1) as i32;
        let pc = self.steps.get(d.rem_euclid(n) as usize).copied();
        pc.unwrap_or(0.0) + 12.0 * d.div_euclid(n) as f32
    }

    /// Its steps to the nearest semitone, kept for the program's life: one
    /// copy of each scale ever asked for (for the players that hold a
    /// scale as a `&'static` list).
    pub fn whole(&self) -> &'static [i32] {
        static KEPT: Mutex<Vec<&'static [i32]>> = Mutex::new(Vec::new());
        let steps: Vec<i32> = self.steps.iter().map(|s| s.round() as i32).collect();
        let Ok(mut kept) = KEPT.lock() else {
            return &[0, 2, 3, 5, 7, 8, 10];
        };
        if let Some(found) = kept.iter().find(|k| ***k == *steps) {
            return found;
        }
        let new: &'static [i32] = Box::leak(steps.into_boxed_slice());
        kept.push(new);
        new
    }
}

/// Who plays in a section, as flags of [`Section::parts`].
pub mod parts {
    pub const DRUMS: u8 = 1;
    pub const RIFF: u8 = 2;
    pub const LEAD: u8 = 4;
    pub const PAD: u8 = 8;
    pub const BASS: u8 = 16;
    /// Half-time drums.
    pub const HALF: u8 = 32;
    /// Chords ring instead of chugging.
    pub const OPEN: u8 = 64;
    /// A build: a rush toward the next section.
    pub const RUSH: u8 = 128;
    pub const ALL: u8 = DRUMS | RIFF | LEAD | PAD | BASS;
    /// Each flag with the word a text writes it as.
    pub const WORDS: [(u8, &str); 8] = [
        (DRUMS, "drums"),
        (RIFF, "riff"),
        (LEAD, "lead"),
        (PAD, "pad"),
        (BASS, "bass"),
        (HALF, "half"),
        (OPEN, "open"),
        (RUSH, "rush"),
    ];
}

/// A part of the form.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub name: String,
    pub bars: u32,
    /// How hard it is played: about 0.2 (a haze) to 1.2 (the peak).
    pub energy: f32,
    /// Who plays ([`parts`]).
    pub parts: u8,
    /// Which of its tradition's progressions it walks.
    pub prog: usize,
    /// The roles (by name) that sit this section out, whoever writes them.
    pub rests: Vec<String>,
}

/// What a song's whole band plays through, as its tradition has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bus {
    /// A cassette's darker top and warmth, 0..1 (0: none).
    pub lofi: f32,
    /// How much each voice repeats on an echo a dotted eighth long, 0..1.
    pub echo: f32,
    /// How loud the whole band goes into the master (1 as played).
    pub level: f32,
}

impl Default for Bus {
    fn default() -> Bus {
        Bus {
            lofi: 0.0,
            echo: 0.0,
            level: 1.0,
        }
    }
}

/// A fader with its mute and solo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub level: f32,
    pub mute: bool,
    pub solo: bool,
}

impl Default for Strip {
    fn default() -> Strip {
        Strip {
            level: 0.8,
            mute: false,
            solo: false,
        }
    }
}

/// A run of notes on a track.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// The bar it starts on, and how many it lasts.
    pub at: u32,
    pub bars: u32,
    /// Its notes, in the order of their ticks, counted from its start.
    pub notes: Arc<[Note]>,
    /// Frozen: no writer writes over it (it is edited by hand).
    pub frozen: bool,
}

/// A track: one instrument instance with its strip and its clips.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: u64,
    pub name: String,
    pub instrument: Instrument,
    /// -1 left .. 1 right.
    pub pan: f32,
    /// How much of it goes to the room, 0..1.
    pub room: f32,
    /// One note at a time, sliding.
    pub mono: bool,
    pub strip: Strip,
    pub clips: Vec<Clip>,
    /// Who writes it: a writer and one of its roles. Nobody else does.
    pub writer: Option<(usize, usize)>,
}

impl Track {
    /// A track of `instrument` with no notes.
    pub fn new(id: u64, name: &str, instrument: Instrument) -> Track {
        Track {
            id,
            name: name.to_string(),
            instrument,
            pan: 0.0,
            room: 0.3,
            mono: false,
            strip: Strip::default(),
            clips: Vec::new(),
            writer: None,
        }
    }

    /// Its notes over the whole song, ticks from the song's start: the one
    /// clip's own list when it has one clip from the start.
    pub fn notes(&self) -> Arc<[Note]> {
        match self.clips.as_slice() {
            [] => Arc::from(Vec::new()),
            [one] if one.at == 0 => Arc::clone(&one.notes),
            clips => {
                let mut all: Vec<Note> = Vec::new();
                for c in clips {
                    let from = c.at.saturating_mul(BAR * TICKS);
                    let end = c.bars.saturating_mul(BAR * TICKS);
                    let inside = c.notes.iter().filter(|n| n.at < end);
                    all.extend(inside.map(|n| Note {
                        at: n.at.saturating_add(from),
                        ..*n
                    }));
                }
                all.sort_by_key(|n| n.at);
                all.into()
            }
        }
    }

    /// A writer wrote `notes` (ticks from the song's start) for a song of
    /// `bars` bars: they replace what every clip that is not frozen held,
    /// and the bars a frozen clip covers keep the frozen notes.
    pub fn write(&mut self, notes: &Arc<[Note]>, bars: u32) {
        self.clips.retain(|c| c.frozen);
        if self.clips.is_empty() {
            self.clips.push(Clip {
                at: 0,
                bars,
                notes: Arc::clone(notes),
                frozen: false,
            });
            return;
        }
        // The stretches between the frozen clips, each a clip of its own.
        self.clips.sort_by_key(|c| c.at);
        // Inside the song only: a frozen clip past its end opens no gap.
        let bar = u64::from(BAR * TICKS);
        let mut gaps = Vec::new();
        let mut from = 0;
        for c in &self.clips {
            let to = c.at.min(bars);
            if to > from {
                gaps.push((from, to));
            }
            from = from.max(c.at.saturating_add(c.bars));
        }
        if bars > from {
            gaps.push((from, bars));
        }
        for (a, b) in gaps {
            let (start, end) = (u64::from(a) * bar, u64::from(b) * bar);
            let inside = notes
                .iter()
                .filter(|n| (start..end).contains(&u64::from(n.at)))
                .map(|n| Note {
                    at: (u64::from(n.at) - start) as u32,
                    ..*n
                });
            self.clips.push(Clip {
                at: a,
                bars: b - a,
                notes: inside.collect(),
                frozen: false,
            });
        }
        self.clips.sort_by_key(|c| c.at);
    }
}

/// Which of the procedural writers writes a part: the wheels, the rules
/// (grammar) or the weather (field).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Wheels,
    Grammar,
    Field,
}

/// A role of a song's band: who writes it, what plays it, and whether it
/// plays in this song (a role that sits the song out can be given a track).
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub by: By,
    pub role: String,
    pub instrument: Instrument,
    pub plays: bool,
}

/// A song: everything NEW SONG decides (tempo, key, form, chords, who
/// plays on what) and the tracks with their notes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    /// Quarter notes a minute.
    pub bpm: f32,
    /// What the whole band plays through.
    pub bus: Bus,
    /// The tonic's pitch class, 0 = C.
    pub key: i32,
    /// The root it was planned on (MIDI): the guitars' lowest string. The
    /// key's note nearest it is where the low parts sit.
    pub root: i32,
    pub scale: Scale,
    /// The sections in order.
    pub form: Vec<Section>,
    /// The progressions (scale degrees) its sections walk, and the bars a
    /// chord lasts: what the chord lane is laid from.
    pub progressions: Vec<Vec<i32>>,
    pub chord_bars: u32,
    /// The chord of every bar, as a degree of the scale (0 the tonic's).
    pub chords: Vec<i32>,
    /// Its band: every role of its tradition, on the instrument this song
    /// plays it on.
    pub band: Vec<Member>,
    pub tracks: Vec<Track>,
}

impl Song {
    /// The chord lane laid again from the form: each section walking its
    /// progression.
    pub fn lay_chords(&mut self) {
        let n = self.progressions.len().max(1);
        let mut chords = Vec::new();
        for sec in &self.form {
            let prog = self.progressions.get(sec.prog % n);
            let prog = prog.map_or(&[0][..], |p| p.as_slice());
            for bar in 0..sec.bars {
                let i = (bar / self.chord_bars.max(1)) as usize % prog.len().max(1);
                chords.push(prog.get(i).copied().unwrap_or(0));
            }
        }
        self.chords = chords;
    }

    /// The member of its band that is role `role` of writer `by`.
    pub fn member(&self, by: By, role: &str) -> Option<&Member> {
        self.band.iter().find(|m| m.by == by && m.role == role)
    }

    pub fn bars(&self) -> u32 {
        self.chords.len() as u32
    }

    /// How long it lasts, in seconds.
    pub fn seconds(&self) -> f32 {
        self.bars() as f32 * BAR as f32 * 60.0 / self.bpm.max(1.0)
    }

    /// Semitones above the tonic of scale degree `d`, to the nearest.
    pub fn degree(&self, d: i32) -> i32 {
        self.scale.degree(d).round() as i32
    }

    /// The section bar `bar` is in, and which bar of it that is.
    pub fn section_at(&self, bar: u32) -> Option<(&Section, u32)> {
        let (bar, mut first) = (u64::from(bar), 0u64);
        for s in &self.form {
            let end = first + u64::from(s.bars);
            if bar < end {
                return Some((s, (bar - first) as u32));
            }
            first = end;
        }
        None
    }

    /// The pitch classes (0 = C) of bar `bar`'s chord: root, third, fifth.
    pub fn chord_tones(&self, bar: usize) -> [i32; 3] {
        let c = self.chords.get(bar).copied().unwrap_or(0);
        [0, 2, 4].map(|k| {
            let above = i64::from(self.degree(c.saturating_add(k)));
            (i64::from(self.key) + above).rem_euclid(12) as i32
        })
    }

    /// Bar `bar`'s chord as a player would call it: `F#m`, `G`, `Edim`.
    pub fn chord_name(&self, bar: usize) -> String {
        const NAMES: [&str; 12] = [
            "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
        ];
        let [root, third, fifth] = self.chord_tones(bar);
        let name = NAMES.get(root as usize).copied().unwrap_or("?");
        let kind = match ((third - root).rem_euclid(12), (fifth - root).rem_euclid(12)) {
            (3, 6) => "dim",
            (3, _) => "m",
            (4, 8) => "+",
            _ => "",
        };
        format!("{name}{kind}")
    }

    /// The key's name.
    pub fn key_name(&self) -> String {
        let mut one = self.clone();
        one.chords = vec![0];
        one.tracks.clear();
        one.chord_name(0)
    }

    pub fn track(&self, id: u64) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn track_mut(&mut self, id: u64) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }
}

#[cfg(test)]
mod tests;
