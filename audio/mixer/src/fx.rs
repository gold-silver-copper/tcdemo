//! What a track or a group of tracks may be put through on its way to
//! the master, every part of it off until it is asked for: a dip each
//! time another track plays ([`Duck`]), a chain of inserts before the
//! strip ([`Inserts`]), and a group's own fader, compressor and sends
//! ([`Group`]).

use dsp::{Biquad, Comp, Crusher, SR, coef, soft};

/// A number as asked for if it is one inside `lo..=hi`, else `or`.
fn within(x: f32, lo: f32, hi: f32, or: f32) -> f32 {
    if x.is_finite() { x.clamp(lo, hi) } else { or }
}

/// A dip in a track's gain each time another track starts a note: the
/// gain falls by `depth` within a couple of milliseconds (no click) and
/// comes back over `release` seconds (all but a twentieth of the way).
/// A kick ducking the bass and the pads is the usual one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duck {
    /// The track whose notes duck it.
    pub by: u64,
    /// How far the gain falls, 0..1: 0 not at all, 1 to silence.
    pub depth: f32,
    /// Seconds it takes to come back.
    pub release: f32,
    /// Only notes at least this loud duck it (0: every note).
    pub above: f32,
}

impl Duck {
    /// Ducked by every note of track `by`, by `depth`, back in `release`
    /// seconds.
    pub fn by(by: u64, depth: f32, release: f32) -> Duck {
        Duck {
            by,
            depth,
            release,
            above: 0.0,
        }
    }

    /// Ducked only by notes at least `loud` loud.
    pub fn above(self, loud: f32) -> Duck {
        Duck {
            above: loud,
            ..self
        }
    }
}

/// A duck as it plays: how deep it means to dip now, and how deep it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ducking {
    pub set: Duck,
    aim: f32,
    dip: f32,
    /// What the aim keeps of itself each frame, and how fast the dip
    /// follows it.
    fall: f32,
    follow: f32,
}

impl Ducking {
    pub fn new(set: Duck) -> Ducking {
        let set = Duck {
            depth: within(set.depth, 0.0, 1.0, 0.0),
            release: within(set.release, 0.005, 10.0, 0.15),
            above: within(set.above, 0.0, f32::MAX, 0.0),
            ..set
        };
        Ducking {
            set,
            aim: 0.0,
            dip: 0.0,
            // (All but a twentieth back over the release: e to the -3.)
            fall: (-3.0 / (set.release * SR)).exp(),
            follow: coef(SR, 0.002),
        }
    }

    /// Its trigger started a note `loud` loud (0: none).
    pub fn hit(&mut self, loud: f32) {
        if loud > 0.0 && loud >= self.set.above {
            self.aim = self.set.depth;
        }
    }

    /// The gain for the next frame.
    pub fn next(&mut self) -> f32 {
        self.dip += self.follow * (self.aim - self.dip);
        self.aim *= self.fall;
        // Back all but a millionth: back, so it costs nothing after.
        if self.aim < 1e-6 {
            self.aim = 0.0;
            if self.dip < 1e-6 {
                self.dip = 0.0;
            }
        }
        1.0 - self.dip
    }

    /// Back where it rests, as if it had not been hit.
    pub fn rest(&mut self) {
        (self.aim, self.dip) = (0.0, 0.0);
    }
}

/// What a track goes through before its strip, in this order: a low cut,
/// drive, a crusher and a high cut. All zero, the default, is nothing at
/// all: the track sounds exactly as without.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inserts {
    /// Below this many Hz it is cut (0: no cut).
    pub low_cut: f32,
    /// How hard it is driven into a soft clip, 0..1 (0: clean). A peak at
    /// half of full scale stays where it was: quieter sound comes up,
    /// louder is rounded off.
    pub drive: f32,
    /// The bits it is crushed to, 1..24 (0: not crushed), and the rate in
    /// Hz it is held at between samples (0: every sample).
    pub bits: f32,
    pub hold: f32,
    /// Above this many Hz it is cut (0: no cut).
    pub high_cut: f32,
}

/// The inserts as they play, both sides.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Chain {
    set: Inserts,
    /// The drive's gain into the clip, and what brings half of full scale
    /// back to half.
    push: f32,
    makeup: f32,
    low: [Biquad; 2],
    high: [Biquad; 2],
    crush: [Crusher; 2],
}

impl Default for Chain {
    fn default() -> Chain {
        Chain::new(Inserts::default())
    }
}

impl Chain {
    pub fn new(set: Inserts) -> Chain {
        let mut chain = Chain {
            set: Inserts::default(),
            push: 1.0,
            makeup: 1.0,
            low: [Biquad::identity(); 2],
            high: [Biquad::identity(); 2],
            crush: [Crusher::new(SR, 24.0, SR); 2],
        };
        chain.set(set);
        chain
    }

    /// Takes `set`, keeping what its filters hold, so nothing jumps.
    pub fn set(&mut self, set: Inserts) {
        let set = Inserts {
            low_cut: within(set.low_cut, 0.0, 20_000.0, 0.0),
            drive: within(set.drive, 0.0, 1.0, 0.0),
            bits: within(set.bits, 0.0, 24.0, 0.0),
            hold: within(set.hold, 0.0, SR, 0.0),
            high_cut: within(set.high_cut, 0.0, 20_000.0, 0.0),
        };
        if set.low_cut > 0.0 {
            let to = Biquad::highpass(SR, set.low_cut, std::f32::consts::FRAC_1_SQRT_2);
            self.low.iter_mut().for_each(|f| f.retune(to));
        }
        if set.high_cut > 0.0 {
            let to = Biquad::lowpass(SR, set.high_cut, std::f32::consts::FRAC_1_SQRT_2);
            self.high.iter_mut().for_each(|f| f.retune(to));
        }
        self.push = 1.0 + 8.0 * set.drive;
        self.makeup = 0.5 / soft(0.5 * self.push);
        for c in &mut self.crush {
            c.bits = set.bits.max(1.0);
            c.hold = if set.hold > 0.0 { set.hold } else { SR };
        }
        self.set = set;
    }

    /// Whether it does anything.
    pub fn on(&self) -> bool {
        self.set != Inserts::default()
    }

    pub fn run(&mut self, l: f32, r: f32) -> (f32, f32) {
        let s = self.set;
        let [ll, lr] = &mut self.low;
        let [hl, hr] = &mut self.high;
        let [cl, cr] = &mut self.crush;
        let (mut l, mut r) = (l, r);
        if s.low_cut > 0.0 {
            (l, r) = (ll.run(l), lr.run(r));
        }
        if s.drive > 0.0 {
            (l, r) = (
                soft(l * self.push) * self.makeup,
                soft(r * self.push) * self.makeup,
            );
        }
        if s.bits > 0.0 || s.hold > 0.0 {
            (l, r) = (cl.run(l), cr.run(r));
        }
        if s.high_cut > 0.0 {
            (l, r) = (hl.run(l), hr.run(r));
        }
        (l, r)
    }
}

/// A group's compressor, on the louder side of each frame: above
/// `threshold` (a linear peak) the level rises only one part in `ratio`,
/// reached over `attack` seconds and let go over `release`; then times
/// `makeup`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glue {
    pub threshold: f32,
    pub ratio: f32,
    pub attack: f32,
    pub release: f32,
    pub makeup: f32,
}

impl Default for Glue {
    /// Four to one from a quarter of full scale, quick to catch a hit and
    /// let go of it, no makeup.
    fn default() -> Glue {
        Glue {
            threshold: 0.25,
            ratio: 4.0,
            attack: 0.005,
            release: 0.12,
            makeup: 1.0,
        }
    }
}

/// A group of tracks summed before the master (drums, bass, the music):
/// its fader, its compressor if it has one, and its sends of its own to
/// the room and the echo, on top of what its tracks send themselves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Group {
    pub level: f32,
    pub glue: Option<Glue>,
    /// How much of it goes to the room and to the echo, 0..1.
    pub room: f32,
    pub echo: f32,
}

impl Default for Group {
    /// As its tracks sum: level 1, no compressor, no sends.
    fn default() -> Group {
        Group {
            level: 1.0,
            glue: None,
            room: 0.0,
            echo: 0.0,
        }
    }
}

/// A group as it plays: what its tracks sum to in a piece, its
/// compressor, and how loud it is lately.
pub(crate) struct Grouped {
    pub name: String,
    pub set: Group,
    pub comp: Option<(Comp, f32)>,
    pub sum: Vec<f32>,
    pub meter: f32,
}

impl Grouped {
    /// Group `name` as `set` says, for pieces of `frames` at most. It
    /// allocates.
    pub fn new(name: &str, set: Group, frames: usize) -> Grouped {
        let mut g = Grouped {
            name: name.to_string(),
            set: Group::default(),
            comp: None,
            sum: vec![0.0; frames * 2],
            meter: 0.0,
        };
        g.set(set);
        g
    }

    /// Takes `set`; a compressor it had keeps the level it follows.
    pub fn set(&mut self, set: Group) {
        let d = Glue::default();
        let glue = set.glue.map(|g| Glue {
            threshold: within(g.threshold, 1e-4, 4.0, d.threshold),
            ratio: within(g.ratio, 1.0, 100.0, d.ratio),
            attack: within(g.attack, 1e-4, 5.0, d.attack),
            release: within(g.release, 1e-3, 5.0, d.release),
            makeup: within(g.makeup, 0.0, 16.0, d.makeup),
        });
        self.set = Group {
            level: within(set.level, 0.0, 4.0, 1.0),
            glue,
            room: within(set.room, 0.0, 1.0, 0.0),
            echo: within(set.echo, 0.0, 1.0, 0.0),
        };
        self.comp = glue.map(|g| {
            let to = Comp::new(SR, g.threshold, g.ratio, g.attack, g.release);
            match self.comp {
                Some((mut c, _)) => {
                    c.retune(to);
                    (c, g.makeup)
                }
                None => (to, g.makeup),
            }
        });
    }

    /// Its compressor as if it had heard nothing.
    pub fn rest(&mut self) {
        self.comp = None;
        self.set(self.set);
    }
}
