//! Drums: "each is hit, then run until done".

use super::*;
use crate::*;

/// Any of the drums, so one test can ask all of them the same things.
#[derive(Clone)]
enum Drum {
    Kick(Kick),
    Snare(Snare),
    Cymbal(Cymbal),
}

impl Drum {
    fn all(rate: f32, seed: u32) -> [(&'static str, Drum); 5] {
        [
            ("kick", Drum::Kick(Kick::new(rate, seed))),
            ("snare", Drum::Snare(Snare::new(rate, seed))),
            ("hat", Drum::Cymbal(Cymbal::hat(rate, seed))),
            ("crash", Drum::Cymbal(Cymbal::crash(rate, seed))),
            ("ride", Drum::Cymbal(Cymbal::ride(rate, seed))),
        ]
    }

    fn hit(&mut self, vel: f32) {
        match self {
            Drum::Kick(d) => d.hit(vel),
            Drum::Snare(d) => d.hit(vel),
            Drum::Cymbal(d) => d.hit(vel),
        }
    }

    fn done(&self) -> bool {
        match self {
            Drum::Kick(d) => d.done(),
            Drum::Snare(d) => d.done(),
            Drum::Cymbal(d) => d.done(),
        }
    }

    fn run(&mut self) -> f32 {
        match self {
            Drum::Kick(d) => d.run(),
            Drum::Snare(d) => d.run(),
            Drum::Cymbal(d) => d.run(),
        }
    }

    /// Runs it until it says it is done; the samples it made.
    fn ring(&mut self) -> Vec<f32> {
        let mut x = Vec::new();
        while !self.done() {
            x.push(self.run());
            assert!(x.len() < 2_000_000, "it never ends");
        }
        x
    }

    fn play(&mut self, vel: f32) -> Vec<f32> {
        self.hit(vel);
        self.ring()
    }
}

#[test]
fn every_drum_is_silent_until_hit_sounds_then_ends() {
    for (name, mut drum) in Drum::all(RATE, 3) {
        // (A crash rings for seconds; a short one will do here.)
        if let Drum::Cymbal(cymbal) = &mut drum {
            cymbal.ring = cymbal.ring.min(0.3);
        }
        assert!(drum.done(), "{name} starts done");
        assert!(take(100, || drum.run()).iter().all(|v| *v == 0.0));
        let x = drum.play(1.0);
        assert_finite(&x);
        assert!(
            peak(&x) > 0.2 && peak(&x) < 2.5,
            "{name} peaks at {}",
            peak(&x)
        );
        assert!(
            take(100, || drum.run()).iter().all(|v| *v == 0.0),
            "{name} is silent once done"
        );
        // The same seed is the same drum, another seed another (but the
        // same length); a velocity out of range is the nearest in range.
        let mut same = drum.clone();
        let again = drum.play(1.0);
        assert_eq!(again, same.play(1.0));
        assert_eq!(drum.play(7.0).len(), again.len());
        // A softer hit is quieter, and no hit at all is silence.
        let soft = drum.play(0.3);
        assert!(
            rms(&soft) < 0.6 * rms(&again[..soft.len().min(again.len())]),
            "{name} hit softly"
        );
        assert!(drum.play(0.0).iter().all(|v| *v == 0.0));
        assert!(drum.play(-1.0).iter().all(|v| *v == 0.0));
        // Hit again while it rings, it starts again from the new hit.
        drum.hit(0.8);
        take(200, || drum.run());
        drum.hit(0.8);
        assert!(!drum.done());
        let rehit = drum.ring();
        assert_finite(&rehit);
        assert!(peak(&rehit) > 0.1);
    }
    for ((name, mut a), (_, mut b)) in Drum::all(RATE, 3).into_iter().zip(Drum::all(RATE, 4)) {
        let (a, b) = (a.play(1.0), b.play(1.0));
        assert!(a != b && a.len() == b.len(), "{name} with another seed");
    }
}

/// The README's first promise, for drums: as long at any rate.
#[test]
fn every_drum_lasts_as_long_at_every_rate() {
    for i in 0..5 {
        let seconds: Vec<f32> = RATES
            .iter()
            .map(|rate| {
                let (_, mut drum) = Drum::all(*rate, 3).into_iter().nth(i).unwrap();
                // (A tenth of a crash's ring is as good a measure as all of it.)
                if let Drum::Cymbal(cymbal) = &mut drum {
                    cymbal.ring = cymbal.ring.min(0.3);
                }
                drum.play(1.0).len() as f32 / rate
            })
            .collect();
        assert_near(seconds[0], seconds[1], 1.02);
        assert_near(seconds[2], seconds[1], 1.02);
    }
}

#[test]
fn a_kick_drops_to_its_note_and_rings_for_its_decay() {
    let mut rand = Rand::new(19);
    for round in 0..12 {
        let mut kick = Kick::new(RATE, round);
        kick.tune = rand.in_(60.0, 200.0);
        kick.decay = rand.in_(0.5, 0.8);
        // Knobs past their range are the nearest in range.
        kick.punch = rand.in_(-0.5, 1.5);
        kick.click = rand.in_(-0.5, 1.5);
        kick.drive = rand.in_(-0.5, 1.5);
        let vel = rand.in_(0.3, 1.0);
        kick.hit(vel);
        let mut x = Vec::new();
        while !kick.done() {
            x.push(kick.run());
        }
        assert_finite(&x);
        // Its level follows the velocity (the drive never adds much over).
        assert!(
            peak(&x) > 0.5 * vel && peak(&x) < 1.3 * vel,
            "vel {vel} peaked at {}",
            peak(&x)
        );
        // 60 dB down after `decay`: silent (-80 dB) a third of that later.
        assert_near(x.len() as f32 / RATE, kick.decay * 4.0 / 3.0, 1.05);
        // The punch is over in a tenth of a second: the body is at `tune`.
        let body = &x[7200..16_800];
        let found = loudest(body, RATE, kick.tune * 0.75, kick.tune * 1.35);
        assert!(
            (found - kick.tune).abs() < 0.06 * kick.tune,
            "tuned to {} it sounds at {found}",
            kick.tune
        );
    }
    // A harder hit starts higher above the note: more of its start is up
    // there.
    let punch = |vel: f32, punch: f32| {
        let mut kick = Kick::new(RATE, 1);
        (kick.tune, kick.click, kick.punch) = (50.0, 0.0, punch);
        kick.hit(vel);
        let x = take(1200, || kick.run());
        let mut hp = Biquad::highpass(RATE, 200.0, 0.7);
        rms(&x.iter().map(|v| hp.run(*v)).collect::<Vec<_>>()) / rms(&x)
    };
    assert!(punch(1.0, 0.7) > 1.1 * punch(0.2, 0.7));
    assert!(punch(1.0, 1.0) > 2.0 * punch(1.0, 0.0));
}

#[test]
fn a_snare_has_a_head_and_wires() {
    // Softer hits are shorter, not just quieter: the wires die sooner.
    let lasts = |vel: f32| {
        let mut snare = Snare::new(RATE, 2);
        snare.decay = 1.0;
        snare.hit(vel);
        let mut n = 0;
        while !snare.done() {
            snare.run();
            n += 1;
        }
        n as f32 / RATE
    };
    assert_near(lasts(1.0), 4.0 / 3.0, 1.05);
    assert!(lasts(0.2) < 0.7 * lasts(1.0));
    // More snap is more wires against the head: more of it up high.
    let top = |snap: f32, tune: f32| {
        let mut snare = Snare::new(RATE, 2);
        (snare.snap, snare.tune) = (snap, tune);
        snare.hit(1.0);
        let x = take(4800, || snare.run());
        let mut hp = Biquad::highpass(RATE, 3000.0, 0.7);
        (
            rms(&x.iter().map(|v| hp.run(*v)).collect::<Vec<_>>()) / rms(&x),
            x,
        )
    };
    assert!(top(1.0, 190.0).0 > 1.5 * top(0.0, 190.0).0);
    assert_eq!(top(5.0, 190.0).1, top(1.0, 190.0).1);
    assert_eq!(top(-5.0, 190.0).1, top(0.0, 190.0).1);
    // The head sounds at its tuning once the stick's bend has let go.
    for tune in [160.0, 240.0] {
        let x = top(0.0, tune).1;
        let found = loudest(&x[2400..], RATE, tune * 0.8, tune * 1.2);
        assert!(
            (found - tune).abs() < 0.05 * tune,
            "tuned to {tune} it sounds at {found}"
        );
    }
}

#[test]
fn cymbals_ring_for_their_time_and_can_be_choked() {
    let lasts = |mut cymbal: Cymbal, choke_at: Option<usize>| {
        cymbal.hit(1.0);
        let mut n = 0;
        while !cymbal.done() {
            if choke_at == Some(n) {
                cymbal.choke();
            }
            cymbal.run();
            n += 1;
        }
        n as f32 / RATE
    };
    // `ring` is the seconds to fall 60 dB; done is 80 dB down.
    let (hat, crash, ride) = (
        Cymbal::hat(RATE, 5),
        Cymbal::crash(RATE, 5),
        Cymbal::ride(RATE, 5),
    );
    for cymbal in [&hat, &crash, &ride] {
        assert_near(lasts(cymbal.clone(), None), cymbal.ring * 4.0 / 3.0, 1.03);
    }
    assert!(hat.ring < 0.2 && hat.ring < ride.ring && ride.ring < crash.ring);
    // An open hat rings eight times as long; the pedal closing stops it,
    // and so does a hand on a crash.
    let mut open = hat.clone();
    open.open = true;
    assert_near(
        lasts(open.clone(), None),
        8.0 * lasts(hat.clone(), None),
        1.03,
    );
    assert!(lasts(open, Some(4800)) < 0.1 + 0.1);
    assert!(lasts(crash.clone(), Some(24_000)) < 0.5 + 0.1);
    // The next hit is not choked.
    let mut crash = crash;
    crash.hit(1.0);
    crash.choke();
    assert_near(lasts(crash, None), 2.2 * 4.0 / 3.0, 1.03);
    // A hat is all top; a ride has more below it.
    let low = |mut cymbal: Cymbal| {
        cymbal.hit(1.0);
        let x = take(2400, || cymbal.run());
        let mut lp = Biquad::lowpass(RATE, 4000.0, 0.7);
        rms(&x.iter().map(|v| lp.run(*v)).collect::<Vec<_>>()) / rms(&x)
    };
    assert!(low(hat) < 0.2 && low(ride) > 2.0 * low(Cymbal::hat(RATE, 5)));
}

#[test]
fn a_kicks_click_and_drive_are_knobs() {
    let hit = |click: f32, drive: f32| {
        let mut kick = Kick::new(RATE, 1);
        (kick.tune, kick.punch, kick.click, kick.drive) = (100.0, 0.0, click, drive);
        kick.hit(1.0);
        take(4800, || kick.run())
    };
    // The beater's click: a few milliseconds of top on the front of the hit.
    let top = |x: &[f32]| {
        let mut hp = Biquad::highpass(RATE, 2500.0, 0.7);
        rms(&x[..240].iter().map(|v| hp.run(*v)).collect::<Vec<_>>())
    };
    assert!(top(&hit(1.0, 0.0)) > 5.0 * top(&hit(0.0, 0.0)));
    // Drive thickens: with no punch and no click the body is a sine at the
    // note, and driving it adds its odd harmonics.
    let third = |x: &[f32]| tone(x, RATE, 300.0) / tone(x, RATE, 100.0);
    assert!(
        third(&hit(0.0, 0.0)) < 0.08
            && third(&hit(0.0, 1.0)) > 2.0 * third(&hit(0.0, 0.0)).max(0.06),
        "{} and {}",
        third(&hit(0.0, 0.0)),
        third(&hit(0.0, 1.0))
    );
}
