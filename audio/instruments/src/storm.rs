//! The band's instruments, put together from `audio/dsp`: doubled
//! distorted guitars (dsp's guitar chain), a lead guitar, basses, a kit (dsp's kick, snare and cymbals,
//! plus a clap and timpani of field's own), harpsichord, music box, synth
//! leads and plucks, and cloud pads (dsp's organ, choir and pad). Each is
//! made once and allocates nothing while it plays.

use dsp::{
    Biquad, Choir, Cymbal, GuitarPatch, Harpsichord, Kick, KsString, Modal, Organ, Osc, Rig,
    Smoother, Snare, Svf, Voicing, Wave, White, equal_power, hz, soft,
};

use dsp::SR;

/// A note's exponential fall: `exp(-t * rate)`.
fn fall(t: f32, rate: f32) -> f32 {
    (-t * rate).exp()
}

/// Seconds for `exp(-t * rate)` to fall 60 dB.
fn sixty(rate: f32) -> f32 {
    6.91 / rate
}

// ---------------------------------------------------------------- guitar

/// The amp voicing for field's 10..50 drive scale; `mid` in dB.
fn voicing(gain: f32, mid: f32) -> Voicing {
    Voicing {
        gain: (gain / 50.0).clamp(0.15, 1.0),
        tight: 0.7,
        bass: 2.0,
        mid,
        treble: 2.0,
        presence: 3.0,
        mic: 0.5,
        cone: 1.0,
        level: 0.6,
    }
}

/// The strings of the guitars' power chord on `root` (MIDI), each its note,
/// how hard and the seconds it rings: palm-muted (`mute`) or left ringing;
/// with `pinch` the octave string squeals two octaves and a fifth above
/// the root instead.
pub fn chord(
    root: f32,
    fifth: bool,
    mute: bool,
    vel: f32,
    pinch: bool,
) -> [Option<(f32, f32, f32)>; 3] {
    let seconds = if mute { 0.1 } else { 3.5 };
    let vel = 0.5 + 0.5 * vel;
    let top = root + if pinch { 31.0 } else { 12.0 };
    let fifth = fifth.then_some(root + 7.0);
    [Some(root), fifth, Some(top)].map(|n| n.map(|n| (n, vel, seconds)))
}

/// The strings of a tremolo-picked `note` with its octave and `harmony` (a
/// fifth when `None`), as [`chord`] gives a chord's.
pub fn pick(note: f32, vel: f32, harmony: Option<f32>) -> [(f32, f32, f32); 3] {
    let vel = 0.35 + 0.4 * vel;
    [note, harmony.unwrap_or(note + 7.0), note + 12.0].map(|n| (n, vel, 0.5))
}

/// Two rhythm guitars, hard left and right, playing the same part: two
/// takes of audio/dsp's guitar chain.
pub struct Guitar {
    guitar: dsp::Guitar,
    pub level: f32,
}

impl Guitar {
    pub fn new(gain: f32, seed: u32) -> Guitar {
        let patch = GuitarPatch {
            bright: 0.85,
            voicing: Some(voicing(gain, -3.0)),
            double: 3.0,
            late: 0.006,
            width: 0.8,
            gain: 0.6,
            ..GuitarPatch::RHYTHM
        };
        Guitar {
            guitar: dsp::Guitar::new(SR, patch, 28.0, seed),
            level: 0.45,
        }
    }

    /// One string of both takes at `note` (MIDI), left to ring `seconds`.
    pub fn string(&mut self, note: f32, vel: f32, seconds: f32) {
        self.guitar
            .note(hz(note), vel, (seconds * SR) as u64, false);
    }

    /// A power chord on `root` (MIDI): palm-muted (`mute`), or left
    /// ringing; with `pinch`, the octave string squeals two octaves and a
    /// fifth above the root instead.
    pub fn chord(&mut self, root: f32, fifth: bool, mute: bool, vel: f32, pinch: bool) {
        for (note, vel, seconds) in chord(root, fifth, mute, vel, pinch).into_iter().flatten() {
            self.string(note, vel, seconds);
        }
    }

    /// A tremolo-picked note with its octave and `harmony` (MIDI; a fifth
    /// when `None`).
    pub fn pick(&mut self, note: f32, vel: f32, harmony: Option<f32>) {
        for (note, vel, seconds) in pick(note, vel, harmony) {
            self.string(note, vel, seconds);
        }
    }

    pub fn run(&mut self) -> (f32, f32) {
        let (l, r) = self.guitar.run();
        (l * self.level, r * self.level)
    }
}

/// A lead guitar in the middle: one string, more gain, long sustain.
pub struct LeadGuitar {
    string: KsString,
    rig: Rig,
    /// The note (MIDI), the bend still to come up (semitones) and the age.
    note: f32,
    bend: f32,
    age: u32,
    pub level: f32,
}

impl LeadGuitar {
    pub fn new(gain: f32, seed: u32) -> LeadGuitar {
        LeadGuitar {
            string: KsString::new(SR, 60.0, 330.0, 4.0, 0.9, seed),
            rig: Rig::new(SR, voicing(gain, 3.0)),
            note: 64.0,
            bend: 0.0,
            age: 0,
            level: 0.3,
        }
    }

    /// A note; a hard one is bent up into from a step below.
    pub fn note(&mut self, midi: f32, vel: f32) {
        self.note = midi;
        self.bend = if vel > 0.75 {
            -2.0
        } else if vel > 0.55 {
            -1.0
        } else {
            0.0
        };
        self.age = 0;
        self.string.tune(hz(midi + self.bend), 4.0);
        self.string.pick(0.4 + 0.5 * vel, 0.2, 0.8);
    }

    pub fn run(&mut self) -> f32 {
        // Every 32 samples: the bend rises, and held notes get vibrato.
        if self.age.is_multiple_of(32) {
            let t = self.age as f32 / SR;
            self.bend *= fall(32.0 / SR, 30.0);
            let vib =
                0.25 * (t * 5.5 * std::f32::consts::TAU).sin() * ((t - 0.25) * 3.0).clamp(0.0, 1.0);
            self.string.tune(hz(self.note + self.bend + vib), 4.0);
        }
        self.age = self.age.saturating_add(1);
        self.rig.run(self.string.run(0.0) * 0.5) * self.level
    }
}

// ---------------------------------------------------------------- bass

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BassKind {
    /// A picked bass doubling the guitars.
    Picked,
    /// An 808: a sine that drops into its note and rings.
    Sub,
    /// Two detuned saws through a low-pass, held.
    Reese,
    /// An organ's pedal: low sines, held.
    Pedal,
}

pub struct Bass {
    kind: BassKind,
    string: KsString,
    drive: Svf,
    osc: [Osc; 3],
    filter: Svf,
    freq: Smoother,
    note: f32,
    age: u32,
    amp: Smoother,
    target: f32,
    pub level: f32,
}

impl Bass {
    pub fn new(kind: BassKind, seed: u32) -> Bass {
        Bass {
            kind,
            string: KsString::new(SR, 25.0, 41.0, 1.5, 0.35, seed),
            drive: Svf::new(SR, 1400.0, 0.7),
            osc: [
                Osc::new(SR, Wave::Sine),
                Osc::new(SR, Wave::Saw),
                Osc::new(SR, Wave::Saw).at(0.37),
            ],
            filter: Svf::new(SR, 500.0, 1.1),
            freq: Smoother::new(SR, 0.012, 55.0),
            note: 33.0,
            age: 0,
            amp: Smoother::new(SR, 0.02, 0.0),
            target: 0.0,
            level: 0.4,
        }
    }

    /// A note (MIDI) at `vel`; `mute` makes a picked bass short.
    pub fn note(&mut self, midi: f32, vel: f32, mute: bool) {
        self.note = midi;
        self.age = 0;
        self.target = vel;
        if self.kind == BassKind::Picked {
            self.string.tune(hz(midi), if mute { 0.25 } else { 2.0 });
            self.string.pick(0.5 + 0.5 * vel, 0.2, 0.6);
        }
    }

    /// Lets go: held basses fade, a picked one is damped.
    pub fn release(&mut self) {
        self.target = 0.0;
        if self.kind == BassKind::Picked {
            self.string.tune(hz(self.note), 0.1);
        }
    }

    pub fn run(&mut self) -> f32 {
        let t = self.age as f32 / SR;
        self.age = self.age.saturating_add(1);
        let f = hz(self.note);
        let y = match self.kind {
            BassKind::Picked => {
                let x = self.string.run(0.0);
                self.drive.run(soft(x * 2.5)).low * 0.7
            }
            BassKind::Sub => {
                let glide = f * (1.0 + 1.2 * fall(t, 30.0));
                let a = self.amp.next(self.target) * fall(t, 0.9);
                soft(self.osc[0].next(glide) * 1.8) * a * 0.7
            }
            BassKind::Reese => {
                let a = self.amp.next(self.target);
                let fq = self.freq.next(f);
                let s = self.osc[1].next(fq * 0.997) + self.osc[2].next(fq * 1.006);
                let wob = 450.0 + 250.0 * (t * 1.7).sin();
                self.filter.set(SR, wob, 1.3);
                soft(self.filter.run(s * 0.6).low * 1.5) * a * 0.6 + self.osc[0].next(fq) * a * 0.4
            }
            BassKind::Pedal => {
                let a = self.amp.next(self.target);
                let fq = self.freq.next(f);
                self.filter.set(SR, 400.0, 0.7);
                let reed = self.filter.run(self.osc[1].next(fq * 2.0)).low;
                (self.osc[0].next(fq) + 0.3 * reed) * a * 0.6
            }
        };
        y * self.level
    }
}

// ---------------------------------------------------------------- drums

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Kick,
    Snare,
    Ghost,
    Clap,
    Hat,
    OpenHat,
    Ride,
    Crash,
    China,
    Tom(f32),
    Timpani(f32),
}

/// A clap or timpani stroke: what dsp has no voice for.
#[derive(Clone, Copy, Debug)]
struct Hand {
    on: bool,
    timpani: bool,
    age: u32,
    len: u32,
    vel: f32,
    freq: f32,
    body: [Osc; 2],
    band: Svf,
    noise: White,
}

impl Hand {
    fn run(&mut self) -> f32 {
        let t = self.age as f32 / SR;
        self.age += 1;
        if self.age >= self.len {
            self.on = false;
        }
        let n = self.noise.sample();
        if self.timpani {
            let f = self.freq * (1.0 + 0.05 * fall(t, 10.0));
            let [a, b] = &mut self.body;
            (a.next(f) * fall(t, 1.6)
                + b.next(f * 1.504) * fall(t, 2.5) * 0.4
                + self.band.run(n).band * fall(t, 60.0) * 0.3)
                * self.vel
        } else {
            let bursts = [0.0, 0.011, 0.022]
                .iter()
                .map(|s| if t >= *s { fall(t - s, 90.0) } else { 0.0 })
                .sum::<f32>()
                + fall(t, 9.0) * 0.4;
            self.band.run(n).band * bursts * self.vel * 1.4
        }
    }
}

/// A hit waiting for its moment (stutters land half a step late).
#[derive(Clone, Copy, Debug)]
struct Queued {
    hit: Hit,
    vel: f32,
    pitch: f32,
    wait: u32,
}

const QUEUE: usize = 32;

/// The kit: dsp's kick, snare and cymbals (a few of each, taken in turn),
/// toms from kicks tuned up, field's own clap and timpani; each drum sits
/// where it would on a stage.
pub struct Kit {
    kicks: [Kick; 3],
    toms: [Kick; 3],
    snares: [Snare; 3],
    hats: [Cymbal; 2],
    rides: [Cymbal; 2],
    crashes: [Cymbal; 3],
    hands: [Hand; 4],
    turn: [usize; 7],
    queue: [Option<Queued>; QUEUE],
    pub level: f32,
    /// The kick's tuning (1 is 50 Hz).
    pub kick_pitch: f32,
    /// A higher snare and a shorter china ([`Kit::tight`]).
    tight: bool,
    /// How hard the kick is sounding now (fast up, slow down), for ducking.
    pub kick_env: f32,
}

impl Kit {
    pub fn new(seed: u32) -> Kit {
        let s = |i: u32| seed ^ (i * 7919 + 1);
        Kit {
            kicks: std::array::from_fn(|i| Kick::new(SR, s(i as u32))),
            toms: std::array::from_fn(|i| {
                let mut k = Kick::new(SR, s(10 + i as u32));
                k.punch = 0.3;
                k.decay = 0.9;
                k.click = 0.2;
                k
            }),
            snares: std::array::from_fn(|i| Snare::new(SR, s(20 + i as u32))),
            hats: std::array::from_fn(|i| Cymbal::hat(SR, s(30 + i as u32))),
            rides: std::array::from_fn(|i| Cymbal::ride(SR, s(40 + i as u32))),
            crashes: std::array::from_fn(|i| Cymbal::crash(SR, s(50 + i as u32))),
            hands: std::array::from_fn(|i| Hand {
                on: false,
                timpani: false,
                age: 0,
                len: 1,
                vel: 0.0,
                freq: 60.0,
                body: [Osc::new(SR, Wave::Sine); 2],
                band: Svf::new(SR, 1300.0, 1.0),
                noise: White::new(s(60 + i as u32)),
            }),
            turn: [0; 7],
            queue: [None; QUEUE],
            level: 0.8,
            kick_pitch: 1.0,
            tight: false,
            kick_env: 0.0,
        }
    }

    /// A kit for a low, dry mix: the kick's beater and drive up so it cuts
    /// through guitars, its tail short so it stops when they stop; a
    /// higher, shorter snare.
    pub fn tight(seed: u32) -> Kit {
        let mut kit = Kit::new(seed);
        for k in &mut kit.kicks {
            k.click = 1.0;
            k.punch = 0.85;
            k.decay = 0.22;
            k.drive = 0.6;
        }
        for s in &mut kit.snares {
            s.snap = 1.0;
            s.decay = 0.16;
        }
        kit.tight = true;
        kit
    }

    /// Plays `hit` at `vel` after `wait` samples, pitched by `pitch`.
    pub fn hit(&mut self, hit: Hit, vel: f32, wait: u32, pitch: f32) {
        if wait == 0 {
            self.strike(hit, vel, pitch);
        } else if let Some(slot) = self.queue.iter_mut().find(|q| q.is_none()) {
            *slot = Some(Queued {
                hit,
                vel,
                pitch,
                wait,
            });
        }
    }

    fn next(&mut self, which: usize, n: usize) -> usize {
        let Some(t) = self.turn.get_mut(which) else {
            return 0;
        };
        *t = (*t + 1) % n.max(1);
        *t
    }

    fn strike(&mut self, hit: Hit, vel: f32, pitch: f32) {
        match hit {
            Hit::Kick => {
                let i = self.next(0, 3);
                let tune = 50.0 * pitch * self.kick_pitch;
                if let Some(k) = self.kicks.get_mut(i) {
                    k.tune = tune;
                    k.hit(vel);
                }
            }
            Hit::Tom(f) => {
                let i = self.next(1, 3);
                if let Some(k) = self.toms.get_mut(i) {
                    k.tune = f * pitch;
                    k.hit(vel);
                }
            }
            Hit::Snare | Hit::Ghost => {
                let i = self.next(2, 3);
                if let Some(s) = self.snares.get_mut(i) {
                    s.tune = if self.tight { 215.0 } else { 190.0 } * pitch;
                    s.hit(if hit == Hit::Ghost { vel * 0.5 } else { vel });
                }
            }
            Hit::Hat | Hit::OpenHat => {
                // A closed hat chokes the open one.
                if hit == Hit::Hat {
                    for h in self.hats.iter_mut().filter(|h| h.open) {
                        h.choke();
                    }
                }
                let i = self.next(3, 2);
                if let Some(h) = self.hats.get_mut(i) {
                    h.open = hit == Hit::OpenHat;
                    h.hit(vel);
                }
            }
            Hit::Ride => {
                let i = self.next(4, 2);
                if let Some(c) = self.rides.get_mut(i) {
                    c.hit(vel);
                }
            }
            Hit::Crash | Hit::China => {
                let i = self.next(5, 3);
                if let Some(c) = self.crashes.get_mut(i) {
                    c.ring = match (hit, self.tight) {
                        (Hit::China, true) => 0.35,
                        (Hit::China, false) => 1.0,
                        _ => 2.2,
                    };
                    c.hit(vel);
                }
            }
            Hit::Clap | Hit::Timpani(_) => {
                let i = self.next(6, 4);
                if let Some(h) = self.hands.get_mut(i) {
                    let timpani = matches!(hit, Hit::Timpani(_));
                    h.on = true;
                    h.timpani = timpani;
                    h.age = 0;
                    h.vel = vel;
                    if let Hit::Timpani(f) = hit {
                        h.freq = f * pitch;
                        h.band = Svf::new(SR, 500.0, 0.8);
                        h.len = (sixty(1.6) * SR) as u32;
                    } else {
                        h.band = Svf::new(SR, 1300.0, 1.0);
                        h.len = (sixty(9.0) * SR) as u32;
                    }
                }
            }
        }
    }

    pub fn run(&mut self) -> (f32, f32) {
        let mut due = [None; QUEUE];
        for (q, d) in self.queue.iter_mut().zip(due.iter_mut()) {
            if let Some(item) = q {
                if item.wait <= 1 {
                    *d = q.take();
                } else {
                    item.wait -= 1;
                }
            }
        }
        for q in due.into_iter().flatten() {
            self.strike(q.hit, q.vel, q.pitch);
        }
        let (mut l, mut r) = (0.0, 0.0);
        let mut put = |y: f32, pan: f32| {
            let (gl, gr) = equal_power(pan);
            l += y * gl;
            r += y * gr;
        };
        let kick: f32 = self.kicks.iter_mut().map(Kick::run).sum();
        let k = kick.abs();
        self.kick_env = if k > self.kick_env {
            k
        } else {
            self.kick_env * 0.9997
        };
        put(kick, 0.0);
        for (i, t) in self.toms.iter_mut().enumerate() {
            put(t.run(), 0.4 - 0.4 * i as f32);
        }
        put(self.snares.iter_mut().map(Snare::run).sum(), -0.05);
        put(
            self.hats.iter_mut().map(Cymbal::run).sum::<f32>() * 0.6,
            0.35,
        );
        put(
            self.rides.iter_mut().map(Cymbal::run).sum::<f32>() * 0.6,
            -0.45,
        );
        for (i, c) in self.crashes.iter_mut().enumerate() {
            put(c.run() * 0.6, if i % 2 == 0 { 0.5 } else { -0.55 });
        }
        for h in self.hands.iter_mut().filter(|h| h.on) {
            let y = h.run();
            put(y, if h.timpani { -0.2 } else { 0.05 });
        }
        (l * self.level, r * self.level)
    }
}

// ---------------------------------------------------------------- keys

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    Harpsichord,
    MusicBox,
    /// A saw pluck through a closing filter (dark synth).
    Pluck,
    /// A mono square lead with glide and vibrato.
    Square,
    /// A mono saw lead.
    Saw,
    /// A clean guitar.
    Clean,
    /// The distorted lead guitar.
    Guitar,
    /// A breathy synth flute (dungeon synth): sine and a little second
    /// harmonic, slow to speak.
    Flute,
}

struct Note {
    on: bool,
    wait: u32,
    age: u32,
    len: u32,
    vel: f32,
    freq: f32,
    gl: f32,
    gr: f32,
    harp: Harpsichord,
    string: KsString,
    bell: Modal<3>,
    osc: Osc,
    filter: Svf,
}

/// Polyphonic plucked and struck keys: dsp's harpsichord, a music box, a
/// synth pluck, a clean guitar.
pub struct Poly {
    kind: Keys,
    notes: Vec<Note>,
    body: [Biquad; 2],
    pub level: f32,
}

impl Poly {
    pub fn new(kind: Keys, seed: u32) -> Poly {
        let body = match kind {
            Keys::Clean => Biquad::highpass(SR, 120.0, 0.7),
            _ => Biquad::identity(),
        };
        Poly {
            kind,
            notes: (0..12)
                .map(|i| Note {
                    on: false,
                    wait: 0,
                    age: 0,
                    len: 1,
                    vel: 0.0,
                    freq: 220.0,
                    gl: 0.7,
                    gr: 0.7,
                    harp: Harpsichord::new(SR, seed ^ (i * 31 + 7)),
                    string: KsString::new(SR, 50.0, 220.0, 1.5, 0.75, seed ^ (i * 37 + 11)),
                    bell: Modal::new(SR, [(1000.0, 0.1, 0.0); 3]),
                    osc: Osc::new(SR, Wave::Saw),
                    filter: Svf::new(SR, 3000.0, 1.0),
                })
                .collect(),
            body: [body; 2],
            level: 0.3,
        }
    }

    pub fn note(&mut self, midi: f32, vel: f32, pan: f32, wait: u32) {
        let kind = self.kind;
        let i = self.notes.iter().position(|n| !n.on).or_else(|| {
            self.notes
                .iter()
                .enumerate()
                .max_by_key(|(_, n)| n.age)
                .map(|(i, _)| i)
        });
        let Some(n) = i.and_then(|i| self.notes.get_mut(i)) else {
            return;
        };
        let f = hz(midi);
        n.on = true;
        n.wait = wait;
        n.age = 0;
        n.vel = vel;
        n.freq = f;
        (n.gl, n.gr) = equal_power(pan);
        let seconds = match kind {
            Keys::Harpsichord => {
                n.harp.note_on(midi, vel);
                // Ring long, then the damper.
                3.0
            }
            Keys::Clean => {
                n.string.tune(f, 3.0);
                n.string.pick(0.5 + 0.4 * vel, 0.25, 0.5);
                3.2
            }
            Keys::MusicBox => {
                n.bell = Modal::new(
                    SR,
                    [(f, 2.2, 1.0), (f * 2.756, 0.9, 0.4), (f * 5.404, 0.35, 0.2)],
                );
                2.4
            }
            _ => {
                n.osc = Osc::new(SR, Wave::Saw);
                n.filter = Svf::new(SR, 3000.0, 2.0);
                sixty(4.0)
            }
        };
        n.len = (seconds * SR) as u32;
    }

    pub fn run(&mut self) -> (f32, f32) {
        let (mut l, mut r) = (0.0, 0.0);
        let kind = self.kind;
        for n in self.notes.iter_mut().filter(|n| n.on) {
            if n.wait > 0 {
                n.wait -= 1;
                continue;
            }
            let t = n.age as f32 / SR;
            let y = match kind {
                Keys::Harpsichord => {
                    if n.age + 1 == n.len {
                        n.harp.note_off();
                    }
                    n.harp.run()
                }
                Keys::Clean => n.string.run(0.0),
                Keys::MusicBox => n.bell.run(if n.age == 0 { n.vel } else { 0.0 }),
                _ => {
                    let cut = 300.0 + 3500.0 * n.vel * fall(t, 9.0);
                    n.filter.set(SR, cut, 2.0);
                    n.filter.run(n.osc.next(n.freq)).low * fall(t, 4.0) * n.vel
                }
            };
            n.age += 1;
            // A harpsichord note ends when its damper has done its work.
            let over = if kind == Keys::Harpsichord {
                n.age > n.len && n.harp.done()
            } else {
                n.age >= n.len
            };
            if over {
                n.on = false;
            }
            l += y * n.gl;
            r += y * n.gr;
        }
        let [bl, br] = &mut self.body;
        (bl.run(l) * self.level, br.run(r) * self.level)
    }
}

/// A monophonic synth lead: square or saw with a sub, glide, delayed
/// vibrato and a filter that opens on each note.
pub struct Mono {
    flute: bool,
    osc: Osc,
    sub: Osc,
    filter: Svf,
    freq: Smoother,
    glide_to: f32,
    amp: Smoother,
    target: f32,
    age: u32,
    hold: u32,
    vel: f32,
    pub level: f32,
}

impl Mono {
    pub fn new(kind: Keys) -> Mono {
        let flute = kind == Keys::Flute;
        let wave = match kind {
            Keys::Saw => Wave::Saw,
            Keys::Flute => Wave::Sine,
            _ => Wave::Pulse(0.35),
        };
        Mono {
            flute,
            osc: Osc::new(SR, wave),
            sub: Osc::new(SR, Wave::Square),
            filter: Svf::new(SR, 2000.0, 1.0),
            freq: Smoother::new(SR, 0.025, 440.0),
            glide_to: 440.0,
            amp: Smoother::new(SR, if flute { 0.05 } else { 0.006 }, 0.0),
            target: 0.0,
            age: 0,
            hold: 0,
            vel: 0.0,
            level: if flute { 0.3 } else { 0.16 },
        }
    }

    /// A note held for `seconds`.
    pub fn note(&mut self, midi: f32, vel: f32, seconds: f32) {
        if self.target == 0.0 {
            self.freq.set(hz(midi));
        }
        self.glide_to = hz(midi);
        self.target = 1.0;
        self.vel = vel;
        self.age = 0;
        self.hold = (seconds * SR) as u32;
    }

    pub fn run(&mut self) -> f32 {
        let t = self.age as f32 / SR;
        self.age = self.age.saturating_add(1);
        if self.age > self.hold {
            self.target = 0.0;
        }
        let vib =
            1.0 + 0.006 * (t * 5.5 * std::f32::consts::TAU).sin() * (t * 3.0 - 0.4).clamp(0.0, 1.0);
        let f = self.freq.next(self.glide_to) * vib;
        let a = self.amp.next(self.target);
        if self.flute {
            // A touch of the octave above, for breath.
            let x = self.osc.next(f) + 0.04 * self.sub.next(f * 2.0);
            return soft(x * 1.2) * a * self.level;
        }
        let x = self.osc.next(f) + 0.4 * self.sub.next(f * 0.5);
        let cut = 500.0 + 4000.0 * self.vel * (0.35 + 0.65 * fall(t, 6.0));
        self.filter.set(SR, cut, 1.2);
        self.filter.run(x).low * a * self.level
    }
}

// ---------------------------------------------------------------- pads

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKind {
    Organ,
    Choir,
    Dark,
    /// A dark pad forward enough to be the whole of an atmosphere.
    Air,
}

enum Voice {
    Organ(Organ),
    Choir(Box<Choir<4>>),
    Dark(dsp::Pad, f32),
}

/// A cloud's sustained voice: dsp's organ, choir or pad on one chord tone,
/// swelling with its cloud.
pub struct Pad {
    voice: Voice,
    sounding: f32,
    amp: Smoother,
    pub note: f32,
    pub level: f32,
    pub pan: f32,
}

impl Pad {
    pub fn new(kind: PadKind, seed: u32) -> Pad {
        let voice = match kind {
            PadKind::Organ => Voice::Organ(Organ::new(SR, seed)),
            PadKind::Choir => {
                let mut c = Choir::new(SR, seed);
                c.vowel = (seed % 5) as f32 * 0.6;
                Voice::Choir(Box::new(c))
            }
            PadKind::Dark => {
                let mut p = dsp::Pad::new(SR);
                p.bright = 0.25;
                Voice::Dark(p, 0.6)
            }
            PadKind::Air => {
                let mut p = dsp::Pad::new(SR);
                p.bright = 0.34;
                Voice::Dark(p, 3.0)
            }
        };
        Pad {
            voice,
            sounding: 0.0,
            amp: Smoother::new(SR, 0.5, 0.0),
            note: 57.0,
            level: 0.0,
            pan: 0.0,
        }
    }

    pub fn run(&mut self) -> (f32, f32) {
        let a = self.amp.next(self.level);
        let quiet = a < 1e-4 && self.level == 0.0;
        // A new chord tone, or waking up: sound the note.
        if !quiet && self.note != self.sounding {
            self.sounding = self.note;
            match &mut self.voice {
                Voice::Organ(o) => o.note_on(self.note),
                Voice::Choir(c) => c.note_on(self.note),
                Voice::Dark(p, _) => p.note_on(self.note),
            }
        }
        if quiet {
            if self.sounding != 0.0 {
                self.sounding = 0.0;
                match &mut self.voice {
                    Voice::Organ(o) => o.note_off(),
                    Voice::Choir(c) => c.note_off(),
                    Voice::Dark(p, _) => p.note_off(),
                }
            }
            return (0.0, 0.0);
        }
        let y = match &mut self.voice {
            Voice::Organ(o) => o.run() * 0.25,
            Voice::Choir(c) => c.run() * 0.5,
            Voice::Dark(p, gain) => p.run() * *gain,
        };
        let (gl, gr) = equal_power(self.pan);
        (y * a * gl, y * a * gr)
    }
}
