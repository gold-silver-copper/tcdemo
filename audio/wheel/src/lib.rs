//! The song as data: who plays (parts), what they play (phrases, each with
//! one or more ways: a line of steps in ticks, a chain of smaller phrases,
//! layers sounding together, or a row of chords), and in what order
//! (sections, each saying which phrase every part plays). No sound: the
//! band in audio/band plays a song, the writers in audio/tradition and the
//! grammar's rules write one, and [`text`] is its one save format.
//!
//! A phrase is grammar's tree with the text taken away: a link to a phrase
//! picks its way the same all round ([`Pick::Same`]) or afresh at each
//! occurrence ([`Pick::Fresh`]), may be a changed repeat, and is played as
//! written or transformed ([`Played`]); a phrase may grow by a cell each
//! round and be carried from round to round, wearing as it goes; the key
//! may travel round by round. [`unfold`] makes every choice the song leaves
//! open, from hashes of the seed, the round and the place.
//!
//! A line may turn freely on the song's clock at its own length and speed
//! ([`Turn::Free`]): its hand is at (song ticks x speed) mod its length, so a
//! 13-step line never restarts at a section change and comes back from a
//! detour exactly where it would have been. Its note loop moves one place
//! per written hit, so rhythm and melody are two loops of different lengths.

pub mod conduct;
pub mod edit;
pub mod fresh;
mod instrument;
#[cfg(test)]
mod tests;
mod text;
pub mod unfold;

pub use fresh::{Fresh, Writes};
pub use instrument::{Instrument, KIT_NAMES, KIT_WORDS};
pub use text::{read, text};
pub use unfold::{Note, unfold};

use seed::Rng;

/// Ticks to a beat: a sixty-fourth is 6, a sixteenth triplet 16.
pub const TICKS: u32 = 96;
pub const MAX_PARTS: usize = 12;
pub const MAX_SECTIONS: usize = 24;
/// The most steps a line has: 1024, sixteen bars of sixty-fourths (a
/// written riff of mixed lengths fits; the band keeps room for it ahead).
pub const MAX_STEPS: usize = 1024;
/// The most steps a wheel has: the wheel writers (tradition's cycles, a
/// fresh theme) write no longer lines, and the wheels view edits no longer
/// ones. A longer line (a written riff) is the song's, up to [`MAX_STEPS`].
pub const WHEEL_STEPS: usize = 64;
/// The longest note loop.
pub const MAX_NOTES: usize = 32;
/// The most ways a phrase holds written down: a theme a phrase writes for
/// itself is written down when it is edited, with the ones before it; a
/// later theme cannot be edited ([`edit::changeable`]).
pub const MAX_WAYS: usize = 128;
pub const MAX_CHORDS: usize = 8;
/// The most bars a section lasts.
pub const MAX_BARS: u8 = 64;

/// How hard a hit is. `Soft` is a tremolo's picks between the beats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loud {
    Ghost,
    Soft,
    Plain,
    Accent,
}

impl Loud {
    /// One step softer (a tremolo's picks between the beats).
    pub fn softer(self) -> Loud {
        match self {
            Loud::Accent => Loud::Plain,
            Loud::Plain => Loud::Soft,
            Loud::Soft | Loud::Ghost => Loud::Ghost,
        }
    }
}

/// What pitch a hit sounds (pitched instruments), or how a drum is tuned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// The next note of its line's note loop (a wheel).
    Loop,
    /// Scale step `step` from the key note (from the chord's root, for a
    /// part that follows the chords), `alter` semitones off it.
    Step { step: i8, alter: i8 },
    /// Tone `n` of the chord sounding: 1, 3, 5 and 7 are its tones, 2, 4
    /// and 6 steps above its root, 8 and up the same an octave higher.
    Chord { n: i8, alter: i8 },
    /// The whole chord sounding, `octave` octaves up; `power`: root, fifth
    /// and octave.
    Full { octave: i8, power: bool },
    /// A drum, tuned this many semitones up.
    Shift(i8),
}

/// One sounding step: which of its instrument's strokes, how hard, and
/// what pitch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub stroke: u8,
    pub loud: Loud,
    pub tone: Tone,
}

impl Hit {
    /// Stroke `stroke` at `loud`, on the next note of the note loop.
    pub const fn new(stroke: u8, loud: Loud) -> Hit {
        Hit {
            stroke,
            loud,
            tone: Tone::Loop,
        }
    }
}

/// One step of a line: how long it lasts, and what it strikes if anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// Ticks, at least 1.
    pub len: u16,
    pub hit: Option<Hit>,
}

/// Where a line's hand comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// It starts on its section's downbeat (a section's own riff).
    WithSection,
    /// It keeps turning on the song's clock.
    Free,
}

/// Turns of a line per tick of the song, as a ratio of whole numbers
/// (1/1 in step; 145/144 drifts a step ahead every twelve turns of twelve).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Speed {
    pub num: u16,
    pub den: u16,
}

impl Speed {
    pub const SAME: Speed = Speed { num: 1, den: 1 };
}

/// Notes one after another, turning.
#[derive(Debug, PartialEq)]
pub struct Line {
    pub steps: Vec<Step>,
    pub turn: Turn,
    pub speed: Speed,
    /// The note loop: scale steps, one place per written hit (pitched
    /// instruments only). Never empty.
    pub notes: Vec<i8>,
}

/// `clone_from` writes in place: into a line with room for the steps and
/// notes it allocates nothing (the band's own buffers, on the music thread).
impl Clone for Line {
    fn clone(&self) -> Line {
        Line {
            steps: self.steps.clone(),
            turn: self.turn,
            speed: self.speed,
            notes: self.notes.clone(),
        }
    }

    fn clone_from(&mut self, from: &Line) {
        self.steps.clone_from(&from.steps);
        self.notes.clone_from(&from.notes);
        self.turn = from.turn;
        self.speed = from.speed;
    }
}

impl Line {
    /// An empty line with room for the longest played line and note loop:
    /// what a line is written into in place ([`Phrase::line_into`],
    /// [`unfold::line_into`]).
    pub fn room() -> Line {
        Line {
            steps: Vec::with_capacity(unfold::MAX_PLAYED),
            turn: Turn::Free,
            speed: Speed::SAME,
            notes: Vec::with_capacity(MAX_NOTES),
        }
    }

    /// Ticks in one turn (at least 1).
    pub fn ticks(&self) -> u64 {
        self.steps
            .iter()
            .map(|s| u64::from(s.len))
            .sum::<u64>()
            .max(1)
    }

    /// The tick at which step `k` starts.
    pub fn start_of(&self, k: usize) -> u64 {
        self.steps.iter().take(k).map(|s| u64::from(s.len)).sum()
    }

    pub fn hits(&self) -> usize {
        self.steps.iter().filter(|s| s.hit.is_some()).count()
    }

    /// The most common stroke (the last of equals; 7 with no hits).
    pub fn main_stroke(&self) -> u8 {
        main_stroke(&self.steps)
    }

    /// The most common of all its strokes (the last of equals; none: 0):
    /// what a lane of a kit of many drums is called by.
    pub fn most_struck(&self) -> u8 {
        let mut counts = [0u16; 256];
        for h in self.steps.iter().filter_map(|s| s.hit) {
            if let Some(c) = counts.get_mut(usize::from(h.stroke)) {
                *c = c.saturating_add(1);
            }
        }
        if counts.iter().all(|c| *c == 0) {
            return 0;
        }
        counts
            .iter()
            .enumerate()
            .max_by_key(|(_, c)| **c)
            .map_or(0, |(i, _)| i as u8)
    }
}

/// The most common of strokes 0 to 7 in `steps` (the last of equals; 7
/// with no hits): strokes numbered 8 and up are not counted, wherever they
/// fall. The conductor's count, as wheels has always made it;
/// [`Line::most_struck`] counts every stroke.
pub fn main_stroke(steps: &[Step]) -> u8 {
    let mut counts = [0u8; 8];
    for h in steps.iter().filter_map(|s| s.hit) {
        if let Some(c) = counts.get_mut(usize::from(h.stroke)) {
            *c = c.saturating_add(1);
        }
    }
    counts
        .iter()
        .enumerate()
        .max_by_key(|(_, c)| **c)
        .map_or(0, |(i, _)| i as u8)
}

/// How a link picks the way of the phrase it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// The same way wherever the phrase sounds in a round (a capital name
    /// in grammar: "Riff" is one riff all round); another every `hold`
    /// rounds ([`Phrase::way`]).
    Same,
    /// Chosen afresh at each occurrence, by how often each way is chosen.
    Fresh,
    /// Always this way.
    Fixed(u8),
}

/// How a link plays what it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Played {
    /// Twice as long per step up (half speed), half as long per step down.
    pub stretch: i8,
    /// Scale steps up (a tone of the chord: chord tones up; a drum: semitones up).
    pub shift: i8,
    /// Upside down: its scale steps mirrored about its first.
    pub upside: bool,
    pub backwards: bool,
    /// Every note longer than a sixteenth picked in sixteenths.
    pub tremolo: bool,
    /// Times one after another, at least 1: a [`Pick::Fresh`] link is
    /// chosen afresh each time, a [`Pick::Same`] one repeats exactly.
    pub times: u8,
}

impl Played {
    pub const AS_WRITTEN: Played = Played {
        stretch: 0,
        shift: 0,
        upside: false,
        backwards: false,
        tremolo: false,
        times: 1,
    };
}

/// A phrase in a chain, a layer, a cell or a section's chords.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub phrase: usize,
    pub pick: Pick,
    /// A changed repeat: one choice inside it made again, the same one
    /// wherever the changed phrase sounds in a round.
    pub changed: bool,
    pub played: Played,
}

impl Link {
    /// Phrase `phrase`, the same all round, as written.
    pub const fn to(phrase: usize) -> Link {
        Link {
            phrase,
            pick: Pick::Same,
            changed: false,
            played: Played::AS_WRITTEN,
        }
    }

    /// It plays its phrase's way as it is: no change, no transform.
    pub fn plain(&self) -> bool {
        !self.changed && self.played == Played::AS_WRITTEN && !matches!(self.pick, Pick::Fresh)
    }
}

/// How long a layer lasts beside the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// As long as it is (times its link's times).
    Once,
    /// Again and again until the longest of the others ends.
    Longest,
}

/// One of the layers of a phrase, sounding with the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layer {
    pub link: Link,
    pub fit: Fit,
}

/// A chord of a row and how long it lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub chord: Chord,
    /// Ticks; 0: until the section ends.
    pub len: u16,
}

/// What one way of a phrase is.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// Notes one after another.
    Line(Line),
    /// Smaller phrases one after another.
    Chain(Vec<Link>),
    /// Phrases sounding together: a beat's drums, a riff and its double.
    Layers(Vec<Layer>),
    /// A row of chords (a section's harmony).
    Chords(Vec<Change>),
}

/// One written form of a phrase.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// How often the song chooses it, 0 (never) to 3.
    pub often: u8,
    pub body: Body,
}

/// The longest a phrase or a cell lasts as played, through every chain,
/// layer, stretch, repeat and growth, in ticks: 2^24, some forty hours at
/// 120 bpm, so a reading's sums stay far inside whole numbers.
pub const MAX_LINE_TICKS: u64 = 1 << 24;
/// The most times a link plays its phrase one after another.
pub const MAX_TIMES: u8 = 64;

/// The most often a way is chosen.
pub const OFTEN: u8 = 3;
/// The most links in a chain or layers in a phrase.
pub const MAX_LINKS: usize = 32;
/// The most chords in a row.
pub const MAX_CHANGES: usize = 64;
/// How deep phrases may name phrases.
pub const MAX_DEPTH: usize = 12;
/// The most rounds a phrase grows for.
pub const MAX_GROW: u8 = 16;

/// How long link `l` lasts as played, its phrase lasting `lasts[phrase]`
/// ticks: stretched, then as many times as it plays.
fn link_ticks(lasts: &[u64], l: &Link) -> u64 {
    let once = lasts.get(l.phrase).copied().unwrap_or(0);
    let s = l.played.stretch;
    let once = if s > 0 {
        once.saturating_mul(1 << s.unsigned_abs().min(8))
    } else {
        (once >> s.unsigned_abs().min(63)).max(1)
    };
    once.saturating_mul(u64::from(l.played.times.max(1)))
}

/// How heavy grammar's guitar amps may be driven, as a multiple of each
/// patch's own drive (grammar's old heavy slider).
pub const HEAVY: std::ops::RangeInclusive<f32> = 0.2..=2.5;

impl Way {
    /// A way that is a line, chosen as often as most.
    pub fn of(line: Line) -> Way {
        Way {
            often: 1,
            body: Body::Line(line),
        }
    }

    /// Its line, if it is one.
    pub fn line(&self) -> Option<&Line> {
        match &self.body {
            Body::Line(l) => Some(l),
            _ => None,
        }
    }

    pub fn line_mut(&mut self) -> Option<&mut Line> {
        match &mut self.body {
            Body::Line(l) => Some(l),
            _ => None,
        }
    }

    /// The phrases it names.
    pub fn links(&self) -> impl Iterator<Item = &Link> {
        let (chain, layers): (&[Link], &[Layer]) = match &self.body {
            Body::Chain(c) => (c, &[]),
            Body::Layers(l) => (&[], l),
            Body::Line(_) | Body::Chords(_) => (&[], &[]),
        };
        chain.iter().chain(layers.iter().map(|l| &l.link))
    }
}

/// A phrase that gains one `cell` a round, up to `most` - 1 cells, and then
/// loses them again (grammar's `Riff => Riff cell`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grow {
    pub cell: usize,
    /// Rounds it grows for, 2 to [`MAX_GROW`].
    pub most: u8,
}

impl Grow {
    /// Cells it has in `round`: none in round 0, one more each round up
    /// to `most` - 1, then one fewer each round back to none, and again.
    pub fn cells(&self, round: u64) -> u64 {
        let most = u64::from(self.most.max(2));
        let period = 2 * (most - 1);
        let x = round % period;
        if x < most { x } else { period - x }
    }
}

/// What a part plays for a while: a riff, a beat, a melody, a row of chords.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    /// Its name, in plain words ("Chugs", "Blast", "Drop beat").
    pub name: String,
    /// One or more. Every `hold` rounds another way plays ([`Phrase::way`]).
    ///
    /// In a phrase that writes its own themes (`fresh`), a way is a theme by
    /// its place: way `n` is theme `n`, heard from round `n * hold`, and the
    /// themes after the ways written down are the writer's. So its ways are
    /// never pushed, inserted, removed or reordered with plain `Vec`
    /// operations: one way pushed or removed moves every later theme by
    /// `hold` rounds, and one pushed past the end replaces the writer's own
    /// theme there. A theme is changed in its place through [`edit`]'s line
    /// edits, which first write it down, with every theme before it as the
    /// writer wrote it; a theme is given back to the writer only from the end
    /// (the last way written down, never way 0, which the writer varies).
    pub ways: Vec<Way>,
    /// Rounds each way is held, at least 1.
    pub hold: u8,
    /// It writes a theme of its own for every `hold` rounds after its
    /// ways: way `n` is theme `n`, written down or not.
    pub fresh: Option<Fresh>,
    /// Carried from round to round (grammar's `keep`): its choices are the
    /// same every round, and each round, with this chance, one of them is
    /// made again and stays so (it wears); up to sixteen choices stay worn
    /// at once, and past that the one worn longest ago goes back.
    pub carry: Option<f32>,
    pub grow: Option<Grow>,
}

impl Phrase {
    /// A phrase of one way.
    pub fn one(line: Line) -> Phrase {
        Phrase::of(String::new(), Body::Line(line))
    }

    /// A phrase named `name` of one way.
    pub fn of(name: String, body: Body) -> Phrase {
        Phrase {
            name,
            ways: vec![Way { often: 1, body }],
            hold: 1,
            fresh: None,
            carry: None,
            grow: None,
        }
    }

    /// Way `way` of a song grown from `seed`, if it is a line: written
    /// down, or the theme the phrase writes for itself.
    pub fn line(&self, seed: u64, way: usize) -> Option<std::borrow::Cow<'_, Line>> {
        if let Some(w) = self.ways.get(way) {
            return w.line().map(std::borrow::Cow::Borrowed);
        }
        let mut out = self.ways.first()?.line()?.clone();
        self.line_into(seed, way, &mut out)
            .then_some(std::borrow::Cow::Owned(out))
    }

    /// Writes way `way` into `out` in place, as [`Phrase::line`] reads it:
    /// into a [`Line::room`] it allocates nothing. Whether there is one.
    pub fn line_into(&self, seed: u64, way: usize, out: &mut Line) -> bool {
        if let Some(w) = self.ways.get(way) {
            let Some(l) = w.line() else { return false };
            out.clone_from(l);
            return true;
        }
        let (Some(first), Some(fresh)) =
            (self.ways.first().and_then(Way::line), self.fresh.as_ref())
        else {
            return false;
        };
        fresh.write(first, seed, way as u64, out);
        true
    }

    /// The way playing in `round` of a song grown from `seed`, for a
    /// [`Pick::Same`] link. A phrase that writes its own themes plays theme
    /// `round / hold`: a new one every `hold` rounds that never comes back.
    /// Any other plays its first way that is chosen at all in round 0, then
    /// every `hold` rounds another than the one before, drawn by how often
    /// each is chosen from a hash of (seed, round). Every phrase with as
    /// many ways, as often, and the same hold moves on together, the ways
    /// never fall into a cycle of rounds, and the song still plays the same
    /// every time.
    pub fn way(&self, seed: u64, round: u64) -> usize {
        if self.fresh.is_some() {
            return usize::try_from(round / u64::from(self.hold.max(1))).unwrap_or(usize::MAX);
        }
        let mut way = self.ways.iter().position(|w| w.often > 0).unwrap_or(0);
        if self.ways.len() > 1 {
            for g in 1..=round / u64::from(self.hold.max(1)) {
                way = self.other(way, Rng::stream(seed, 0x3A75, g).next_u64());
            }
        }
        way
    }

    /// A way other than `way`, drawn by how often each is chosen from hash
    /// `h`, counting on from the one after `way`; `way` if no other is
    /// ever chosen. With every way as often, way + 1 + h mod (ways - 1).
    pub fn other(&self, way: usize, h: u64) -> usize {
        let n = self.ways.len();
        let often = |k: usize| u64::from(self.ways.get(k).map_or(0, |w| w.often));
        let others = (1..n).map(|i| (way + i) % n);
        let total: u64 = others.clone().map(often).sum();
        if total == 0 {
            return way;
        }
        let mut x = h % total;
        for k in others {
            if x < often(k) {
                return k;
            }
            x -= often(k);
        }
        way
    }

    /// A way drawn by how often each is chosen, from hash `h` (a
    /// [`Pick::Fresh`] link's choice); the first if none is ever chosen.
    pub fn draw(&self, h: u64) -> usize {
        let total: u64 = self.ways.iter().map(|w| u64::from(w.often)).sum();
        if total == 0 {
            return 0;
        }
        let mut x = h % total;
        for (k, w) in self.ways.iter().enumerate() {
            if x < u64::from(w.often) {
                return k;
            }
            x -= u64::from(w.often);
        }
        0
    }

    /// It is a row of chords.
    pub fn chords(&self) -> bool {
        self.ways
            .first()
            .is_some_and(|w| matches!(w.body, Body::Chords(_)))
    }
}

/// How a part plays: it decides how the band varies it turn by turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    /// The key pattern everyone locks to (clave, bell): never varied.
    Time,
    /// Punctuation of a long cycle (gong, surdo): never varied.
    Marks,
    /// Holds the groove: small variations.
    Groove,
    /// Improvises from its licks, fills and cadences.
    Lead,
    /// Comes and goes with the energy, turning now and then.
    Colour,
    /// A pitched line: its rhythm varies a little.
    Melody,
    Bass,
    /// A sustained ground.
    Drone,
}

/// A part that plays another part's line as the band plays it, with its
/// own instrument (a kick doubling the riff, the second guitar).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tie {
    pub part: usize,
    /// Every hit as this stroke, if given.
    pub stroke: Option<u8>,
}

/// One player in the band.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub instrument: Instrument,
    pub manner: Manner,
    pub level: f32,
    /// -1 left .. 1 right.
    pub pan: f32,
    /// Reverb and echo sends.
    pub room: f32,
    pub echo: f32,
    /// Octaves above the key note (pitched instruments).
    pub octave: i8,
    /// A drum head's tuning, times the instrument's own.
    pub tune: f32,
    /// How late the odd steps are, as a share of their length.
    pub swing: f32,
    /// How freely the band varies it, 0..1.
    pub varies: f32,
    /// The energy at which it joins, 0..1.
    pub joins: f32,
    /// Its notes are counted from the chord's root, not the key note.
    pub follows: bool,
    pub tie: Option<Tie>,
    /// The phrase whose ways are its licks (a lead's vocabulary).
    pub licks: Option<usize>,
    pub mute: bool,
    pub alone: bool,
    /// Played as written, at every energy.
    pub steady: bool,
    /// One note at a time, sliding into a note while the last is held.
    pub mono: bool,
    /// Chords in four parts, the bass apart from the upper three.
    pub satb: bool,
}

impl Part {
    pub fn new(name: &str, instrument: Instrument, manner: Manner) -> Part {
        Part {
            name: name.to_string(),
            instrument,
            manner,
            level: 1.0,
            pan: 0.0,
            room: 0.2,
            echo: 0.0,
            octave: 0,
            tune: 1.0,
            swing: 0.0,
            varies: 0.3,
            joins: 0.0,
            follows: false,
            tie: None,
            licks: None,
            mute: false,
            alone: false,
            steady: false,
            mono: false,
            satb: false,
        }
    }
}

/// What kind of stretch a section is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Intro,
    Verse,
    Chorus,
    Bridge,
    Breakdown,
    Build,
    Peak,
    Outro,
}

pub const KINDS: [Kind; 8] = [
    Kind::Intro,
    Kind::Verse,
    Kind::Chorus,
    Kind::Bridge,
    Kind::Breakdown,
    Kind::Build,
    Kind::Peak,
    Kind::Outro,
];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Intro => "intro",
            Kind::Verse => "verse",
            Kind::Chorus => "chorus",
            Kind::Bridge => "bridge",
            Kind::Breakdown => "breakdown",
            Kind::Build => "build",
            Kind::Peak => "peak",
            Kind::Outro => "outro",
        }
    }
}

/// What one part plays in one section, again and again to its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// What it plays, or none: silent.
    pub plays: Option<Link>,
    /// What its last bars play instead (a fill), if anything.
    pub ends: Option<Link>,
}

impl Cell {
    pub const SILENT: Cell = Cell {
        plays: None,
        ends: None,
    };

    /// Phrase `phrase`, the same all round, as written.
    pub const fn to(phrase: usize) -> Cell {
        Cell {
            plays: Some(Link::to(phrase)),
            ends: None,
        }
    }

    /// The phrase it plays, if any.
    pub fn phrase(&self) -> Option<usize> {
        self.plays.map(|l| l.phrase)
    }
}

/// A stretch of the song.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub kind: Kind,
    pub bars: u8,
    /// How intense it is, 0..1.
    pub energy: f32,
    /// One per part.
    pub cells: Vec<Cell>,
    /// Its own row of chords; none: the song's chord loop.
    pub chords: Option<Link>,
}

/// How chord tones stack on a root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /// Thirds from the scale.
    Scale,
    Major,
    Minor,
    Diminished,
    Augmented,
}

/// The seventh a chord has, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seventh {
    None,
    /// The one its scale (or its quality) gives.
    Natural,
    Major,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    /// A scale step.
    pub root: i8,
    /// Semitones the root is moved off the scale (a borrowed chord).
    pub alter: i8,
    pub quality: Quality,
    pub seventh: Seventh,
    /// Which of its tones is in the bass (0: the root).
    pub inversion: u8,
    /// The third raised to a fourth.
    pub sus: bool,
}

impl Chord {
    /// The chord on scale step `root`, of `quality`.
    pub const fn on(root: i8, quality: Quality) -> Chord {
        Chord {
            root,
            alter: 0,
            quality,
            seventh: Seventh::None,
            inversion: 0,
            sus: false,
        }
    }
}

/// The chord loop. It turns on the song's clock, like a free line.
#[derive(Clone, Debug, PartialEq)]
pub struct Chords {
    pub list: Vec<Chord>,
    /// Bars each chord lasts.
    pub bars: u8,
}

/// A scale in whole cents above the key note: 12-note modes, a just raga,
/// slendro or pelog.
#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    pub name: String,
    /// 1 to 12 steps, the first 0.
    pub cents: Vec<u16>,
}

impl Scale {
    /// How a chord on scale step `root` feels, in a plain word.
    pub fn feeling(&self, root: i8) -> &'static str {
        match i32::from(root).rem_euclid(self.steps()) {
            0 => "home",
            1 => "lift",
            2 => "dream",
            3 => "away",
            4 => "tense",
            5 => "longing",
            6 => "edge",
            _ => "colour",
        }
    }

    /// Steps to an octave.
    pub fn steps(&self) -> i32 {
        self.cents.len().max(1) as i32
    }

    /// Cents above the key note of scale step `degree` (any octave).
    pub fn cents_of(&self, degree: i32) -> i32 {
        let n = self.steps();
        let i = degree.rem_euclid(n) as usize;
        degree.div_euclid(n) * 1200 + self.cents.get(i).map_or(0, |c| i32::from(*c))
    }

    /// Chord `c`'s tones from `octave`: root, fifth, root, third, fifth and
    /// root again an octave up each, in cents above the key note.
    pub fn chord(&self, c: Chord, octave: i32) -> [i32; 6] {
        let root = i32::from(c.root) + octave * self.steps();
        let base = self.cents_of(root) + 100 * i32::from(c.alter);
        let (third, fifth) = match c.quality {
            Quality::Major => (400, 700),
            Quality::Minor => (300, 700),
            Quality::Diminished => (300, 600),
            Quality::Augmented => (400, 800),
            Quality::Scale => (
                self.cents_of(root + 2) - self.cents_of(root),
                self.cents_of(root + 4) - self.cents_of(root),
            ),
        };
        [0, fifth, 1200, 1200 + third, 1200 + fifth, 2400].map(|c| base + c)
    }

    /// Chord `c`'s tones in cents above the key note, root first, then its
    /// third, fifth and perhaps seventh, within an octave of the root (which
    /// is within the first octave), how many there are, and which is in the
    /// bass. A chord on the scale stacks every other step (a pentatonic
    /// scale's thirds too), its fifth made perfect when the scale's is more
    /// than a semitone off; any other is built by its quality.
    pub fn tones(&self, c: Chord) -> ([i32; 4], usize, usize) {
        let root = i32::from(c.root);
        let at = |k: i32| self.cents_of(root + k);
        let (r, third, fifth, seventh) = match c.quality {
            Quality::Scale if c.alter == 0 => {
                let r = at(0);
                let fifth = at(4);
                let fifth = if (fifth - r - 700).abs() <= 100 {
                    fifth
                } else {
                    r + 700
                };
                let seventh = match c.seventh {
                    Seventh::Natural => Some(at(6)),
                    Seventh::Major => Some(r + 1100),
                    Seventh::None => None,
                };
                (r, at(2).max(r + 250), fifth, seventh)
            }
            q => {
                let r = (at(0) + 100 * i32::from(c.alter)).rem_euclid(1200);
                let (third, fifth) = match q {
                    Quality::Major => (400, 700),
                    Quality::Diminished => (300, 600),
                    Quality::Augmented => (400, 800),
                    Quality::Minor | Quality::Scale => (300, 700),
                };
                let seventh = match (c.seventh, q) {
                    (Seventh::None, _) => None,
                    (Seventh::Major, _) => Some(r + 1100),
                    (Seventh::Natural, Quality::Diminished) => Some(r + 900),
                    (Seventh::Natural, _) => Some(r + 1000),
                };
                (r, r + third, r + fifth, seventh)
            }
        };
        let third = if c.sus { r + 500 } else { third };
        let n = if seventh.is_some() { 4 } else { 3 };
        (
            [r, third, fifth, seventh.unwrap_or(r)],
            n,
            usize::from(c.inversion).min(n - 1),
        )
    }

    /// Tone `n` of a chord whose tones are `tones` (of `count`), in cents:
    /// 1, 3, 5 and 7 its tones, 2, 4 and 6 steps above its root, 8 and up
    /// the same an octave higher.
    pub fn chord_tone(tones: &[i32; 4], count: usize, n: i32) -> i32 {
        let n = n.max(1) - 1;
        let [root, third, fifth, seventh] = *tones;
        let cents = match n.rem_euclid(7) {
            0 => root,
            1 => root + 200,
            2 => third,
            3 => root + 500,
            4 => fifth,
            5 => root + 900,
            _ if count > 3 => seventh,
            _ => root + 1000,
        };
        cents + 1200 * n.div_euclid(7)
    }
}

/// How the tempo moves over a song.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TempoArc {
    Steady,
    /// Rises to `to` times over `bars`, then eases back (laya).
    Accel {
        to: f32,
        bars: u16,
    },
    /// Breathes by `depth` over `bars`, holding back into each bar's end.
    Breath {
        depth: f32,
        bars: u16,
    },
}

/// The key of each round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Travel {
    /// Always the key note.
    Home,
    /// A step each round, never far from home.
    Wander,
    /// Through these keys in order (semitones from home), each for `every`
    /// rounds, and round again.
    Keys { every: u8, keys: Vec<i8> },
}

/// The most keys a song travels through.
pub const MAX_KEYS: usize = 12;

/// The reverb room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub size: f32,
    pub decay: f32,
    /// The frequency the tail darkens above.
    pub tone: f32,
    pub predelay: f32,
    /// Its return level.
    pub wet: f32,
}

/// The mix the song was written for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bus {
    pub room: Room,
    /// The echo's time, in ticks.
    pub echo: u16,
    /// Guitar amp gain, 0..1.
    pub drive: f32,
    /// How hard grammar's guitar amps are driven: a multiple of each
    /// patch's own drive, [`HEAVY`]; 1 as the patch has it.
    pub heavy: f32,
    /// Tape warmth, 0..1.
    pub tape: f32,
    /// Make-up gain, so songs sit at one loudness.
    pub gain: f32,
}

/// What leads do on a section's last bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// A phrase three times, landing on the one (tihai).
    Tihai,
    /// A fill over the bar's last part.
    Fill,
    /// The floor drops out for the second half of the bar; the lead rolls.
    Break,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cadence {
    /// Bars in a phrase: the slow swell of the energy is four of them.
    pub bars: u8,
    pub end: End,
}

/// The one thing being played and changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    /// What kind of song its writer made ("Thall").
    pub genre: String,
    /// Who wrote it, by the writer's own word ("rules"; none: wheels'
    /// cycles), so VARY and "write one for me" ask the same writer.
    pub writer: String,
    pub seed: u64,
    pub bpm: f32,
    pub tempo_arc: TempoArc,
    /// The key note, as a MIDI note number.
    pub home: u8,
    pub scale: Scale,
    pub travel: Travel,
    pub bus: Bus,
    /// Ticks in a bar.
    pub bar: u16,
    pub cadence: Cadence,
    pub chords: Chords,
    pub parts: Vec<Part>,
    pub phrases: Vec<Phrase>,
    /// In order; the song goes round them for ever.
    pub sections: Vec<Section>,
}

impl Song {
    /// An empty song: one verse of four bars of 4/4 at 120, nobody playing.
    pub fn blank(seed: u64) -> Song {
        Song {
            genre: String::new(),
            writer: String::new(),
            seed,
            bpm: 120.0,
            tempo_arc: TempoArc::Steady,
            home: 45,
            scale: Scale {
                name: "minor".into(),
                cents: vec![0, 200, 300, 500, 700, 800, 1000],
            },
            travel: Travel::Home,
            bus: Bus {
                room: Room {
                    size: 1.0,
                    decay: 1.5,
                    tone: 6000.0,
                    predelay: 0.02,
                    wet: 0.2,
                },
                echo: 72,
                drive: 0.0,
                heavy: 1.0,
                tape: 0.0,
                gain: 1.0,
            },
            bar: (TICKS * 4) as u16,
            cadence: Cadence {
                bars: 4,
                end: End::Fill,
            },
            chords: Chords {
                list: vec![Chord::on(0, Quality::Scale)],
                bars: 1,
            },
            parts: Vec::new(),
            phrases: Vec::new(),
            sections: vec![Section {
                kind: Kind::Verse,
                bars: 4,
                energy: 0.5,
                cells: Vec::new(),
                chords: None,
            }],
        }
    }

    /// The note `cents` above the key note, with the key moved `key`
    /// semitones: "F#".
    pub fn note_name(&self, key: i32, cents: i32) -> &'static str {
        const NAMES: [&str; 12] = [
            "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
        ];
        let semi = i32::from(self.home) + key + (cents as f32 / 100.0).round() as i32;
        NAMES
            .get(semi.rem_euclid(12) as usize)
            .copied()
            .unwrap_or("C")
    }

    /// Chord `c`'s root and what its third and fifth make it, from the key
    /// moved `key` semitones: ("F#", "minor"); a chord of no plain third
    /// gives "".
    fn chord_words(&self, c: Chord, key: i32) -> (&'static str, &'static str, bool) {
        let ([root, third, fifth, _], n, _) = self.scale.tones(c);
        let kind = match (third - root, fifth - root, c.sus) {
            (_, _, true) => "sus",
            (300, 600, _) => "diminished",
            (400, 800, _) => "augmented",
            (300, _, _) => "minor",
            (400, _, _) => "major",
            _ => "",
        };
        (self.note_name(key, root), kind, n > 3)
    }

    /// A chord in short: "F#m", "G", "A7", "Bdim".
    pub fn chord_name(&self, c: Chord, key: i32) -> String {
        let (root, kind, seventh) = self.chord_words(c, key);
        let kind = match kind {
            "minor" => "m",
            "diminished" => "dim",
            "augmented" => "aug",
            "sus" => "sus",
            _ => "",
        };
        format!("{root}{kind}{}", if seventh { "7" } else { "" })
    }

    /// A chord in full: "F# minor", "A major seventh".
    pub fn chord_long(&self, c: Chord, key: i32) -> String {
        let (root, kind, seventh) = self.chord_words(c, key);
        let seventh = if seventh { " seventh" } else { "" };
        match kind {
            "" => format!("{root}{seventh}"),
            kind => format!("{root} {kind}{seventh}"),
        }
    }

    /// Bars in one round.
    pub fn round_bars(&self) -> u64 {
        self.sections.iter().map(|s| u64::from(s.bars)).sum()
    }

    /// The tick at which section `k` of `round` starts, played straight through.
    pub fn section_start(&self, round: u64, k: usize) -> u64 {
        let before: u64 = self
            .sections
            .iter()
            .take(k)
            .map(|s| u64::from(s.bars))
            .sum();
        (round * self.round_bars() + before) * u64::from(self.bar)
    }

    /// Ticks a second at the written tempo.
    pub fn tick_rate(&self) -> f64 {
        f64::from(self.bpm) / 60.0 * f64::from(TICKS)
    }

    /// Seconds one round lasts at the written tempo.
    pub fn seconds(&self) -> f32 {
        (self.round_bars() as f64 * f64::from(self.bar) / self.tick_rate().max(1.0)) as f32
    }

    /// Semitones the key has moved from home in `round`: the travel list's
    /// key for it, or when the song wanders, a step each round (a hash of
    /// the seed and the round), back home if it strays past a fourth below
    /// or a fifth above.
    pub fn key(&self, round: u64) -> i32 {
        match &self.travel {
            Travel::Home => return 0,
            Travel::Keys { every, keys } => {
                let n = keys.len().max(1) as u64;
                let at = (round / u64::from((*every).max(1))) % n;
                return keys.get(at as usize).map_or(0, |k| i32::from(*k));
            }
            Travel::Wander => {}
        }
        let mut key = 0;
        for r in 1..=round {
            let mut rng = Rng::stream(self.seed, 0x4E7, r);
            key += *rng.pick(&[2i32, 5, -2, 3, -5, 0]).unwrap_or(&0);
            if !(-5..=7).contains(&key) {
                key = 0;
            }
        }
        key
    }

    /// The chord sounding in bar `bar` of the song (counted from its start).
    pub fn chord(&self, bar: u64) -> Chord {
        let n = self.chords.list.len().max(1) as u64;
        let at = (bar / u64::from(self.chords.bars.max(1))) % n;
        self.chords
            .list
            .get(at as usize)
            .copied()
            .unwrap_or(Chord::on(0, Quality::Scale))
    }

    /// The scale step part `p` sounds for place `pos` of `notes` under `chord`.
    pub fn degree(&self, p: &Part, notes: &[i8], pos: u64, chord: Chord) -> i32 {
        let d = notes
            .get((pos % notes.len().max(1) as u64) as usize)
            .map_or(0, |d| i32::from(*d));
        let root = if p.follows { i32::from(chord.root) } else { 0 };
        d + root + i32::from(p.octave) * self.scale.steps()
    }

    /// Whether the song holds together: every count within its limits and
    /// every reference to something that exists. [`read`] refuses a text
    /// that does not; every [`edit`] keeps it true.
    pub fn check(&self) -> Result<(), String> {
        let unit = |v: f32, what: &str| {
            (v.is_finite() && (0.0..=1.0).contains(&v))
                .then_some(())
                .ok_or(format!("{what} {v} is not between 0 and 1"))
        };
        let finite = |v: f32, what: &str| {
            v.is_finite()
                .then_some(())
                .ok_or(format!("{what} is not a number"))
        };
        if !(20.0..=400.0).contains(&self.bpm) {
            return Err(format!("{} bpm", self.bpm));
        }
        match self.tempo_arc {
            TempoArc::Steady => {}
            TempoArc::Accel { to, bars } if (0.25..=4.0).contains(&to) && bars > 0 => {}
            TempoArc::Breath { depth, bars } if (0.0..=0.5).contains(&depth) && bars > 0 => {}
            arc => return Err(format!("tempo {arc:?}")),
        }
        if !(12..=108).contains(&self.home) {
            return Err(format!("key note {}", self.home));
        }
        if self.scale.cents.is_empty()
            || self.scale.cents.len() > 12
            || self.scale.cents.first() != Some(&0)
            || self.scale.cents.iter().any(|c| *c >= 1200)
        {
            return Err(format!("scale {:?}", self.scale.cents));
        }
        let r = self.bus.room;
        for (v, what) in [
            (r.size, "room size"),
            (r.decay, "room decay"),
            (r.tone, "room tone"),
            (r.predelay, "predelay"),
            (self.bus.gain, "gain"),
        ] {
            finite(v, what)?;
        }
        unit(r.wet, "room level")?;
        unit(self.bus.drive, "drive")?;
        if !HEAVY.contains(&self.bus.heavy) {
            return Err(format!("heavy {}", self.bus.heavy));
        }
        unit(self.bus.tape, "tape")?;
        if self.bar == 0 || self.cadence.bars == 0 || self.chords.bars == 0 {
            return Err("a bar, phrase or chord of no length".into());
        }
        if self.chords.list.is_empty() || self.chords.list.len() > MAX_CHORDS {
            return Err(format!("{} chords", self.chords.list.len()));
        }
        let parts = self.parts.len();
        if parts > MAX_PARTS {
            return Err(format!("{parts} parts"));
        }
        for (i, p) in self.parts.iter().enumerate() {
            for (v, what) in [(p.room, "room"), (p.echo, "echo"), (p.varies, "varies")] {
                unit(v, what)?;
            }
            unit(p.joins, "joins")?;
            unit(p.swing, "swing")?;
            for (v, what) in [(p.level, "level"), (p.pan, "pan"), (p.tune, "tune")] {
                finite(v, what)?;
            }
            if let Some(t) = p.tie {
                let to = self
                    .parts
                    .get(t.part)
                    .ok_or(format!("part {i} ties to nobody"))?;
                if t.part == i || to.tie.is_some() {
                    return Err(format!("part {i} ties to a tied part"));
                }
            }
            if p.licks.is_some_and(|l| l >= self.phrases.len()) {
                return Err(format!("part {i}'s licks are missing"));
            }
        }
        let phrases = self.phrases.len();
        let link = |l: &Link, what: &str| self.link_plays(l).map_err(|e| format!("{what} {e}"));
        for (i, ph) in self.phrases.iter().enumerate() {
            if ph.ways.is_empty() || ph.ways.len() > MAX_WAYS || ph.hold == 0 {
                return Err(format!("phrase {i} has {} ways", ph.ways.len()));
            }
            if let Some(f) = &ph.fresh {
                f.writes.check().map_err(|e| format!("phrase {i}: {e}"))?;
                if ph.ways.first().and_then(Way::line).is_none() {
                    return Err(format!("phrase {i} writes themes of no line"));
                }
            }
            if let Some(c) = ph.carry {
                unit(c, "wear")?;
            }
            if let Some(g) = ph.grow
                && (g.cell >= phrases || !(2..=MAX_GROW).contains(&g.most))
            {
                return Err(format!("phrase {i} grows {g:?}"));
            }
            for w in &ph.ways {
                if w.often > OFTEN {
                    return Err(format!("phrase {i} has a way chosen {} often", w.often));
                }
                match &w.body {
                    Body::Line(l) => {
                        if l.steps.is_empty() || l.steps.len() > MAX_STEPS {
                            return Err(format!("phrase {i} has {} steps", l.steps.len()));
                        }
                        // A struck step of no length sounds together with
                        // the next, which has one.
                        let empty = |s: &Step| s.len == 0 && s.hit.is_none();
                        if l.steps.iter().any(empty) || l.steps.last().is_some_and(|s| s.len == 0) {
                            return Err(format!("phrase {i} has a step of no length"));
                        }
                        if l.notes.is_empty() || l.notes.len() > MAX_NOTES {
                            return Err(format!("phrase {i} has {} notes", l.notes.len()));
                        }
                        if l.speed.num == 0 || l.speed.den == 0 {
                            return Err(format!("phrase {i} does not turn"));
                        }
                    }
                    Body::Chain(links) if (1..=MAX_LINKS).contains(&links.len()) => {
                        for l in links {
                            link(l, &format!("phrase {i}"))?;
                        }
                    }
                    Body::Layers(layers) if (1..=MAX_LINKS).contains(&layers.len()) => {
                        for l in layers {
                            link(&l.link, &format!("phrase {i}"))?;
                        }
                    }
                    Body::Chords(row) if (1..=MAX_CHANGES).contains(&row.len()) => {
                        if row.iter().any(|c| c.chord.inversion > 3) {
                            return Err(format!(
                                "phrase {i} has a chord inverted past its seventh"
                            ));
                        }
                    }
                    _ => return Err(format!("phrase {i} has an empty way")),
                }
            }
        }
        self.acyclic()?;
        // How long each phrase lasts as played, through every chain, layer,
        // stretch, repeat and growth: none longer than a line may be, so a
        // reading's sums stay far inside whole numbers.
        let lasts = self.played_ticks();
        if let Some((i, n)) = lasts.iter().enumerate().find(|(_, n)| **n > MAX_LINE_TICKS) {
            return Err(format!(
                "phrase {i} lasts {n} ticks as played: no song lasts over {MAX_LINE_TICKS}"
            ));
        }
        if self.sections.is_empty() || self.sections.len() > MAX_SECTIONS {
            return Err(format!("{} sections", self.sections.len()));
        }
        for (k, s) in self.sections.iter().enumerate() {
            unit(s.energy, "energy")?;
            if s.bars == 0 || s.bars > MAX_BARS {
                return Err(format!("section {k} lasts {} bars", s.bars));
            }
            if s.cells.len() != parts {
                return Err(format!("section {k} has {} cells", s.cells.len()));
            }
            for c in &s.cells {
                for l in c.plays.iter().chain(c.ends.iter()) {
                    link(l, &format!("section {k}"))?;
                    let n = link_ticks(&lasts, l);
                    if n > MAX_LINE_TICKS {
                        return Err(format!(
                            "a cell of section {k} lasts {n} ticks as played: no song lasts over {MAX_LINE_TICKS}"
                        ));
                    }
                }
            }
            if let Some(l) = &s.chords {
                link(l, &format!("section {k}'s chords"))?;
            }
        }
        if let Travel::Keys { every, keys } = &self.travel
            && (*every == 0
                || keys.is_empty()
                || keys.len() > MAX_KEYS
                || keys.iter().any(|k| !(-12..=12).contains(k)))
        {
            return Err(format!("travel {every} {keys:?}"));
        }
        Ok(())
    }

    /// Whether link `l` is one this song plays: its phrase there, and the
    /// way it is fixed on; played 1 to [`MAX_TIMES`] times, stretched at
    /// most threefold. What is wrong with it, if not.
    fn link_plays(&self, l: &Link) -> Result<(), String> {
        match self.phrases.get(l.phrase) {
            None => Err("names a phrase that is missing".into()),
            Some(p)
                if !(1..=MAX_TIMES).contains(&l.played.times)
                    || !(-3..=3).contains(&l.played.stretch)
                    || matches!(l.pick, Pick::Fixed(w)
                        if p.fresh.is_none() && usize::from(w) >= p.ways.len()) =>
            {
                Err(format!("plays a phrase {:?}", l.played))
            }
            Some(_) => Ok(()),
        }
    }

    /// Whether cell `c` is one this song plays, whatever else in the song
    /// is wrong: what it plays and ends with are links that play
    /// ([`Song::check`]'s rule for a link), neither longer than a song
    /// lasts. So an edit of a cell is judged by the cell alone.
    pub(crate) fn takes(&self, c: &Cell) -> bool {
        // A phrase that names itself has no length to compare.
        let lasts = self.acyclic().is_ok().then(|| self.played_ticks());
        c.plays.iter().chain(c.ends.iter()).all(|l| {
            self.link_plays(l).is_ok()
                && lasts
                    .as_ref()
                    .is_none_or(|lasts| link_ticks(lasts, l) <= MAX_LINE_TICKS)
        })
    }

    /// How long each phrase lasts as played, in ticks (saturating): its
    /// longest way, its lines at their speed, its chains end to end, its
    /// layers as long as the longest, each link stretched and repeated, and
    /// every cell it may grow by after it. Names must not loop
    /// ([`Song::acyclic`]); a name out of the song lasts nothing.
    fn played_ticks(&self) -> Vec<u64> {
        let n = self.phrases.len();
        let mut lasts: Vec<Option<u64>> = vec![None; n];
        // Depth first, a phrase once all it names are known.
        for start in 0..n {
            let mut todo = vec![start];
            while let Some(&p) = todo.last() {
                if lasts.get(p).is_some_and(Option::is_some) {
                    todo.pop();
                    continue;
                }
                let Some(ph) = self.phrases.get(p) else {
                    todo.pop();
                    continue;
                };
                let names = ph
                    .ways
                    .iter()
                    .flat_map(|w| w.links().map(|l| l.phrase))
                    .chain(ph.grow.map(|g| g.cell));
                let waiting: Vec<usize> = names
                    .filter(|q| *q < n && lasts.get(*q).is_some_and(Option::is_none))
                    .collect();
                if !waiting.is_empty() {
                    todo.extend(waiting);
                    continue;
                }
                let known: Vec<u64> = lasts.iter().map(|x| x.unwrap_or(0)).collect();
                let way = |w: &Way| match &w.body {
                    // Every step at least a tick, as it is played.
                    Body::Line(l) => l.steps.iter().fold(0u64, |a, s| {
                        let len = u64::from(s.len) * u64::from(l.speed.den)
                            / u64::from(l.speed.num.max(1));
                        a.saturating_add(len.max(1))
                    }),
                    Body::Chain(links) => links
                        .iter()
                        .fold(0u64, |a, l| a.saturating_add(link_ticks(&known, l))),
                    Body::Layers(layers) => layers
                        .iter()
                        .map(|l| link_ticks(&known, &l.link))
                        .max()
                        .unwrap_or(0),
                    Body::Chords(row) => row
                        .iter()
                        .fold(0u64, |a, c| a.saturating_add(u64::from(c.len.max(1)))),
                };
                let mut t = ph.ways.iter().map(way).max().unwrap_or(0);
                if let Some(g) = ph.grow {
                    let cell = known.get(g.cell).copied().unwrap_or(0);
                    t = t.saturating_add(cell.saturating_mul(u64::from(g.most.saturating_sub(1))));
                }
                if let Some(slot) = lasts.get_mut(p) {
                    *slot = Some(t);
                }
                todo.pop();
            }
        }
        lasts.into_iter().map(|x| x.unwrap_or(0)).collect()
    }

    /// No phrase names itself through any chain of names (a grown cell
    /// included), and none lies more than [`MAX_DEPTH`] names deep.
    pub(crate) fn acyclic(&self) -> Result<(), String> {
        // 0: not looked at; 1: being looked at (a name back to it is a
        // loop); 2 + d: done, reaching d names deep.
        let mut state = vec![0usize; self.phrases.len()];
        let names = |p: usize| -> Vec<usize> {
            self.phrases.get(p).map_or(Vec::new(), |ph| {
                ph.ways
                    .iter()
                    .flat_map(|w| w.links().map(|l| l.phrase))
                    .chain(ph.grow.map(|g| g.cell))
                    .collect()
            })
        };
        for start in 0..self.phrases.len() {
            if state.get(start) != Some(&0) {
                continue;
            }
            let mut stack = vec![(start, names(start), 0usize)];
            if let Some(s) = state.get_mut(start) {
                *s = 1;
            }
            while let Some((p, below, next)) = stack.last_mut() {
                if let Some(&q) = below.get(*next) {
                    *next += 1;
                    match state.get(q).copied() {
                        Some(1) => return Err(format!("phrase {q} names itself")),
                        Some(0) => {
                            if let Some(s) = state.get_mut(q) {
                                *s = 1;
                            }
                            stack.push((q, names(q), 0));
                        }
                        _ => {}
                    }
                    continue;
                }
                let p = *p;
                let deep = below
                    .iter()
                    .filter_map(|q| state.get(*q).map(|s| s.saturating_sub(2) + 1))
                    .max()
                    .unwrap_or(0);
                if deep > MAX_DEPTH {
                    return Err(format!("phrase {p} lies {deep} phrases deep"));
                }
                if let Some(s) = state.get_mut(p) {
                    *s = 2 + deep;
                }
                stack.pop();
            }
        }
        Ok(())
    }
}

/// Ticks a note at song tick `t` sounds late under `swing` (the share of
/// an eighth an off-beat eighth is late): every point of a beat moved as
/// the off-beat eighth is, so a line's sixteenths swing with it.
pub fn swing_late(swing: f32, t: f64) -> f64 {
    if swing <= 0.0 {
        return 0.0;
    }
    let beat = f64::from(TICKS);
    let f = t.rem_euclid(beat) / beat;
    let s = 0.5 + f64::from(swing) / 2.0;
    let g = if f < 0.5 {
        f / 0.5 * s
    } else {
        s + (f - 0.5) / 0.5 * (1.0 - s)
    };
    (g - f) * beat
}
