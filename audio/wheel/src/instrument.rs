//! The instruments a song names: each one's name, its strokes (the
//! letters patterns write them with) and whether it plays the scale. What
//! a stroke sounds like lives in audio/band: wheels' modelled instruments,
//! and grammar's voices (FM, wavetables, guitar rigs, the drums that speak
//! every drum word), each named here with the voice it plays.

/// The words grammar's drums speak, in their order: a drum stroke of
/// [`Instrument::Drums`] is its place here. The rules write beats in these;
/// the screen says [`KIT_NAMES`].
pub const KIT_WORDS: [&str; 45] = [
    "k", "s", "h", "o", "b", "c", "rd", "cl", "sh", "cr", "ch", "t1", "t2", "t3", "boom", "g",
    "ak", "as", "ag", "ar", "timp", "war", "dha", "dhin", "na", "tin", "ta", "tun", "ge", "ke",
    "dhi", "ti", "te", "re", "dum", "tek", "ka", "sl", "bom", "tap", "rim", "dhe", "tak", "dung",
    "ket",
];

/// What each of [`KIT_WORDS`] is, in a word a player would say.
pub const KIT_NAMES: [&str; 45] = [
    "kick",
    "snare",
    "hat",
    "open hat",
    "brush",
    "cowbell",
    "ride",
    "clap",
    "shaker",
    "crash",
    "china",
    "high tom",
    "middle tom",
    "floor tom",
    "boom",
    "ghost snare",
    "break kick",
    "break snare",
    "break ghost",
    "break ride",
    "kettle drum",
    "war drum",
    "dha",
    "dhin",
    "na",
    "tin",
    "ta",
    "tun",
    "ge",
    "ke",
    "dhi",
    "ti",
    "te",
    "re",
    "doum",
    "tek",
    "ka",
    "darbuka slap",
    "bodhran",
    "bodhran tap",
    "bodhran rim",
    "dhe",
    "tak",
    "dung",
    "ket",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instrument {
    Conga,
    Bongo,
    Cowbell,
    Clave,
    Guiro,
    Tres,
    Bass,
    Tabla,
    Tanpura,
    Sitar,
    Gong,
    Kempul,
    Kenong,
    Kethuk,
    Saron,
    Bonang,
    Kendang,
    Gankogui,
    Axatse,
    Kagan,
    Kidi,
    Sogo,
    Atsimevu,
    Balafon,
    Kick,
    Clap,
    Hat,
    OpenHat,
    Acid,
    Stab,
    Sub,
    Tapan,
    Darbuka,
    Tambura,
    Gaida,
    Cajon,
    Palmas,
    Guitar,
    Surdo,
    Caixa,
    Tamborim,
    Agogo,
    Chocalho,
    Repinique,
    Marimba,
    Glass,
    Woodblock,
    TempleBell,
    Bowl,
    Mokugyo,
    Pad,
    Riff,
    Kit,
    Harpsichord,
    Organ,
    Choir,
    Reese,
    Lead,
    Flute,
    Timpani,
    Tremolo,
    Thall,
    LeadGuitar,
    Clean,
    BassGuitar,
    CourtHarpsichord,
    DarkPad,
    Horn,
    Epiano,
    Harmonica,
    RingSitar,
    DroneTanpura,
    SoftMarimba,
    Vibes,
    Bell,
    BrightSaron,
    BrightBonang,
    BigGong,
    Oud,
    SynthBass,
    Upright,
    Brass,
    Pluck,
    Kanun,
    ChurchOrgan,
    DarkChoir,
    Chant,
    Reed,
    Fiddle,
    Strings,
    Bansuri,
    Ney,
    WarmPad,
    GlassPad,
    SineSub,
    SubBass,
    AcidLine,
    Drums,
}

impl Instrument {
    /// Every instrument, in the order the UI cycles them.
    pub const ALL: [Instrument; 98] = [
        Instrument::Conga,
        Instrument::Bongo,
        Instrument::Cowbell,
        Instrument::Clave,
        Instrument::Guiro,
        Instrument::Tres,
        Instrument::Bass,
        Instrument::Tabla,
        Instrument::Tanpura,
        Instrument::Sitar,
        Instrument::Gong,
        Instrument::Kempul,
        Instrument::Kenong,
        Instrument::Kethuk,
        Instrument::Saron,
        Instrument::Bonang,
        Instrument::Kendang,
        Instrument::Gankogui,
        Instrument::Axatse,
        Instrument::Kagan,
        Instrument::Kidi,
        Instrument::Sogo,
        Instrument::Atsimevu,
        Instrument::Balafon,
        Instrument::Kick,
        Instrument::Clap,
        Instrument::Hat,
        Instrument::OpenHat,
        Instrument::Acid,
        Instrument::Stab,
        Instrument::Sub,
        Instrument::Tapan,
        Instrument::Darbuka,
        Instrument::Tambura,
        Instrument::Gaida,
        Instrument::Cajon,
        Instrument::Palmas,
        Instrument::Guitar,
        Instrument::Surdo,
        Instrument::Caixa,
        Instrument::Tamborim,
        Instrument::Agogo,
        Instrument::Chocalho,
        Instrument::Repinique,
        Instrument::Marimba,
        Instrument::Glass,
        Instrument::Woodblock,
        Instrument::TempleBell,
        Instrument::Bowl,
        Instrument::Mokugyo,
        Instrument::Pad,
        Instrument::Riff,
        Instrument::Kit,
        Instrument::Harpsichord,
        Instrument::Organ,
        Instrument::Choir,
        Instrument::Reese,
        Instrument::Lead,
        Instrument::Flute,
        Instrument::Timpani,
        Instrument::Tremolo,
        Instrument::Thall,
        Instrument::LeadGuitar,
        Instrument::Clean,
        Instrument::BassGuitar,
        Instrument::CourtHarpsichord,
        Instrument::DarkPad,
        Instrument::Horn,
        Instrument::Epiano,
        Instrument::Harmonica,
        Instrument::RingSitar,
        Instrument::DroneTanpura,
        Instrument::SoftMarimba,
        Instrument::Vibes,
        Instrument::Bell,
        Instrument::BrightSaron,
        Instrument::BrightBonang,
        Instrument::BigGong,
        Instrument::Oud,
        Instrument::SynthBass,
        Instrument::Upright,
        Instrument::Brass,
        Instrument::Pluck,
        Instrument::Kanun,
        Instrument::ChurchOrgan,
        Instrument::DarkChoir,
        Instrument::Chant,
        Instrument::Reed,
        Instrument::Fiddle,
        Instrument::Strings,
        Instrument::Bansuri,
        Instrument::Ney,
        Instrument::WarmPad,
        Instrument::GlassPad,
        Instrument::SineSub,
        Instrument::SubBass,
        Instrument::AcidLine,
        Instrument::Drums,
    ];

    pub fn name(self) -> &'static str {
        use Instrument::*;
        match self {
            Conga => "conga",
            Bongo => "bongo",
            Cowbell => "cowbell",
            Clave => "clave",
            Guiro => "guiro",
            Tres => "tres",
            Bass => "bass",
            Tabla => "tabla",
            Tanpura => "tanpura",
            Sitar => "sitar",
            Gong => "gong",
            Kempul => "kempul",
            Kenong => "kenong",
            Kethuk => "kethuk",
            Saron => "saron",
            Bonang => "bonang",
            Kendang => "kendang",
            Gankogui => "gankogui",
            Axatse => "axatse",
            Kagan => "kagan",
            Kidi => "kidi",
            Sogo => "sogo",
            Atsimevu => "atsimevu",
            Balafon => "balafon",
            Kick => "kick",
            Clap => "clap",
            Hat => "hat",
            OpenHat => "open hat",
            Acid => "acid",
            Stab => "stab",
            Sub => "sub",
            Tapan => "tapan",
            Darbuka => "darbuka",
            Tambura => "tambura",
            Gaida => "gaida",
            Cajon => "cajon",
            Palmas => "palmas",
            Guitar => "nylon guitar",
            Surdo => "surdo",
            Caixa => "caixa",
            Tamborim => "tamborim",
            Agogo => "agogo",
            Chocalho => "chocalho",
            Repinique => "repinique",
            Marimba => "marimba",
            Glass => "glass",
            Woodblock => "woodblock",
            TempleBell => "temple bell",
            Bowl => "bowl",
            Mokugyo => "mokugyo",
            Pad => "pad",
            Riff => "metal guitar",
            Kit => "drum kit",
            Harpsichord => "harpsichord",
            Organ => "organ",
            Choir => "choir",
            Reese => "reese bass",
            Lead => "synth lead",
            Flute => "flute",
            Timpani => "timpani",
            Tremolo => "rhythm guitar",
            Thall => "eight-string",
            LeadGuitar => "lead guitar",
            Clean => "clean guitar",
            BassGuitar => "bass guitar",
            CourtHarpsichord => "spinet",
            DarkPad => "dark pad",
            Horn => "horn",
            Epiano => "electric keys",
            Harmonica => "harmonica",
            RingSitar => "ringing sitar",
            DroneTanpura => "drone tanpura",
            SoftMarimba => "soft marimba",
            Vibes => "vibraphone",
            Bell => "bell",
            BrightSaron => "bright saron",
            BrightBonang => "bright bonang",
            BigGong => "big gong",
            Oud => "oud",
            SynthBass => "synth bass",
            Upright => "upright bass",
            Brass => "brass",
            Pluck => "pluck",
            Kanun => "kanun",
            ChurchOrgan => "church organ",
            DarkChoir => "dark choir",
            Chant => "chant",
            Reed => "reed",
            Fiddle => "fiddle",
            Strings => "strings",
            Bansuri => "bansuri",
            Ney => "ney",
            WarmPad => "warm pad",
            GlassPad => "glass pad",
            SineSub => "sine sub",
            SubBass => "sub bass",
            AcidLine => "acid line",
            Drums => "drums",
        }
    }

    /// The grammar voice it plays, by the name grammar's rules give it
    /// ("thall", "darkpad", "kit"), if it is one of grammar's.
    pub fn voice(self) -> Option<&'static str> {
        use Instrument::*;
        Some(match self {
            Tremolo => "guitar",
            Thall => "thall",
            LeadGuitar => "lead",
            Clean => "clean",
            BassGuitar => "bassgtr",
            CourtHarpsichord => "harpsichord",
            DarkPad => "darkpad",
            Horn => "horn",
            Epiano => "epiano",
            Harmonica => "harmonica",
            RingSitar => "sitar",
            DroneTanpura => "tanpura",
            SoftMarimba => "marimba",
            Vibes => "vibes",
            Bell => "bell",
            BrightSaron => "saron",
            BrightBonang => "bonang",
            BigGong => "gong",
            Oud => "oud",
            SynthBass => "bass",
            Upright => "upright",
            Brass => "brass",
            Pluck => "pluck",
            Kanun => "kanun",
            ChurchOrgan => "organ",
            DarkChoir => "choir",
            Chant => "chant",
            Reed => "reed",
            Fiddle => "fiddle",
            Strings => "strings",
            Bansuri => "bansuri",
            Ney => "ney",
            WarmPad => "pad",
            GlassPad => "glass",
            SineSub => "sub",
            SubBass => "subbass",
            AcidLine => "acid",
            Drums => "kit",
            _ => return None,
        })
    }

    /// The instrument that plays grammar voice `name`.
    pub fn of_voice(name: &str) -> Option<Instrument> {
        // Every kit speaks every drum word.
        if matches!(name, "tabla" | "darbuka" | "bodhran" | "kendhang") {
            return Some(Instrument::Drums);
        }
        Instrument::ALL
            .iter()
            .copied()
            .find(|i| i.voice() == Some(name))
    }

    /// How many strokes it has.
    pub fn stroke_count(self) -> usize {
        if self == Instrument::Drums {
            KIT_WORDS.len()
        } else {
            self.strokes().chars().count().max(1)
        }
    }

    /// Its strokes, one letter each, as patterns write them (uppercase = accented).
    pub fn strokes(self) -> &'static str {
        use Instrument::*;
        match self {
            Conga | Bongo => "osmht",
            Cowbell => "mb",
            Guiro => "ls",
            Tres | Bass | Saron | Bonang | Marimba | Glass | TempleBell | Bowl | Balafon
            | Harpsichord => "xm",
            Tabla => "ahtingke",
            Kendang => "dtkb",
            Gankogui | Agogo => "lh",
            Axatse => "xd",
            Kagan | Kidi => "op",
            Sogo => "opb",
            Atsimevu => "ospgk",
            Hat => "xo",
            Acid => "xa",
            Tapan => "bs",
            Darbuka => "dtk",
            Tambura => "xt",
            Cajon => "bst",
            Palmas => "fs",
            Guitar => "dugm",
            Surdo => "om",
            Caixa => "xg",
            Tamborim => "xm",
            Repinique => "os",
            Woodblock => "hl",
            Riff => "cotlmp",
            Kit => "ksghorcxt",
            Choir => "xo",
            _ => "x",
        }
    }

    /// The letter's stroke index, if this instrument has it.
    pub fn stroke_of(self, c: char) -> Option<u8> {
        let c = c.to_ascii_lowercase();
        if self == Instrument::Drums {
            let mut b = [0u8; 4];
            let w: &str = c.encode_utf8(&mut b);
            return KIT_WORDS.iter().position(|k| *k == w).map(|i| i as u8);
        }
        if c == 'x' {
            return Some(0);
        }
        self.strokes().chars().position(|s| s == c).map(|i| i as u8)
    }

    pub fn stroke_name(self, stroke: u8) -> char {
        self.strokes()
            .chars()
            .nth(usize::from(stroke))
            .unwrap_or('x')
    }

    /// Stroke `stroke` in a word a player would say ("snare", "open hat",
    /// "chug").
    pub fn stroke_word(self, stroke: u8) -> &'static str {
        use Instrument::*;
        if self == Drums {
            return KIT_NAMES.get(usize::from(stroke)).copied().unwrap_or("hit");
        }
        let c = self.stroke_name(stroke);
        match (self, c) {
            (Kit, 'k') => "kick",
            (Kit, 's') => "snare",
            (Kit, 'g') => "ghost",
            (Kit, 'h') | (Hat, 'x') => "hat",
            (Kit, 'o') | (Hat, 'o') => "open hat",
            (Kit, 'r') => "ride",
            (Kit, 'c') => "crash",
            (Kit, 'x') => "china",
            (Kit, 't') => "tom",
            (Riff, 'c') => "chug",
            (Riff, 'o') => "open chord",
            (Riff, 't') => "tremolo",
            (Riff, 'l') => "high note",
            (Riff, 'm') => "trem note",
            (Riff, 'p') => "squeal",
            (Guitar, 'd') => "strum down",
            (Guitar, 'u') => "strum up",
            (Guitar, 'g') => "tap",
            (Guitar, 'm') => "muted",
            (Tabla, 'a') => "dha",
            (Tabla, 'h') => "dhin",
            (Tabla, 't') => "ta",
            (Tabla, 'i') => "tin",
            (Tabla, 'n') => "na",
            (Tabla, 'g') => "ge",
            (Tabla, 'k') => "ke",
            (Tabla, 'e') => "te",
            (Conga | Bongo, 'o') => "open",
            (Conga | Bongo, 's') => "slap",
            (Conga | Bongo, 'm') => "muted",
            (Conga | Bongo, 'h') => "heel",
            (Conga | Bongo, 't') => "tip",
            (Cowbell, 'm') => "mouth",
            (Cowbell, 'b') => "body",
            (Guiro, 'l') => "long",
            (Guiro, 's') => "short",
            (Kendang, 'd') => "dhe",
            (Kendang, 't') => "tak",
            (Kendang, 'k') => "ket",
            (Kendang, 'b') => "bass",
            (Gankogui | Agogo, 'l') => "low bell",
            (Gankogui | Agogo, 'h') => "high bell",
            (Axatse, 'x') => "shake",
            (Axatse, 'd') => "down",
            (Kagan | Kidi | Sogo | Atsimevu | Surdo | Repinique, 'o') => "open",
            (Kagan | Kidi | Sogo, 'p') => "press",
            (Sogo, 'b') => "bounce",
            (Atsimevu, 's') => "slap",
            (Atsimevu, 'p') => "press",
            (Atsimevu, 'g') => "shell",
            (Atsimevu, 'k') => "rim",
            (Acid, 'a') => "accent",
            (Tapan, 'b') => "boom",
            (Tapan, 's') => "switch",
            (Darbuka, 'd') => "doum",
            (Darbuka, 't') => "tek",
            (Darbuka, 'k') => "ka",
            (Tambura, 't') => "drone",
            (Cajon, 'b') => "bass",
            (Cajon, 's') => "slap",
            (Cajon, 't') => "tip",
            (Palmas, 'f') => "loud clap",
            (Palmas, 's') => "soft clap",
            (Surdo, 'm') => "muted",
            (Caixa, 'g') => "ghost",
            (Tamborim, 'm') => "muted",
            (Repinique, 's') => "slap",
            (Woodblock, 'h') => "high",
            (Woodblock, 'l') => "low",
            (Choir, 'o') => "ooh",
            (Choir, 'x') => "aah",
            (_, 'm') => "muted",
            _ if self.pitched() => "note",
            _ => "hit",
        }
    }

    /// Whether it plays the piece's scale (its wheel carries a pitch ring).
    pub fn pitched(self) -> bool {
        use Instrument::*;
        matches!(
            self,
            Tres | Bass
                | Tanpura
                | Sitar
                | Kempul
                | Kenong
                | Saron
                | Bonang
                | Balafon
                | Acid
                | Stab
                | Sub
                | Tambura
                | Gaida
                | Guitar
                | Marimba
                | Glass
                | TempleBell
                | Bowl
                | Pad
                | Riff
                | Harpsichord
                | Organ
                | Choir
                | Reese
                | Lead
                | Flute
                | Timpani
        ) || (self.voice().is_some() && self != Drums)
    }

    /// It plays chords (from the harmony wheel) rather than single notes.
    pub fn chordal(self) -> bool {
        matches!(
            self,
            Instrument::Stab
                | Instrument::Guitar
                | Instrument::Pad
                | Instrument::Organ
                | Instrument::Choir
        )
    }
}
