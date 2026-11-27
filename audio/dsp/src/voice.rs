//! Polyphony: which of a fixed set of voices plays each new note.

/// Which voice gives way when every voice is busy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Steal {
    /// The one that started longest ago (for fading voices: was released
    /// longest ago, so the nearly silent one goes first).
    Oldest,
    /// The one the caller last reported quietest ([`Voices::set_level`]).
    Quietest,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Slot {
    Free,
    /// Playing `key`, its note still held.
    Held(u32),
    /// Playing `key`, released and fading.
    Released(u32),
}

/// Assigns notes to `N` voice slots without allocating. The caller owns
/// the voices themselves (an array of whatever instrument) and asks this
/// which slot to start, release or reuse. A key is any note id (a MIDI
/// note, a touch id).
///
/// A new note takes a free slot, else steals by the [`Steal`] rule from the
/// released (fading) voices first and only then from held ones. The same
/// key played again while it sounds reuses its slot.
#[derive(Clone, Copy, Debug)]
pub struct Voices<const N: usize> {
    slots: [Slot; N],
    /// When each slot's note started, or was released if it is fading, in
    /// note events.
    started: [u64; N],
    levels: [f32; N],
    count: u64,
    pub steal: Steal,
}

/// What [`Voices::note_on`] decided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    pub slot: usize,
    /// The slot was sounding another note, which must be cut (fade it fast
    /// to avoid a click).
    pub stolen: bool,
}

impl<const N: usize> Voices<N> {
    pub fn new(steal: Steal) -> Voices<N> {
        Voices {
            slots: [Slot::Free; N],
            started: [0; N],
            levels: [0.0; N],
            count: 0,
            steal,
        }
    }

    /// The slot that plays `key`; `None` only when `N` is 0.
    pub fn note_on(&mut self, key: u32) -> Option<Start> {
        let same = self
            .slots
            .iter()
            .position(|s| matches!(s, Slot::Held(k) | Slot::Released(k) if *k == key));
        let (slot, stolen) = if let Some(i) = same {
            (i, false)
        } else if let Some(i) = self.slots.iter().position(|s| *s == Slot::Free) {
            (i, false)
        } else {
            let released = self.pick(|s| matches!(s, Slot::Released(_)));
            (released.or_else(|| self.pick(|_| true))?, true)
        };
        self.count += 1;
        if let (Some(s), Some(t), Some(l)) = (
            self.slots.get_mut(slot),
            self.started.get_mut(slot),
            self.levels.get_mut(slot),
        ) {
            *s = Slot::Held(key);
            *t = self.count;
            *l = f32::INFINITY;
        }
        Some(Start { slot, stolen })
    }

    /// The slot to steal among those `among` accepts.
    fn pick(&self, among: impl Fn(&Slot) -> bool) -> Option<usize> {
        let candidates = (0..N).filter(|&i| self.slots.get(i).is_some_and(&among));
        match self.steal {
            Steal::Oldest => candidates.min_by_key(|&i| self.started.get(i).copied()),
            Steal::Quietest => candidates.min_by(|&a, &b| {
                let level = |i: usize| self.levels.get(i).copied().unwrap_or(0.0);
                level(a).total_cmp(&level(b))
            }),
        }
    }

    /// Releases `key`; returns the slot that played it, to start its
    /// release.
    pub fn note_off(&mut self, key: u32) -> Option<usize> {
        let i = self.slots.iter().position(|s| *s == Slot::Held(key))?;
        self.count += 1;
        if let (Some(s), Some(t)) = (self.slots.get_mut(i), self.started.get_mut(i)) {
            *s = Slot::Released(key);
            *t = self.count;
        }
        Some(i)
    }

    /// The voice in `slot` has fallen silent: the slot is free.
    pub fn free(&mut self, slot: usize) {
        if let Some(s) = self.slots.get_mut(slot) {
            *s = Slot::Free;
        }
    }

    /// Reports how loud the voice in `slot` is now, for [`Steal::Quietest`].
    pub fn set_level(&mut self, slot: usize, level: f32) {
        if let Some(l) = self.levels.get_mut(slot) {
            *l = level;
        }
    }

    /// The key `slot` is playing, held or fading.
    pub fn key(&self, slot: usize) -> Option<u32> {
        match self.slots.get(slot)? {
            Slot::Held(k) | Slot::Released(k) => Some(*k),
            Slot::Free => None,
        }
    }
}
