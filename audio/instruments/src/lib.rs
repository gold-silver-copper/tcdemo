//! The instruments: every playable instrument by name, each struck through
//! one interface ([`Voice`]). A game that wants one sound makes its voice
//! and strikes it; the sequencer (audio/mixer) plays a song's tracks on
//! them.
//!
//! Where they come from:
//! - [`rack`]: the voices grammar's rules name (four-operator FM,
//!   wavetables, string rigs and kits that speak every drum word), which
//!   play together on one shared [`Synth`], a channel a track;
//! - [`storm`]: the weather band's kit, twin guitars, basses, keys, leads
//!   and pads, a voice of its own each;
//! - [`modelled`]: wheels' struck, plucked and blown bodies (congas, tabla,
//!   gongs, bells, marimbas...), each a small pool of [`synth`] voices.
//!
//! Adding an instrument: an `impl Voice`, a variant of [`Instrument`], and
//! its rows in [`Instrument::all`], [`Instrument::name`] and
//! [`Instrument::voice`].

pub mod modelled;
pub mod rack;
pub mod storm;
pub mod synth;

use modelled::Strike as _;
use storm::{self as inst, BassKind, Hit, Keys, PadKind};
use wheel::Instrument as Model;

use dsp::SR;
pub use rack::patch::Patch;
pub use rack::synth::{CHANNELS, Channel, Play, Synth, rig};

/// What a note sounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    /// A MIDI pitch (fractional for microtones).
    Pitch(f32),
    /// A drum, tuned by semitones: for a kit, its place in the kits' words
    /// ([`wheel::KIT_WORDS`], see [`drum`]); for a modelled drum, which of
    /// its strokes.
    Drum(u8, f32),
    /// A pitch played with one of its instrument's strokes (a tres or a
    /// bass muted, a mallet damped: [`Instrument::strokes`]); stroke 0 is
    /// [`Sound::Pitch`]. An instrument with one way of playing a note
    /// plays it that way.
    Stroke(f32, u8),
}

impl Sound {
    /// The pitch it sounds, if it is a pitch.
    pub fn pitch(self) -> Option<f32> {
        match self {
            Sound::Pitch(p) | Sound::Stroke(p, _) => Some(p),
            Sound::Drum(..) => None,
        }
    }
}

/// The kits' drum called `word` ("k", "s", "h", "cr", "dha"...), untuned.
pub fn drum(word: &str) -> Option<Sound> {
    let i = wheel::KIT_WORDS.iter().position(|w| *w == word)?;
    Some(Sound::Drum(u8::try_from(i).ok()?, 0.0))
}

/// The kits' drum nearest stroke `stroke` of modelled instrument `model`:
/// what a wheel's stroke sounds on a track whose instrument is a kit (a
/// kick's hit a kick, a conga's slap a snare, a bell the cowbell, a
/// tabla's dha the tabla's dha).
pub fn kit_word(model: wheel::Instrument, stroke: u8) -> u8 {
    use wheel::Instrument as M;
    // The rack's kit speaks the kits' words: each stroke is its own.
    if model == M::Drums {
        return stroke % wheel::KIT_WORDS.len() as u8;
    }
    let word = match model.stroke_word(stroke % model.stroke_count().max(1) as u8) {
        "kick" | "boom" | "bass" | "doum" | "bounce" => "k",
        "snare" | "slap" | "tek" | "switch" | "rim" => "s",
        "ghost" | "tip" | "heel" | "muted" | "ka" | "press" | "soft clap" | "tap" => "g",
        "loud clap" => "cl",
        "hat" | "short" | "down" => "h",
        "open hat" | "long" => "o",
        "ride" => "rd",
        "crash" => "cr",
        "china" => "ch",
        "tom" => "t2",
        "shake" => "sh",
        "low bell" | "high bell" | "mouth" | "body" | "high" | "low" | "shell" => "c",
        said @ ("dha" | "dhin" | "ta" | "tin" | "na" | "ge" | "ke" | "te" | "dhe" | "tak"
        | "ket") => said,
        // A drum of one stroke, or a hand drum's open tone: by what it is.
        _ => match model {
            M::Clap | M::Palmas => "cl",
            M::Hat | M::Caixa | M::Tamborim => "h",
            M::OpenHat => "o",
            M::Cowbell | M::Clave | M::Woodblock | M::Agogo | M::Gankogui | M::Mokugyo => "c",
            M::Guiro | M::Axatse | M::Chocalho => "sh",
            M::Timpani => "timp",
            M::Conga | M::Bongo | M::Kagan | M::Kidi | M::Repinique => "t2",
            _ => "k",
        },
    };
    let at = wheel::KIT_WORDS.iter().position(|w| *w == word);
    at.and_then(|i| u8::try_from(i).ok()).unwrap_or(0)
}

/// The rack: the one synth the rules' voices play on, a channel a track.
pub fn rack() -> Synth {
    Synth::new(rack::sets())
}

/// What an instrument is for in a band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Drums,
    Bass,
    Chords,
    Lead,
    Pad,
    Colour,
}

/// An instrument a track can be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Instrument {
    /// The kit tuned for a low, dry mix: a kick with a beater to cut through
    /// guitars, a short snare with a crack.
    TightKit,
    /// A voice of the rack, by its name.
    Patch(&'static str),
    Kit,
    Guitars,
    LeadGuitar,
    Bass(BassKind),
    Keys(Keys),
    Mono(Keys),
    Pads(PadKind),
    /// One of wheels' modelled instruments.
    Model(Model),
}

impl Instrument {
    /// Every instrument, in the order the list shows them.
    pub fn all() -> Vec<Instrument> {
        use Instrument::*;
        let own = [
            Kit,
            TightKit,
            Guitars,
            LeadGuitar,
            Bass(BassKind::Picked),
            Bass(BassKind::Sub),
            Bass(BassKind::Reese),
            Bass(BassKind::Pedal),
            Keys(inst::Keys::Clean),
            Keys(inst::Keys::Harpsichord),
            Keys(inst::Keys::MusicBox),
            Keys(inst::Keys::Pluck),
            Mono(inst::Keys::Saw),
            Mono(inst::Keys::Square),
            Mono(inst::Keys::Flute),
            Pads(PadKind::Dark),
            Pads(PadKind::Air),
            Pads(PadKind::Choir),
            Pads(PadKind::Organ),
        ];
        let modelled = wheel::Instrument::ALL
            .iter()
            .filter(|m| m.voice().is_none() && **m != wheel::Instrument::Riff)
            .map(|m| Instrument::Model(*m));
        rack::patch::NAMES
            .iter()
            .map(|n| Patch(n))
            .chain(own)
            .chain(modelled)
            .collect()
    }

    /// The instrument the list calls `name`.
    pub fn named(name: &str) -> Option<Instrument> {
        Instrument::all().into_iter().find(|i| i.name() == name)
    }

    /// The instrument that plays wheels' `model`: itself, or the rack's
    /// voice it names.
    pub fn of_model(model: Model) -> Instrument {
        let rack = model.voice().and_then(Instrument::patch);
        rack.unwrap_or(match model {
            wheel::Instrument::Riff => Instrument::Patch("guitar"),
            m => Instrument::Model(m),
        })
    }

    /// What a player would call the stroke a note of it sounds ("kick",
    /// "snare", "open hat"; a conga's "slap"; a tres's "muted"); none for
    /// a plain pitch.
    pub fn stroke(self, sound: Sound) -> Option<&'static str> {
        match (self, sound) {
            (Instrument::Model(m), Sound::Stroke(_, stroke)) if m.pitched() => {
                Some(m.stroke_word(stroke % m.stroke_count().max(1) as u8))
            }
            (Instrument::Model(m), Sound::Drum(word, _)) if !m.pitched() => {
                Some(m.stroke_word(word % m.stroke_count().max(1) as u8))
            }
            (i, Sound::Drum(word, _)) if i.kind() == Kind::Drums => {
                wheel::KIT_NAMES.get(usize::from(word)).copied()
            }
            _ => None,
        }
    }

    /// Its drum a player would call `name` ("kick", "crash", a conga's
    /// "slap"), as [`Sound::Drum`] takes it: a kit's word, a modelled
    /// drum's stroke. None on what is pitched, or has no such drum.
    pub fn drum(self, name: &str) -> Option<u8> {
        let found = match self {
            Instrument::Model(m) if m.pitched() => None,
            Instrument::Model(m) => (0..m.stroke_count()).find(|&k| m.stroke_word(k as u8) == name),
            i if i.kind() == Kind::Drums => wheel::KIT_NAMES.iter().position(|n| *n == name),
            _ => None,
        };
        found.and_then(|k| u8::try_from(k).ok())
    }

    /// The names of the strokes a pitch can be played with on it, stroke 0
    /// first ([`Sound::Stroke`]); one for most instruments.
    pub fn strokes(self) -> Vec<&'static str> {
        match self {
            Instrument::Model(m) if m.pitched() => (0..m.stroke_count() as u8)
                .map(|k| m.stroke_word(k))
                .collect(),
            _ => vec!["note"],
        }
    }

    /// What it is for in a band.
    pub fn kind(self) -> Kind {
        use Instrument::*;
        match self {
            Kit | TightKit => Kind::Drums,
            Guitars => Kind::Chords,
            LeadGuitar | Mono(_) => Kind::Lead,
            Bass(_) => Kind::Bass,
            Keys(_) => Kind::Colour,
            Pads(_) => Kind::Pad,
            Patch(n) => match n {
                "kit" | "tabla" | "darbuka" | "bodhran" | "kendhang" => Kind::Drums,
                "bassgtr" | "bass" | "upright" | "sub" | "subbass" | "acid" => Kind::Bass,
                "guitar" | "thall" | "eight string" | "organ" | "epiano" | "harpsichord" => {
                    Kind::Chords
                }
                "darkpad" | "pad" | "glass" | "choir" | "chant" | "strings" | "tanpura" => {
                    Kind::Pad
                }
                "lead" | "horn" | "harmonica" | "sitar" | "oud" | "brass" | "reed" | "fiddle"
                | "bansuri" | "ney" | "kanun" => Kind::Lead,
                _ => Kind::Colour,
            },
            Model(m) if !m.pitched() => Kind::Drums,
            Model(m) => match m {
                wheel::Instrument::Bass
                | wheel::Instrument::Sub
                | wheel::Instrument::Reese
                | wheel::Instrument::Acid => Kind::Bass,
                wheel::Instrument::Lead
                | wheel::Instrument::Flute
                | wheel::Instrument::Sitar
                | wheel::Instrument::Gaida => Kind::Lead,
                wheel::Instrument::Pad
                | wheel::Instrument::Organ
                | wheel::Instrument::Choir
                | wheel::Instrument::Tanpura
                | wheel::Instrument::Tambura => Kind::Pad,
                m if m.chordal() => Kind::Chords,
                _ => Kind::Colour,
            },
        }
    }

    /// The rack's voice of this name.
    pub fn patch(name: &str) -> Option<Instrument> {
        rack::patch::NAMES
            .iter()
            .find(|n| **n == name)
            .map(|n| Instrument::Patch(n))
    }

    pub fn name(self) -> &'static str {
        use Instrument::*;
        match self {
            Patch(n) => n,
            Kit => "storm kit",
            TightKit => "tight kit",
            Guitars => "twin guitars",
            LeadGuitar => "lead guitar",
            Bass(BassKind::Picked) => "picked bass",
            Bass(BassKind::Sub) => "808 bass",
            Bass(BassKind::Reese) => "reese bass",
            Bass(BassKind::Pedal) => "organ pedal",
            Keys(inst::Keys::Harpsichord) => "harpsichord keys",
            Keys(inst::Keys::MusicBox) => "music box",
            Keys(inst::Keys::Pluck) => "saw pluck",
            Keys(_) => "clean keys",
            Mono(inst::Keys::Square) => "square lead",
            Mono(inst::Keys::Flute) => "flute",
            Mono(_) => "saw lead",
            Pads(PadKind::Organ) => "organ pads",
            Pads(PadKind::Choir) => "choir pads",
            Pads(PadKind::Dark) => "dark pads",
            Pads(PadKind::Air) => "air pads",
            Model(m) => modelled_name(m),
        }
    }

    /// How far its voice is turned up or down (a factor, from [`TRIMS`])
    /// so that it sounds about as loud as the instruments that stand in
    /// for it in a role, each played on that role's notes. The sequencer
    /// applies it to a track.
    pub fn trim(self) -> f32 {
        let name = self.name();
        let db = TRIMS
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(0.0, |(_, db)| *db);
        10f32.powf(db / 20.0)
    }

    /// The rack's patch, for a voice of the rack.
    pub fn rack(self) -> Option<Patch> {
        match self {
            Instrument::Patch(n) => rack::patch::get(n),
            _ => None,
        }
    }

    /// A voice of its own for this instrument. It allocates: never made
    /// on the music thread. A voice of the rack gets a rack to itself (a
    /// song's tracks share one instead: [`Instrument::rack`]).
    pub fn voice(self, seed: u32) -> Option<Box<dyn Voice>> {
        Some(match self {
            Instrument::Patch(_) => {
                let holds = self.kind() == Kind::Pad;
                Box::new(Racked::new(self.rack()?, seed, holds))
            }
            Instrument::Model(m) => Box::new(Modelled::new(m, seed, self.kind() == Kind::Pad)),
            Instrument::Kit => Box::new(Kit(inst::Kit::new(seed))),
            Instrument::TightKit => Box::new(Kit(inst::Kit::tight(seed))),
            Instrument::Guitars => Box::new(Guitars(inst::Guitar::new(38.0, seed))),
            Instrument::LeadGuitar => Box::new(Lead(inst::LeadGuitar::new(50.0, seed))),
            Instrument::Bass(kind) => Box::new(Bass {
                bass: inst::Bass::new(kind, seed),
                left: 0,
            }),
            Instrument::Keys(kind) => Box::new(Poly(inst::Poly::new(kind, seed))),
            Instrument::Mono(kind) => Box::new(Mono(inst::Mono::new(kind))),
            Instrument::Pads(kind) => Box::new(Pads(
                (0..8u32)
                    .map(|i| (inst::Pad::new(kind, seed ^ (i * 131 + 5)), 0))
                    .collect(),
            )),
        })
    }
}

/// The instruments turned up or down ([`Instrument::trim`]), in dB, by
/// name. Measured through the sequencer, each on the notes of a role it
/// stands in for, against that role's own instrument.
pub const TRIMS: &[(&str, f32)] = &[
    ("808 bass", -2.0),
    ("air pads", -12.0),
    ("bansuri", -1.5),
    ("bell", 2.5),
    ("chant", -1.0),
    ("choir", 0.5),
    ("choir pads", 1.5),
    ("dark pads", -4.0),
    ("darkpad", 6.5),
    ("fiddle", 8.0),
    ("flute", -12.0),
    ("gaida", -4.5),
    ("glass", 12.0),
    ("horn", 3.0),
    ("lead guitar", 0.5),
    ("marimba", 2.5),
    ("music box", -2.5),
    ("ney", -0.5),
    ("organ pads", -2.0),
    ("organ pedal", -2.5),
    ("pad", 7.0),
    ("reed", 4.5),
    ("reese bass", -1.0),
    ("saw lead", 1.5),
    ("saw pluck", -1.0),
    ("sitar", 3.5),
    ("square lead", -2.0),
    ("strings", 4.5),
    ("struck choir", -6.0),
    ("struck glass", -2.5),
    ("struck organ", -1.5),
    ("sub", 2.0),
    ("subbass", 3.5),
];

/// An instrument of its own on a track, as the sequencer plays it on the
/// music thread: nothing here allocates.
pub trait Voice: Send {
    /// Starts `sound` at `loud` (0..1), to last `frames` samples.
    fn strike(&mut self, sound: Sound, loud: f32, frames: u64);
    /// Adds its next frames to `out` (interleaved stereo).
    fn render(&mut self, out: &mut [f32]);
    /// Lets go of everything that sounds.
    fn hush(&mut self);
    /// Whether a note sounds for as long as it is written (a pad, a
    /// drone, a bowed or blown lead), so that one already under way may
    /// be sounded again for what is left of it. A struck or plucked
    /// note's sound is all in its start: sounded again, it is a new hit.
    fn holds(&self) -> bool {
        false
    }
}

fn add(out: &mut [f32], mut run: impl FnMut() -> (f32, f32)) {
    for [l, r] in out.as_chunks_mut::<2>().0 {
        let (a, b) = run();
        *l += a;
        *r += b;
    }
}

fn seconds(frames: u64) -> f32 {
    frames as f32 / SR
}

/// The weather's drum for a kit's word, tuned by `tune` semitones (none
/// for a word its kit has no drum for).
fn kit_drum(word: u8, tune: f32) -> Option<Hit> {
    let name = wheel::KIT_WORDS.get(usize::from(word)).copied()?;
    let at = |hz: f32| hz * 2f32.powf(tune / 12.0);
    let [high, middle, floor] = TOMS;
    Some(match name {
        "k" | "ak" | "boom" => Hit::Kick,
        "s" | "as" => Hit::Snare,
        "g" | "ag" => Hit::Ghost,
        "cl" => Hit::Clap,
        "h" | "sh" => Hit::Hat,
        "o" => Hit::OpenHat,
        "rd" | "ar" => Hit::Ride,
        "cr" => Hit::Crash,
        "ch" => Hit::China,
        "t1" => Hit::Tom(at(high)),
        "t2" => Hit::Tom(at(middle)),
        "t3" | "war" => Hit::Tom(at(floor)),
        "timp" => Hit::Timpani(at(KETTLE)),
        _ => return None,
    })
}

/// The pitches the three toms' words and the kettle drum's are tuned from.
pub const TOMS: [f32; 3] = [165.0, 120.0, 85.0];
pub const KETTLE: f32 = 65.41;

/// The word and tuning that sounds `hit` (a drum's pitch times `pitch`).
pub fn word(hit: Hit, pitch: f32) -> (u8, f32) {
    let semis = |ratio: f32| 12.0 * ratio.max(1e-3).log2();
    let (name, tune) = match hit {
        Hit::Kick => ("k", semis(pitch)),
        Hit::Snare => ("s", semis(pitch)),
        Hit::Ghost => ("g", semis(pitch)),
        Hit::Clap => ("cl", semis(pitch)),
        Hit::Hat => ("h", semis(pitch)),
        Hit::OpenHat => ("o", semis(pitch)),
        Hit::Ride => ("rd", semis(pitch)),
        Hit::Crash => ("cr", semis(pitch)),
        Hit::China => ("ch", semis(pitch)),
        Hit::Tom(hz) => {
            // The tom nearest in pitch, tuned the rest of the way.
            let near = |a: &&f32, b: &&f32| (*a / hz).ln().abs().total_cmp(&(*b / hz).ln().abs());
            let i = TOMS
                .iter()
                .enumerate()
                .min_by(|a, b| near(&a.1, &b.1))
                .map_or(0, |(i, _)| i);
            let from = TOMS.get(i).copied().unwrap_or(120.0);
            (
                ["t1", "t2", "t3"].get(i).copied().unwrap_or("t2"),
                semis(hz * pitch / from),
            )
        }
        Hit::Timpani(hz) => ("timp", semis(hz * pitch / KETTLE)),
    };
    let id = wheel::KIT_WORDS.iter().position(|w| *w == name);
    (id.and_then(|i| u8::try_from(i).ok()).unwrap_or(0), tune)
}

struct Kit(inst::Kit);

impl Voice for Kit {
    fn strike(&mut self, sound: Sound, loud: f32, _frames: u64) {
        match sound {
            // A kit given notes plays their rhythm on its kick.
            Sound::Pitch(_) | Sound::Stroke(..) => self.0.hit(Hit::Kick, loud, 0, 1.0),
            Sound::Drum(word, tune) => match kit_drum(word, tune) {
                Some(hit @ (Hit::Tom(_) | Hit::Timpani(_))) => self.0.hit(hit, loud, 0, 1.0),
                Some(hit) => self.0.hit(hit, loud, 0, 2f32.powf(tune / 12.0)),
                None => {}
            },
        }
    }

    fn render(&mut self, out: &mut [f32]) {
        add(out, || self.0.run());
    }

    fn hush(&mut self) {}
}

struct Guitars(inst::Guitar);

impl Voice for Guitars {
    fn strike(&mut self, sound: Sound, loud: f32, frames: u64) {
        if let Some(p) = sound.pitch() {
            self.0.string(p, loud, seconds(frames));
        }
    }

    fn render(&mut self, out: &mut [f32]) {
        add(out, || self.0.run());
    }

    fn hush(&mut self) {}
}

struct Lead(inst::LeadGuitar);

impl Voice for Lead {
    fn strike(&mut self, sound: Sound, loud: f32, _frames: u64) {
        if let Some(p) = sound.pitch() {
            self.0.note(p, loud);
        }
    }

    fn render(&mut self, out: &mut [f32]) {
        add(out, || {
            let y = self.0.run() * 0.7;
            (y, y)
        });
    }

    fn hush(&mut self) {}
}

struct Bass {
    bass: inst::Bass,
    /// Frames until the note is let go.
    left: u64,
}

impl Voice for Bass {
    fn strike(&mut self, sound: Sound, loud: f32, frames: u64) {
        if let Some(p) = sound.pitch() {
            self.bass.note(p, loud, seconds(frames) < 0.3);
            self.left = frames.max(1);
        }
    }

    fn render(&mut self, out: &mut [f32]) {
        add(out, || {
            if self.left > 0 {
                self.left -= 1;
                if self.left == 0 {
                    self.bass.release();
                }
            }
            let y = self.bass.run();
            (y, y)
        });
    }

    fn hush(&mut self) {
        self.left = 0;
        self.bass.release();
    }
}

struct Poly(inst::Poly);

impl Voice for Poly {
    fn strike(&mut self, sound: Sound, loud: f32, _frames: u64) {
        if let Some(p) = sound.pitch() {
            self.0.note(p, loud, 0.0, 0);
        }
    }

    fn render(&mut self, out: &mut [f32]) {
        add(out, || self.0.run());
    }

    fn hush(&mut self) {}
}

struct Mono(inst::Mono);

impl Voice for Mono {
    fn strike(&mut self, sound: Sound, loud: f32, frames: u64) {
        if let Some(p) = sound.pitch() {
            self.0.note(p, loud, seconds(frames));
        }
    }

    fn render(&mut self, out: &mut [f32]) {
        add(out, || {
            let y = self.0.run();
            (y, y)
        });
    }

    fn hush(&mut self) {
        self.0.note(60.0, 0.0, 0.0);
    }

    fn holds(&self) -> bool {
        true
    }
}

/// Eight sustained voices, each with the frames its note has left.
struct Pads(Vec<(inst::Pad, u64)>);

impl Voice for Pads {
    /// A note of a pitch that sounds already carries it on at the new
    /// level; another takes a silent voice, or the one nearest its end.
    fn strike(&mut self, sound: Sound, loud: f32, frames: u64) {
        let Some(p) = sound.pitch() else { return };
        let same = self.0.iter().position(|(v, left)| *left > 0 && v.note == p);
        let free = || {
            self.0
                .iter()
                .enumerate()
                .min_by_key(|(_, (_, left))| *left)
                .map(|(i, _)| i)
        };
        let Some(i) = same.or_else(free) else { return };
        if let Some((v, left)) = self.0.get_mut(i) {
            v.note = p;
            v.level = loud;
            *left = frames.max(1);
        }
    }

    fn render(&mut self, out: &mut [f32]) {
        for (v, left) in &mut self.0 {
            add(out, || {
                if *left > 0 {
                    *left -= 1;
                    if *left == 0 {
                        v.level = 0.0;
                    }
                }
                let (l, r) = v.run();
                (l * 0.5, r * 0.5)
            });
        }
    }

    fn hush(&mut self) {
        for (v, left) in &mut self.0 {
            v.level = 0.0;
            *left = 0;
        }
    }

    fn holds(&self) -> bool {
        true
    }
}

/// A modelled instrument's name in the list: wheels' own, with "struck"
/// before the few the rack's voices are also called.
fn modelled_name(m: Model) -> &'static str {
    use wheel::Instrument::*;
    match m {
        Bass => "tumbao bass",
        Sitar => "struck sitar",
        Tabla => "struck tabla",
        Darbuka => "struck darbuka",
        Tanpura => "struck tanpura",
        Gong => "struck gong",
        Saron => "struck saron",
        Bonang => "struck bonang",
        Marimba => "struck marimba",
        Glass => "struck glass",
        Sub => "struck sub",
        Reese => "struck reese",
        Acid => "struck acid",
        Pad => "struck pad",
        Organ => "struck organ",
        Choir => "struck choir",
        Harpsichord => "struck harpsichord",
        Flute => "struck flute",
        m => m.name(),
    }
}

/// Frames a voice of the rack renders at a time.
const RACKED: usize = 256;

/// A voice of the rack alone on a rack of its own, heard dry: its channel's
/// own sound ([`Synth::stems`]), with no room, tape or master of its own;
/// whoever plays it puts it in a room and a mix (a door's cue, a song's
/// strip).
struct Racked {
    synth: Synth,
    /// Every channel's stem for [`RACKED`] frames; only the first sounds.
    scratch: Vec<f32>,
    /// A pad's patch: its notes last as written.
    holds: bool,
}

impl Racked {
    fn new(patch: Patch, seed: u32, holds: bool) -> Racked {
        let mut synth = rack();
        if let Patch::Str(p) = patch {
            drop(synth.put_rig(0, rig(p, seed as usize % CHANNELS)));
        }
        synth.set_channel(
            0,
            Channel {
                patch,
                gain: 0.6,
                pan: 0.0,
                verb: 0.2,
                echo: 0.0,
                mono: false,
                mute: false,
                level: 0.0,
            },
        );
        Racked {
            synth,
            scratch: vec![0.0; CHANNELS * RACKED * 2],
            holds,
        }
    }
}

impl Voice for Racked {
    fn strike(&mut self, sound: Sound, loud: f32, frames: u64) {
        let what = match sound {
            Sound::Pitch(p) | Sound::Stroke(p, _) => Play::Hz(dsp::hz(p)),
            Sound::Drum(word, tune) => Play::Word(word, tune),
        };
        self.synth.note(0, what, loud, frames);
    }

    fn render(&mut self, out: &mut [f32]) {
        for chunk in out.chunks_mut(RACKED * 2) {
            let frames = chunk.len() / 2;
            let Some(stems) = self.scratch.get_mut(..CHANNELS * frames * 2) else {
                continue;
            };
            self.synth.stems(stems, frames);
            // Channel 0's stem comes first.
            for (o, s) in chunk.iter_mut().zip(stems.iter()) {
                *o += s;
            }
        }
    }

    fn hush(&mut self) {
        self.synth.release_all();
    }

    fn holds(&self) -> bool {
        self.holds
    }
}

/// Voices a modelled instrument sounds at once.
const POOL: usize = 16;

/// One of wheels' modelled instruments: its strokes on a pool of voices.
struct Modelled {
    model: Model,
    pool: Vec<synth::Voice>,
    rng: seed::Rng,
    /// A drone's or pad's model: its notes last as written.
    holds: bool,
}

impl Modelled {
    fn new(model: Model, seed: u32, holds: bool) -> Modelled {
        Modelled {
            model,
            pool: (0..POOL as u32)
                .map(|i| synth::Voice::new(SR, seed ^ (i * 977 + 1)))
                .collect(),
            rng: seed::Rng::new(u64::from(seed)),
            holds,
        }
    }
}

impl Voice for Modelled {
    fn strike(&mut self, sound: Sound, loud: f32, frames: u64) {
        let model = self.model;
        let (stroke, hz) = match sound {
            Sound::Pitch(p) if model.pitched() => (0, dsp::hz(p)),
            Sound::Stroke(p, stroke) if model.pitched() => {
                (stroke % model.stroke_count().max(1) as u8, dsp::hz(p))
            }
            Sound::Pitch(_) | Sound::Stroke(..) => (0, model.base_hz()),
            Sound::Drum(stroke, tune) => (
                stroke % model.stroke_count().max(1) as u8,
                model.base_hz() * (tune / 12.0).exp2(),
            ),
        };
        let hit = modelled::Hit {
            stroke,
            vel: loud,
            hz,
            dur: seconds(frames),
        };
        // A hat's closed stroke damps its open one; a string or a pipe
        // sounds one note at a time.
        if model.choke(stroke) != 0 {
            for v in &mut self.pool {
                v.choke(0.012);
            }
        }
        let pool = &mut self.pool;
        let mut rng = self.rng;
        model.strike(hit, &[hz], &mut rng, &mut |part| {
            let quietest = pool
                .iter_mut()
                .min_by(|a, b| a.weight().total_cmp(&b.weight()));
            if let Some(v) = quietest {
                let wait = (part.delay * SR).max(0.0) as u32;
                v.start(part.patch, wait, part.gain, (1.0, 1.0), 0.0, 0);
            }
        });
        self.rng = rng;
    }

    fn render(&mut self, out: &mut [f32]) {
        let mut mono = [0.0f32; 256];
        for chunk in out.chunks_mut(mono.len() * 2) {
            let Some(mono) = mono.get_mut(..chunk.len() / 2) else {
                continue;
            };
            mono.fill(0.0);
            for v in self.pool.iter_mut().filter(|v| v.live) {
                v.render_mono(mono);
            }
            for ([l, r], m) in chunk.as_chunks_mut::<2>().0.iter_mut().zip(mono.iter()) {
                *l += m * 0.7;
                *r += m * 0.7;
            }
        }
    }

    fn hush(&mut self) {
        for v in &mut self.pool {
            v.choke(0.04);
        }
    }

    fn holds(&self) -> bool {
        self.holds
    }
}

#[cfg(test)]
mod tests;
