//! The metal guitar chain: waveguide strings into an [`Amp`] and a [`Cab`],
//! with palm muting, tremolo picking, strummed chords, slides and vibrato,
//! and double-tracking: two takes of the part, each through its own rig,
//! the second a little late and a few cents off, panned apart. Two takes
//! that differ are what make a pair of guitars wide; the same take panned
//! twice sums to the middle.

use crate::amp::{Amp, Cab};
use crate::filter::OnePole;
use crate::noise::White;
use crate::string::KsString;

/// How a rig's amp and cab are set: [`Amp`]'s knobs and [`Cab`]'s mic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voicing {
    pub gain: f32,
    pub tight: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub presence: f32,
    pub mic: f32,
    /// How much of the cone's upper-mid peak the cab has, 1 all of it.
    pub cone: f32,
    pub level: f32,
}

impl Voicing {
    /// High-gain rhythm: tight below, a little scooped, the cab miked
    /// toward the cone's centre so the pick's bite comes through.
    pub const RHYTHM: Voicing = Voicing {
        gain: 0.2,
        tight: 0.6,
        bass: 2.0,
        mid: -2.0,
        treble: 1.5,
        presence: 2.5,
        mic: 0.6,
        cone: 1.0,
        level: 0.5,
    };
    /// Downtuned thall and doom: as much gain, less low end cut before the
    /// drive and more kept after it, so a low string still has weight.
    pub const HEAVY: Voicing = Voicing {
        gain: 0.1,
        tight: 0.1,
        bass: 6.0,
        mid: -3.0,
        treble: -1.0,
        presence: 1.0,
        mic: 0.4,
        cone: 1.0,
        level: 0.35,
    };
    /// A very low string, huge and tight: the lowest octave cut before the
    /// drive, or it clips first and smears every chug, and pushed at the
    /// mids so the drive grips the harmonics; the low end is the bass's
    /// and the kick's. Mids scooped after, bite up top.
    pub const LOW: Voicing = Voicing {
        gain: 0.3,
        tight: 0.32,
        bass: 6.0,
        mid: -6.5,
        treble: -2.0,
        presence: 2.0,
        mic: 0.3,
        cone: -0.6,
        level: 0.5,
    };
    /// A singing lead: mids forward, less tight.
    pub const LEAD: Voicing = Voicing {
        gain: 0.35,
        tight: 0.3,
        bass: 0.0,
        mid: 3.0,
        treble: 2.0,
        presence: 3.0,
        mic: 0.55,
        cone: 1.0,
        level: 0.5,
    };
}

/// An amp into a cab: what turns a string into a distorted guitar.
#[derive(Clone)]
pub struct Rig {
    amp: Amp,
    cab: Cab,
}

impl Rig {
    pub fn new(rate: f32, voicing: Voicing) -> Rig {
        let mut rig = Rig {
            amp: Amp::new(rate),
            cab: Cab::new(rate),
        };
        rig.voice(voicing);
        rig
    }

    /// Sets the knobs, keeping the filters' state (no click).
    pub fn voice(&mut self, v: Voicing) {
        let a = &mut self.amp;
        (a.gain, a.tight, a.bass, a.mid) = (v.gain, v.tight, v.bass, v.mid);
        (a.treble, a.presence, a.level) = (v.treble, v.presence, v.level);
        a.set();
        self.cab.mic = v.mic;
        self.cab.cone = v.cone;
        self.cab.set();
    }

    pub fn run(&mut self, x: f32) -> f32 {
        self.cab.run(self.amp.run(x))
    }
}

/// How a [`Guitar`] plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    /// 0 dull .. 1 bright: the string, how hard it is picked, and the
    /// pickup's tone (a low-pass from 400 Hz at 0 to 13 kHz at 1, in Hz,
    /// so a low note is as dark as a high one: a string's own loop filter
    /// darkens per pass, which leaves a low note's top ringing).
    pub bright: f32,
    /// Seconds an open note rings.
    pub ring: f32,
    /// Notes held shorter than this many seconds are palm-muted: darker,
    /// softer and much shorter.
    pub palm: f32,
    /// The amp and cab, or `None` for a clean (dry) guitar.
    pub voicing: Option<Voicing>,
    /// A second string an octave up at this level (0 for none).
    pub octave: f32,
    /// Double-tracking: the second take is this many cents off (0: one
    /// take, in the middle).
    pub double: f32,
    /// Seconds the second take lags the first (it varies a little per
    /// note, as a player's does).
    pub late: f32,
    /// How far apart the two takes are panned, 0 (together) .. 1 (hard
    /// left and right).
    pub width: f32,
    /// Seconds between the strings of a chord struck at once (down
    /// strokes go low string first).
    pub strum: f32,
    /// Tremolo picking: picks per second on a held note (0 for none).
    pub tremolo: f32,
    /// Vibrato rate (Hz) and depth (semitones), reached after half a
    /// second held.
    pub vibrato: (f32, f32),
    /// Seconds a legato note slides from the last (0: no slides).
    pub glide: f32,
    /// A new strike stops what the last left ringing (one fretting hand on
    /// a riff), instead of letting each note ring out its hold.
    pub choke: bool,
    pub gain: f32,
}

impl Patch {
    /// A doubled high-gain rhythm guitar.
    pub const RHYTHM: Patch = Patch {
        bright: 0.8,
        ring: 3.0,
        palm: 0.2,
        voicing: Some(Voicing::RHYTHM),
        octave: 0.0,
        double: 4.0,
        late: 0.007,
        width: 0.85,
        strum: 0.004,
        tremolo: 0.0,
        vibrato: (0.0, 0.0),
        glide: 0.0,
        choke: true,
        gain: 1.0,
    };
}

/// One string of one take.
#[derive(Clone)]
struct Slot {
    ks: KsString,
    take: usize,
    hz: f32,
    /// Where a slide is heading.
    target: f32,
    ring: f32,
    vel: f32,
    palm: bool,
    /// Samples until it is picked (a strum or the late take), if waiting.
    wait: Option<u32>,
    /// Samples until the fretting hand lets go.
    hold: u64,
    age: u64,
    /// Samples since it was struck, and the vibrato's phase.
    t: u32,
    vib: f32,
}

/// Samples between retunings for slides, vibrato and tremolo checks.
const RETUNE: u32 = 32;
/// Strings per take.
const STRINGS: usize = 8;

/// A guitar: a pool of strings, struck round robin, through one rig per
/// take. Allocates only in [`Guitar::new`].
#[derive(Clone)]
pub struct Guitar {
    rate: f32,
    patch: Patch,
    slots: Vec<Slot>,
    /// Each take's pickup tone.
    tone: [OnePole; 2],
    rigs: [Option<Rig>; 2],
    /// Samples each rig has had no input.
    quiet: [u32; 2],
    /// The patch's drive times this (heaviness).
    heavy: f32,
    clock: u64,
    /// Notes struck since the last sample (they strum).
    chord: u32,
    /// How late the second take is varies per note.
    jitter: White,
}

impl Guitar {
    /// A guitar that can sound down to `lowest` Hz.
    pub fn new(rate: f32, patch: Patch, lowest: f32, seed: u32) -> Guitar {
        let takes = if patch.double != 0.0 { 2 } else { 1 };
        let per = if patch.octave > 0.0 {
            STRINGS * 2
        } else {
            STRINGS
        };
        let slots = (0..takes * per)
            .map(|i| Slot {
                ks: KsString::new(
                    rate,
                    lowest,
                    110.0,
                    patch.ring,
                    patch.bright,
                    seed.wrapping_add(i as u32 * 7919),
                ),
                take: i / per,
                hz: 110.0,
                // No note yet: an unplayed string is at no pitch.
                target: 0.0,
                ring: patch.ring,
                vel: 0.0,
                palm: false,
                wait: None,
                hold: 0,
                age: 0,
                t: 0,
                vib: 0.0,
            })
            .collect();
        let mut g = Guitar {
            rate,
            patch,
            slots,
            tone: [OnePole::new(rate, 400.0 * 2f32.powf(5.0 * patch.bright.clamp(0.0, 1.0))); 2],
            rigs: [None, None],
            quiet: [0; 2],
            heavy: 1.0,
            clock: 0,
            chord: 0,
            jitter: White::new(seed ^ 0x6A17),
        };
        g.set_heavy(1.0);
        g
    }

    pub fn patch(&self) -> &Patch {
        &self.patch
    }

    /// Scales the amp's gain (0.2..3 times the patch's): heaviness.
    pub fn set_heavy(&mut self, scale: f32) {
        self.heavy = scale.clamp(0.2, 3.0);
        let Some(v) = self.patch.voicing else {
            return;
        };
        let rate = self.rate;
        let heavy = self.heavy;
        let takes = self.takes();
        for (take, rig) in self.rigs.iter_mut().enumerate().take(takes) {
            // The second take is a second amp, not a copy: a touch more
            // gain, the mic a little elsewhere.
            let v = Voicing {
                gain: (v.gain * heavy.sqrt() * (1.0 + 0.05 * take as f32)).clamp(0.0, 1.0),
                mic: (v.mic + 0.12 * take as f32).clamp(0.0, 1.0),
                ..v
            };
            match rig {
                Some(r) => r.voice(v),
                None => *rig = Some(Rig::new(rate, v)),
            }
        }
    }

    fn takes(&self) -> usize {
        if self.patch.double != 0.0 { 2 } else { 1 }
    }

    /// The string of `take` for a note at `hz`: the one already at that
    /// pitch (a string is re-picked, not doubled: a repeated chug stops
    /// the last), else a free one, else the oldest let go, else the oldest.
    fn strike(&mut self, take: usize, hz: f32, vel: f32, hold: u64, wait: u32) {
        self.clock += 1;
        let Some(i) = self
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.take == take)
            .min_by_key(|(_, s)| {
                let other = (s.target - hz).abs() > 0.01 * hz;
                (other, s.hold > 0 || s.wait.is_some(), s.age)
            })
            .map(|(i, _)| i)
        else {
            return;
        };
        let p = self.patch;
        let palm = (hold as f32) < p.palm * self.rate;
        let clock = self.clock;
        if let Some(s) = self.slots.get_mut(i) {
            s.hz = hz;
            s.target = hz;
            s.ring = if palm { 0.18 } else { p.ring };
            s.vel = vel;
            s.palm = palm;
            s.wait = Some(wait);
            s.hold = hold;
            s.age = clock;
            s.t = 0;
        }
    }

    /// A note at `hz`, `vel` 0..1, held `hold` samples (then the fretting
    /// hand lets go; short notes are palm-muted). Notes struck in the same
    /// sample strum. With `legato` and a glide, a note while the last is
    /// held slides there instead.
    pub fn note(&mut self, hz: f32, vel: f32, hold: u64, legato: bool) {
        let p = self.patch;
        if legato && p.glide > 0.0 {
            // Each take's latest held string slides, keeping its tuning.
            let mut slid = false;
            for take in 0..self.takes() {
                let to = if take == 0 {
                    hz
                } else {
                    hz * 2f32.powf(p.double / 1200.0)
                };
                if let Some(s) = self
                    .slots
                    .iter_mut()
                    .filter(|s| s.take == take && s.hold > 0)
                    .max_by_key(|s| s.age)
                {
                    s.target = to;
                    s.hold = hold;
                    slid = true;
                }
            }
            if slid {
                return;
            }
        }
        if p.choke && self.chord == 0 {
            for s in self
                .slots
                .iter_mut()
                .filter(|s| s.hold > 0 || s.wait.is_some())
            {
                s.hold = 1;
                s.wait = None;
            }
        }
        let strum = (self.chord as f32 * p.strum * self.rate) as u32;
        self.chord += 1;
        let late = (p.late * self.rate * (1.0 + 0.3 * self.jitter.sample())) as u32;
        for take in 0..self.takes() {
            let (hz, wait) = if take == 0 {
                (hz, strum)
            } else {
                (hz * 2f32.powf(p.double / 1200.0), strum + late)
            };
            self.strike(take, hz, vel, hold, wait);
            if p.octave > 0.0 {
                self.strike(take, hz * 2.0, vel * p.octave, hold, wait);
            }
        }
    }

    /// Every string stops at once: the hand lifting, a stop in a riff.
    pub fn choke(&mut self) {
        for s in &mut self.slots {
            s.hold = s.hold.min(1);
            s.wait = None;
        }
    }

    /// How loud the strings ring now.
    pub fn level(&self) -> f32 {
        self.slots.iter().map(|s| s.ks.level()).sum()
    }

    /// One stereo sample.
    pub fn run(&mut self) -> (f32, f32) {
        self.chord = 0;
        let p = self.patch;
        let slide = if p.glide > 0.0 {
            1.0 - (-(RETUNE as f32) / (p.glide * self.rate)).exp()
        } else {
            1.0
        };
        let tremolo = if p.tremolo > 0.0 {
            (self.rate / p.tremolo).max(1.0) as u32
        } else {
            0
        };
        let mut sum = [0.0f32; 2];
        for s in &mut self.slots {
            match s.wait {
                Some(0) => {
                    // A palm mute is darker and picked softer; a bright
                    // string is picked hard, a dull one round.
                    s.wait = None;
                    let bright = if s.palm { 0.6 * p.bright } else { p.bright };
                    s.ks.set_bright(bright);
                    s.ks.tune(s.hz, s.ring);
                    let vel = s.vel * if s.palm { 0.75 } else { 1.0 };
                    s.ks.pick(vel, 0.12, 0.3 + 0.65 * bright);
                }
                Some(n) => s.wait = Some(n - 1),
                None => {}
            }
            if s.wait.is_none() && s.hold == 1 {
                // The fretting hand lets go: the string is damped (and
                // stays damped: no retune after this restores the ring).
                s.hold = 0;
                s.ring = 0.06;
                s.ks.damp(s.ring);
            } else if s.wait.is_none() && s.hold > 0 {
                s.hold -= 1;
                s.t = s.t.saturating_add(1);
                if tremolo > 0 && !s.palm && s.t.is_multiple_of(tremolo) {
                    // Up strokes land a little softer than down strokes.
                    let up = (s.t / tremolo) % 2 == 1;
                    s.ks.pick(
                        s.vel * if up { 0.8 } else { 1.0 },
                        0.12,
                        0.3 + 0.65 * p.bright,
                    );
                }
                if s.t.is_multiple_of(RETUNE) && (p.vibrato.1 > 0.0 || s.target != s.hz) {
                    s.hz += (s.target - s.hz) * slide;
                    s.vib = (s.vib + p.vibrato.0 * RETUNE as f32 / self.rate).fract();
                    let ramp = ((s.t as f32 / self.rate - 0.35) / 0.5).clamp(0.0, 1.0);
                    let wobble = p.vibrato.1 * ramp * (std::f32::consts::TAU * s.vib).sin();
                    s.ks.tune(s.hz * 2f32.powf(wobble / 12.0), s.ring);
                }
            }
            // A string let go and rung out is skipped: no cost, and no
            // denormals ringing on in its loop.
            if s.wait.is_none() && s.hold == 0 && s.ks.level() < 1e-6 {
                continue;
            }
            if let Some(x) = sum.get_mut(s.take) {
                *x += s.ks.run(0.0);
            }
        }
        let [a, b] = sum;
        let [ta, tb] = &mut self.tone;
        let (a, b) = (ta.lp(a), tb.lp(b));
        let g = p.gain;
        // A take with no input for half a second has rung out: skipped, and
        // silent (what is left in its pickup's filter may never reach zero).
        let rest = (0.5 * self.rate) as u32;
        let through = |rig: &mut Option<Rig>, quiet: &mut u32, x: f32| {
            *quiet = if x.abs() > 1e-7 {
                0
            } else {
                quiet.saturating_add(1)
            };
            match rig {
                _ if *quiet > rest => 0.0,
                Some(r) => r.run(x * g),
                None => x * g,
            }
        };
        let [ra, rb] = &mut self.rigs;
        let [qa, qb] = &mut self.quiet;
        let a = through(ra, qa, a);
        if p.double == 0.0 {
            return (a, a);
        }
        let b = through(rb, qb, b);
        // Each take at full level on its own side, and less of it (none at
        // `width` 1) on the other.
        let far = 1.0 - p.width.clamp(0.0, 1.0);
        (a + far * b, far * a + b)
    }
}
