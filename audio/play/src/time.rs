//! Time a synth on the audio callback can read. Music is rendered ahead of
//! the device ([`crate::Out`] keeps 46 ms in its ring), so "now" for a
//! [`crate::Source`] is not "now" for a deck. Both count the same frames:
//! the music frames of the ring, from the output's start.
//!
//! - [`Clock`]: the frame the device is playing (on the callback, the
//!   first frame of the buffer being filled) and the frame a deck being
//!   rendered starts at.
//! - [`marks`]: a deck writes a mark as it renders a moment a callback
//!   synth will want (a grid step, a chord), with that moment's frame; the
//!   synth takes each mark as the device reaches it. One writer, one
//!   reader, no lock: a mark with no room is dropped, never waited for.

use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Where the device and the decks are, in music frames.
#[derive(Clone, Debug, Default)]
pub struct Clock(Arc<Frames>);

#[derive(Debug, Default)]
struct Frames {
    now: AtomicU64,
    rendering: AtomicU64,
}

impl Clock {
    pub fn new() -> Clock {
        Clock::default()
    }

    /// The frame the device plays now: on the audio callback, the first
    /// frame of the buffer being filled.
    pub fn now(&self) -> u64 {
        self.0.now.load(Ordering::Acquire)
    }

    /// The frame where the chunk a deck is rendering now starts.
    pub fn rendering(&self) -> u64 {
        self.0.rendering.load(Ordering::Acquire)
    }

    /// The output says where the device is.
    pub fn tell_now(&self, frame: u64) {
        self.0.now.store(frame, Ordering::Release);
    }

    /// The output says where the deck it renders next starts.
    pub fn tell_rendering(&self, frame: u64) {
        self.0.rendering.store(frame, Ordering::Release);
    }
}

/// The deck's end of [`marks`].
pub struct Marker<T>(Producer<(u64, T)>);

/// The callback synth's end of [`marks`].
pub struct Marks<T>(Consumer<(u64, T)>);

/// Room for `room` marks between a deck and a callback synth.
pub fn marks<T>(room: usize) -> (Marker<T>, Marks<T>) {
    let (tx, rx) = RingBuffer::new(room);
    (Marker(tx), Marks(rx))
}

impl<T> Marker<T> {
    /// `what` happens at `frame` (frames come in order). False, and it is
    /// dropped, when the reader has fallen this far behind (or is gone).
    pub fn mark(&mut self, frame: u64, what: T) -> bool {
        !self.0.is_abandoned() && self.0.push((frame, what)).is_ok()
    }
}

impl<T> Marks<T> {
    /// The next mark, if it comes before `frame`: taken.
    pub fn before(&mut self, frame: u64) -> Option<(u64, T)> {
        match self.0.peek() {
            Ok((at, _)) if *at < frame => self.0.pop().ok(),
            _ => None,
        }
    }

    /// The frame of the next mark not yet taken, if one is written.
    pub fn next(&self) -> Option<u64> {
        self.0.peek().ok().map(|(at, _)| *at)
    }
}

#[cfg(test)]
mod tests;
