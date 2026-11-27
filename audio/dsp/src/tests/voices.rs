//! Which voice plays each note.

use super::*;
use crate::voice::Start;
use crate::*;

#[test]
fn notes_take_free_voices_then_reuse_their_own() {
    let mut voices = Voices::<4>::new(Steal::Oldest);
    let slots: Vec<usize> = (10..14)
        .map(|key| voices.note_on(key).unwrap().slot)
        .collect();
    let mut seen = slots.clone();
    seen.sort_unstable();
    assert_eq!(seen, [0, 1, 2, 3]);
    for (key, slot) in (10..14).zip(&slots) {
        assert_eq!(voices.key(*slot), Some(key));
        // The same key again, held or fading, is the same voice, not stolen.
        assert_eq!(
            voices.note_on(key),
            Some(Start {
                slot: *slot,
                stolen: false
            })
        );
        assert_eq!(voices.note_off(key), Some(*slot));
        assert_eq!(voices.note_off(key), None, "a key is released once");
        assert_eq!(voices.key(*slot), Some(key));
        assert_eq!(
            voices.note_on(key),
            Some(Start {
                slot: *slot,
                stolen: false
            })
        );
    }
    assert_eq!(voices.note_off(99), None);
    // A voice that fell silent is free for the next note.
    voices.free(slots[2]);
    assert_eq!(voices.key(slots[2]), None);
    assert_eq!(
        voices.note_on(50),
        Some(Start {
            slot: slots[2],
            stolen: false
        })
    );
    // Slots that don't exist are nothing, not a panic.
    voices.free(4);
    voices.set_level(4, 1.0);
    assert_eq!(voices.key(4), None);
    assert_eq!(Voices::<0>::new(Steal::Oldest).note_on(1), None);
    assert_eq!(Voices::<0>::new(Steal::Quietest).note_on(1), None);
}

#[test]
fn a_full_set_gives_up_fading_voices_first() {
    // Oldest: among the fading the one released longest ago, and only then
    // the held one started longest ago.
    let mut voices = Voices::<4>::new(Steal::Oldest);
    let slots: Vec<usize> = (0..4)
        .map(|key| voices.note_on(key).unwrap().slot)
        .collect();
    voices.note_off(2);
    voices.note_off(1);
    assert_eq!(
        voices.note_on(100),
        Some(Start {
            slot: slots[2],
            stolen: true
        })
    );
    assert_eq!(
        voices.note_on(101),
        Some(Start {
            slot: slots[1],
            stolen: true
        })
    );
    assert_eq!(
        voices.note_on(102),
        Some(Start {
            slot: slots[0],
            stolen: true
        })
    );
    assert_eq!(
        voices.note_on(103),
        Some(Start {
            slot: slots[3],
            stolen: true
        })
    );
    assert_eq!(
        voices.note_on(104),
        Some(Start {
            slot: slots[2],
            stolen: true
        })
    );
    // Quietest: the one last reported quietest, fading before held. Key 0
    // is released before key 2, so the oldest rule would take key 0 first.
    let mut voices = Voices::<4>::new(Steal::Quietest);
    let slots: Vec<usize> = (0..4)
        .map(|key| voices.note_on(key).unwrap().slot)
        .collect();
    for (slot, level) in slots.iter().zip([0.5, 0.01, 0.2, 0.001]) {
        voices.set_level(*slot, level);
    }
    voices.note_off(0);
    voices.note_off(2);
    // Fading 0.5 (key 0) and 0.2 (key 2): key 2 is the quieter.
    // Then key 0, the only fading one, though held key 3 is quieter still.
    // Then the held: 0.001 (key 3), then 0.01 (key 1). A voice just started
    // is not the quietest until it reports a level.
    for (key, slot) in (100..).zip([slots[2], slots[0], slots[3], slots[1]]) {
        assert_eq!(voices.note_on(key), Some(Start { slot, stolen: true }));
    }
    voices.set_level(slots[0], 0.3);
    assert_eq!(
        voices.note_on(104),
        Some(Start {
            slot: slots[0],
            stolen: true
        })
    );
}

/// Any run of notes, releases and voices falling silent: a key sounds in
/// one voice at most, a note always gets a voice, a voice is stolen only
/// when none is free, and the stolen one is, among the fading if any are
/// (else among all), the quietest by the levels last reported (a started
/// note counts as loudest until it reports) or the one started or released
/// longest ago.
#[test]
fn any_run_of_notes_keeps_one_voice_a_key() {
    let mut rand = Rand::new(14);
    for steal in [Steal::Oldest, Steal::Quietest] {
        let mut voices = Voices::<6>::new(steal);
        // What each slot plays, and whether it is still held.
        let mut model: [Option<(u32, bool)>; 6] = [None; 6];
        // Each slot's last reported level, and when its note last started
        // or was released.
        let mut levels = [f32::INFINITY; 6];
        let mut when = [0u64; 6];
        let mut events = 0u64;
        let mut steals = 0;
        for _ in 0..20_000 {
            let key = rand.below(10) as u32;
            match rand.below(4) {
                0 | 1 => {
                    let had = model.iter().position(|m| m.is_some_and(|(k, _)| k == key));
                    let free = model.iter().filter(|m| m.is_none()).count();
                    let start = voices.note_on(key).unwrap();
                    match had {
                        Some(slot) => assert_eq!(
                            start,
                            Start {
                                slot,
                                stolen: false
                            }
                        ),
                        None if free > 0 => {
                            assert!(!start.stolen);
                            assert_eq!(model[start.slot], None);
                        }
                        None => {
                            assert!(start.stolen);
                            steals += 1;
                            let fading = model.iter().any(|m| m.is_some_and(|(_, held)| !held));
                            let candidates: Vec<usize> = (0..6)
                                .filter(|&i| !fading || model[i].is_some_and(|(_, held)| !held))
                                .collect();
                            assert!(
                                candidates.contains(&start.slot),
                                "a held voice went before a fading one"
                            );
                            match steal {
                                Steal::Quietest => {
                                    let least = candidates
                                        .iter()
                                        .map(|&i| levels[i])
                                        .fold(f32::INFINITY, f32::min);
                                    assert_eq!(
                                        levels[start.slot], least,
                                        "not the quietest: {levels:?}"
                                    );
                                }
                                Steal::Oldest => {
                                    let first = candidates.iter().map(|&i| when[i]).min();
                                    assert_eq!(
                                        Some(when[start.slot]),
                                        first,
                                        "not the oldest: {when:?}"
                                    );
                                }
                            }
                        }
                    }
                    model[start.slot] = Some((key, true));
                    levels[start.slot] = f32::INFINITY;
                    events += 1;
                    when[start.slot] = events;
                }
                2 => {
                    let held = model.iter().position(|m| *m == Some((key, true)));
                    assert_eq!(voices.note_off(key), held);
                    if let Some(slot) = held {
                        model[slot] = Some((key, false));
                        events += 1;
                        when[slot] = events;
                    }
                }
                _ => {
                    let slot = rand.below(6);
                    voices.free(slot);
                    model[slot] = None;
                    let slot = rand.below(6);
                    let level = rand.in_(0.0, 1.0);
                    voices.set_level(slot, level);
                    levels[slot] = level;
                }
            }
            for (slot, m) in model.iter().enumerate() {
                assert_eq!(voices.key(slot), m.map(|(k, _)| k));
            }
        }
        assert!(steals > 1000, "{steal:?} stole {steals} times");
    }
}
