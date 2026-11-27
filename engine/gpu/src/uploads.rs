//! Buffers sent to the GPU a slice a frame: a game queues what it has
//! built (a chunk's vertices and indices), and each frame sends at most so
//! many bytes of the queue, the most urgent first. A big mesh arrives over
//! a few short frames instead of one long one.
//!
//! A queued thing's buffers stay inside the queue until every byte of them
//! is written; only then does [`Uploads::drain`] hand them over. Nothing
//! half sent can be drawn, because the game has no handle to it.
//!
//! ```no_run
//! # use gpu::wgpu;
//! struct Chunk { key: (i32, i32), far: f32, vertices: Vec<u8>, indices: Vec<u8> }
//! impl gpu::Upload for Chunk {
//!     fn parts(&self) -> impl Iterator<Item = (wgpu::BufferUsages, &[u8])> {
//!         [(wgpu::BufferUsages::VERTEX, self.vertices.as_slice()), (wgpu::BufferUsages::INDEX, self.indices.as_slice())].into_iter()
//!     }
//! }
//! # fn f(gpu: &gpu::Gpu, uploads: &mut gpu::Uploads<Chunk>, chunk: Chunk) {
//! // when a chunk is built (nearer ones first: a lower rank goes sooner):
//! let far = chunk.far;
//! uploads.push(&gpu.device, far, chunk);
//! // each frame: up to 1 MB
//! for (chunk, buffers) in uploads.drain(&gpu.queue, 1 << 20) {
//!     // buffers[0]: the vertices, buffers[1]: the indices, all there
//! }
//! # }
//! ```

/// What a queued thing sends: each part becomes one buffer of that usage
/// holding those bytes. The parts must not change while it is queued. They
/// are asked for every frame the thing is queued, so give them without
/// allocating (an array's `into_iter`, a `flat_map` over meshes).
pub trait Upload {
    fn parts(&self) -> impl Iterator<Item = (wgpu::BufferUsages, &[u8])>;
}

/// The queue. `T` is the game's own thing (a chunk with its key and its
/// meshes); it comes back with its buffers.
pub struct Uploads<T> {
    jobs: Vec<Job<T>>,
}

struct Job<T> {
    rank: f32,
    what: T,
    /// One for each part, None for a part with no bytes.
    buffers: Vec<Option<wgpu::Buffer>>,
    /// Bytes of each part written so far.
    done: Vec<usize>,
}

impl<T> Default for Uploads<T> {
    fn default() -> Uploads<T> {
        Uploads { jobs: Vec::new() }
    }
}

/// Buffer writes are in whole words.
const WORD: usize = wgpu::COPY_BUFFER_ALIGNMENT as usize;

impl<T: Upload> Uploads<T> {
    pub fn new() -> Uploads<T> {
        Uploads::default()
    }

    /// Queues `what`: its buffers are made now (empty), filled by
    /// [`Uploads::drain`]. A lower `rank` goes sooner (a distance from the
    /// player); equal ranks go in the order they were queued.
    pub fn push(&mut self, device: &wgpu::Device, rank: f32, what: T) {
        let buffers = what
            .parts()
            .map(|(usage, bytes)| {
                (!bytes.is_empty()).then(|| {
                    device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("upload"),
                        size: bytes.len().next_multiple_of(WORD) as u64,
                        usage: usage | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    })
                })
            })
            .collect();
        self.queue(rank, what, buffers);
    }

    fn queue(&mut self, rank: f32, what: T, buffers: Vec<Option<wgpu::Buffer>>) {
        let done = vec![0; what.parts().count()];
        // Kept sorted, most urgent first; after its equals.
        let at = self.jobs.partition_point(|j| j.rank <= rank);
        self.jobs.insert(
            at,
            Job {
                rank,
                what,
                buffers,
                done,
            },
        );
    }

    /// Sends up to `budget` bytes of the queue (at least a word, so a queue
    /// always moves; a part's last bytes are sent, and counted, as a whole
    /// word), the most urgent first, and hands over what is now
    /// wholly on the GPU: each with one buffer for each of its parts, in
    /// their order (None for a part that had no bytes).
    pub fn drain(
        &mut self,
        queue: &wgpu::Queue,
        budget: usize,
    ) -> Vec<(T, Vec<Option<wgpu::Buffer>>)> {
        self.feed(budget, |job, part, at, bytes| {
            if let Some(Some(buffer)) = job.buffers.get(part) {
                queue.write_buffer(buffer, at as u64, bytes);
            }
        })
        .into_iter()
        .map(|job| (job.what, job.buffers))
        .collect()
    }

    /// The queue's bookkeeping, with the writing left to `write(job, part,
    /// offset, bytes)`: the jobs that are all written, taken off the queue.
    fn feed(
        &mut self,
        budget: usize,
        mut write: impl FnMut(&Job<T>, usize, usize, &[u8]),
    ) -> Vec<Job<T>> {
        let mut budget = budget.max(WORD);
        let mut whole = 0;
        for job in &mut self.jobs {
            let mut done = std::mem::take(&mut job.done);
            let mut all = true;
            for (part, ((_, bytes), done)) in job.what.parts().zip(&mut done).enumerate() {
                let rest = bytes.get(*done..).unwrap_or_default();
                // Whole words, and the budget pays for whole words: a
                // part's last bytes go padded to a word (the buffer has the
                // room) when the budget has that word left.
                let n = if rest.len().next_multiple_of(WORD) <= budget {
                    rest.len()
                } else {
                    budget / WORD * WORD
                };
                let Some(slice) = rest.get(..n).filter(|s| !s.is_empty()) else {
                    all &= rest.is_empty();
                    continue;
                };
                let (words, last) = slice.as_chunks::<WORD>();
                if !words.is_empty() {
                    write(job, part, *done, words.as_flattened());
                }
                if !last.is_empty() {
                    let mut word = [0; WORD];
                    for (to, from) in word.iter_mut().zip(last) {
                        *to = *from;
                    }
                    write(job, part, *done + words.len() * WORD, &word);
                }
                *done += n;
                budget = budget.saturating_sub(n.next_multiple_of(WORD));
                all &= n == rest.len();
            }
            job.done = done;
            if !all {
                break;
            }
            whole += 1;
        }
        self.jobs.drain(..whole).collect()
    }

    /// Queues `what` with no buffers of its own: for a queue whose bytes
    /// [`Uploads::feed_with`] writes somewhere else (a slot of a shared
    /// buffer).
    pub(crate) fn queue_with(&mut self, rank: f32, what: T) {
        self.queue(rank, what, Vec::new());
    }

    /// As [`Uploads::drain`], each run of bytes written by `write(what,
    /// offset in its part, bytes)` (for things of one part): what is now all
    /// written.
    pub(crate) fn feed_with(
        &mut self,
        budget: usize,
        mut write: impl FnMut(&T, usize, &[u8]),
    ) -> Vec<T> {
        self.feed(budget, |job, _, at, bytes| write(&job.what, at, bytes))
            .into_iter()
            .map(|job| job.what)
            .collect()
    }

    /// Keeps only what `keep` says is still wanted (a chunk the player has
    /// left behind is dropped with its half-filled buffers).
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.jobs.retain(|j| keep(&j.what));
    }

    /// Ranks everything again (the player moved); order among equals is kept.
    pub fn rank(&mut self, mut rank: impl FnMut(&T) -> f32) {
        for j in &mut self.jobs {
            j.rank = rank(&j.what);
        }
        self.jobs.sort_by(|a, b| a.rank.total_cmp(&b.rank));
    }

    /// What is queued, the most urgent first.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.jobs.iter().map(|j| &j.what)
    }

    pub fn len(&self) -> usize {
        self.jobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }

    /// Bytes still to send.
    pub fn bytes(&self) -> usize {
        self.jobs
            .iter()
            .map(|j| {
                let all: usize = j.what.parts().map(|p| p.1.len()).sum();
                all.saturating_sub(j.done.iter().sum())
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    //! The queue's bookkeeping without a device: jobs queued with no
    //! buffers, and the bytes `feed` would write collected instead.
    use super::*;
    use std::collections::HashMap;

    struct Thing {
        name: u32,
        parts: Vec<Vec<u8>>,
    }

    impl Upload for Thing {
        fn parts(&self) -> impl Iterator<Item = (wgpu::BufferUsages, &[u8])> {
            self.parts
                .iter()
                .map(|p| (wgpu::BufferUsages::VERTEX, p.as_slice()))
        }
    }

    /// A thing whose parts have these lengths, each byte telling its
    /// thing, part and place.
    fn thing(name: u32, lengths: &[usize]) -> Thing {
        let part = |(p, len): (usize, &usize)| {
            (0..*len)
                .map(|i| (name as usize * 31 + p * 7 + i) as u8 | 1)
                .collect()
        };
        Thing {
            name,
            parts: lengths.iter().enumerate().map(part).collect(),
        }
    }

    /// What has arrived of each (thing, part), checked as it arrives: whole
    /// words, at word offsets, each straight after the last, none twice.
    #[derive(Default)]
    struct Arrived(HashMap<(u32, usize), Vec<u8>>);

    impl Arrived {
        /// One `drain` of `budget` bytes: the names handed over, in order.
        fn drain(&mut self, uploads: &mut Uploads<Thing>, budget: usize) -> Vec<u32> {
            let mut sent = 0;
            let done = uploads.feed(budget, |job, part, at, bytes| {
                let got = self.0.entry((job.what.name, part)).or_default();
                assert_eq!(at, got.len(), "a write out of place");
                assert!(at.is_multiple_of(WORD) && bytes.len().is_multiple_of(WORD));
                assert!(!bytes.is_empty());
                got.extend_from_slice(bytes);
                sent += bytes.len();
            });
            assert!(sent <= budget.max(WORD), "{sent} bytes sent of {budget}");
            for job in &done {
                self.assert_whole(&job.what);
            }
            done.into_iter().map(|job| job.what.name).collect()
        }

        /// Every part of `thing` is there: its bytes, then zeros to a word.
        fn assert_whole(&self, thing: &Thing) {
            for (p, bytes) in thing.parts.iter().enumerate() {
                let got = self.0.get(&(thing.name, p)).cloned().unwrap_or_default();
                assert_eq!(got.len(), bytes.len().next_multiple_of(WORD));
                assert_eq!(&got[..bytes.len()], bytes.as_slice());
                assert!(got[bytes.len()..].iter().all(|b| *b == 0));
            }
        }
    }

    /// A step of a seeded sequence, below `n`.
    fn roll(state: &mut u32, n: u32) -> u32 {
        *state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (*state >> 16) % n
    }

    /// A part bigger than a frame's budget arrives over several frames,
    /// and the thing is handed over only when its last byte is in.
    #[test]
    fn a_thing_is_handed_over_only_when_every_byte_of_it_is_sent() {
        let mut uploads = Uploads::new();
        uploads.queue(0.0, thing(1, &[10, 0, 3]), Vec::new());
        assert_eq!((uploads.len(), uploads.bytes()), (1, 13));
        let mut arrived = Arrived::default();
        assert_eq!(arrived.drain(&mut uploads, 8), []);
        assert_eq!(uploads.bytes(), 5);
        // The first part's last two bytes go as a word, and are counted
        // as one: the four left pay for the third part's word.
        assert_eq!(arrived.drain(&mut uploads, 8), [1]);
        assert!(uploads.is_empty());
        assert_eq!(uploads.bytes(), 0);
        assert_eq!(arrived.drain(&mut uploads, 8), []);
    }

    /// Padding counts: a part's last bytes go up as a whole word, and the
    /// word is what the budget pays. Sixteen one-byte parts at 16 bytes a
    /// frame are four parts a frame (four frames), not all sixteen at once.
    #[test]
    fn odd_sized_parts_are_charged_the_words_they_are_sent_as() {
        for (sizes, budget) in [
            (vec![1; 16], 16),
            (vec![1, 2, 3, 5, 6, 7, 9, 1, 1], 8),
            (vec![3; 40], 4),
            (vec![5, 0, 1, 7], 6),
        ] {
            let mut uploads = Uploads::new();
            uploads.queue(0.0, thing(1, &sizes), Vec::new());
            let mut arrived = Arrived::default();
            let mut frames = 0;
            while !uploads.is_empty() {
                // (`Arrived` fails a frame that sends more than its budget.)
                let owed = uploads.bytes();
                arrived.drain(&mut uploads, budget);
                assert!(uploads.bytes() < owed, "the queue stood still");
                frames += 1;
            }
            let words: usize = sizes.iter().map(|n| n.next_multiple_of(4)).sum();
            assert!(
                frames >= words.div_ceil(budget),
                "{frames} frames: {sizes:?}"
            );
        }
        let mut uploads = Uploads::new();
        uploads.queue(0.0, thing(1, &[1; 16]), Vec::new());
        let mut arrived = Arrived::default();
        for owed in [12, 8, 4] {
            assert_eq!(arrived.drain(&mut uploads, 16), []);
            assert_eq!(uploads.bytes(), owed);
        }
        assert_eq!(arrived.drain(&mut uploads, 16), [1]);
    }

    /// A big thing takes several frames, each of the whole budget, and
    /// holds back what is behind it; what a frame has left after one thing
    /// goes to the next. Whatever the budget, from a byte to more than
    /// everything queued, things come out whole in the order queued.
    #[test]
    fn a_big_thing_comes_in_over_frames_of_the_whole_budget() {
        let mut uploads = Uploads::new();
        uploads.queue(0.0, thing(1, &[1000]), Vec::new());
        uploads.queue(1.0, thing(2, &[100]), Vec::new());
        let mut arrived = Arrived::default();
        assert_eq!(arrived.drain(&mut uploads, 400), []);
        assert_eq!(uploads.bytes(), 700);
        assert_eq!(arrived.drain(&mut uploads, 400), []);
        assert_eq!(uploads.bytes(), 300);
        assert_eq!(arrived.drain(&mut uploads, 400), [1, 2]);

        for budget in [1, 4, 5, 64, 1000, 4096, 1 << 20] {
            let mut uploads = Uploads::new();
            let sizes: [&[usize]; 5] = [&[10, 7], &[0, 4096], &[5000, 0, 3], &[], &[1]];
            for (name, sizes) in sizes.into_iter().enumerate() {
                uploads.queue(0.0, thing(name as u32, sizes), Vec::new());
            }
            assert_eq!(uploads.bytes(), 10 + 7 + 4096 + 5000 + 3 + 1);
            let mut arrived = Arrived::default();
            let mut handed = Vec::new();
            let mut frames = 0;
            while !uploads.is_empty() {
                handed.extend(arrived.drain(&mut uploads, budget));
                frames += 1;
                assert!(frames <= 9117 + 8, "the queue must move every frame");
            }
            assert_eq!(handed, [0, 1, 2, 3, 4], "budget {budget}");
            if budget == 1 << 20 {
                assert_eq!(frames, 1, "everything fits one frame");
            }
        }
    }

    /// A budget of nothing still sends a word, so a queue always empties.
    #[test]
    fn a_budget_of_nothing_still_moves_the_queue_a_word_a_frame() {
        let mut uploads = Uploads::new();
        uploads.queue(0.0, thing(1, &[9]), Vec::new());
        let mut arrived = Arrived::default();
        assert_eq!(arrived.drain(&mut uploads, 0), []);
        assert_eq!(uploads.bytes(), 5);
        assert_eq!(arrived.drain(&mut uploads, 1), []);
        assert_eq!(uploads.bytes(), 1);
        assert_eq!(arrived.drain(&mut uploads, 0), [1]);
    }

    /// A thing with nothing to send (no parts, or only empty ones) is
    /// handed over at once, in its turn.
    #[test]
    fn a_thing_with_no_bytes_is_handed_over_in_its_turn() {
        let mut uploads = Uploads::new();
        uploads.queue(1.0, thing(1, &[]), Vec::new());
        uploads.queue(2.0, thing(2, &[6]), Vec::new());
        uploads.queue(3.0, thing(3, &[0, 0]), Vec::new());
        let mut arrived = Arrived::default();
        // Thing 2 is not all there: thing 3 behind it waits its turn.
        assert_eq!(arrived.drain(&mut uploads, 4), [1]);
        assert_eq!(arrived.drain(&mut uploads, 4), [2, 3]);
    }

    /// Lower ranks go sooner, equal ranks in the order they were queued,
    /// and `iter` shows that order.
    #[test]
    fn lower_ranks_go_first_and_equals_in_the_order_queued() {
        let mut uploads = Uploads::new();
        for (name, rank) in [(1, 5.0), (2, 1.0), (3, 5.0), (4, -2.0), (5, 1.0), (6, 9.0)] {
            uploads.queue(rank, thing(name, &[4]), Vec::new());
        }
        let order = [4, 2, 5, 1, 3, 6];
        assert_eq!(uploads.iter().map(|t| t.name).collect::<Vec<_>>(), order);
        let mut arrived = Arrived::default();
        let mut handed = Vec::new();
        while !uploads.is_empty() {
            handed.extend(arrived.drain(&mut uploads, 4));
        }
        assert_eq!(handed, order);
    }

    /// Ranking again sorts by the new ranks, keeps equals in order, and a
    /// thing half sent keeps what it has: nothing is sent twice.
    #[test]
    fn ranking_again_reorders_the_queue_and_keeps_what_was_sent() {
        let mut uploads = Uploads::new();
        for name in 1..=4 {
            uploads.queue(name as f32, thing(name, &[12]), Vec::new());
        }
        let mut arrived = Arrived::default();
        assert_eq!(arrived.drain(&mut uploads, 8), []);
        assert_eq!(uploads.bytes(), 40);
        // The player turned round: 3 and 4 are near, 1 and 2 equally far.
        uploads.rank(|t| {
            if t.name >= 3 {
                t.name as f32 - 10.0
            } else {
                50.0
            }
        });
        assert_eq!(
            uploads.iter().map(|t| t.name).collect::<Vec<_>>(),
            [3, 4, 1, 2]
        );
        assert_eq!(uploads.bytes(), 40);
        assert_eq!(arrived.drain(&mut uploads, 24), [3, 4]);
        // Thing 1's last word: `Arrived` would catch its first eight again.
        assert_eq!(arrived.drain(&mut uploads, 4), [1]);
        assert_eq!(arrived.drain(&mut uploads, 100), [2]);
    }

    /// What `retain` drops is never handed over, half sent or not, and its
    /// bytes are no longer owed.
    #[test]
    fn what_is_no_longer_wanted_is_dropped_with_what_it_had() {
        let mut uploads = Uploads::new();
        for name in 1..=3 {
            uploads.queue(name as f32, thing(name, &[8]), Vec::new());
        }
        let mut arrived = Arrived::default();
        assert_eq!(arrived.drain(&mut uploads, 4), []);
        uploads.retain(|t| t.name != 1);
        assert_eq!((uploads.len(), uploads.bytes()), (2, 16));
        assert_eq!(arrived.drain(&mut uploads, 100), [2, 3]);
    }

    /// Whatever is queued, re-ranked, dropped and drained with whatever
    /// budgets: every thing is handed over once or dropped, whole and
    /// unchanged, the most urgent first; a drain never sends more than its
    /// budget; `bytes` counts down what is owed; and the queue always moves.
    #[test]
    fn any_mix_of_queueing_and_draining_hands_everything_over_whole_and_in_order() {
        let mut state = 7;
        for _ in 0..200 {
            let mut uploads = Uploads::new();
            let mut arrived = Arrived::default();
            let mut ranks: HashMap<u32, f32> = HashMap::new();
            let (mut next, mut handed, mut dropped) = (0, Vec::new(), Vec::new());
            for _ in 0..roll(&mut state, 60) {
                match roll(&mut state, 8) {
                    0..=2 => {
                        let lengths: Vec<usize> = (0..roll(&mut state, 4))
                            .map(|_| roll(&mut state, 40) as usize * roll(&mut state, 2) as usize)
                            .collect();
                        let rank = roll(&mut state, 5) as f32;
                        uploads.queue(rank, thing(next, &lengths), Vec::new());
                        ranks.insert(next, rank);
                        next += 1;
                    }
                    3 => {
                        let by = roll(&mut state, 5) + 1;
                        uploads.rank(|t| (t.name * by % 4) as f32);
                        for (name, rank) in &mut ranks {
                            *rank = (name * by % 4) as f32;
                        }
                    }
                    4 => {
                        let unwanted = roll(&mut state, 7);
                        dropped
                            .extend(uploads.iter().map(|t| t.name).filter(|n| n % 7 == unwanted));
                        uploads.retain(|t| t.name % 7 != unwanted);
                    }
                    _ => {
                        let before = (uploads.len(), uploads.bytes());
                        let urgent: Vec<u32> = uploads.iter().map(|t| t.name).collect();
                        let done = arrived.drain(&mut uploads, roll(&mut state, 64) as usize);
                        // The most urgent first: a run from the queue's front.
                        assert_eq!(done, urgent[..done.len()]);
                        let after = (uploads.len(), uploads.bytes());
                        assert!(after.1 <= before.1);
                        assert!(before.0 == 0 || after != before, "the queue stood still");
                        handed.extend(done);
                    }
                }
                let queued: Vec<f32> = uploads.iter().map(|t| ranks[&t.name]).collect();
                assert!(queued.is_sorted(), "{queued:?}");
                assert_eq!(uploads.len(), queued.len());
                assert_eq!(uploads.is_empty(), queued.is_empty());
            }
            while !uploads.is_empty() {
                handed.extend(arrived.drain(&mut uploads, 64));
            }
            assert_eq!(uploads.bytes(), 0);
            let mut all: Vec<u32> = handed.iter().chain(&dropped).copied().collect();
            all.sort_unstable();
            assert_eq!(
                all,
                (0..next).collect::<Vec<_>>(),
                "lost or handed over twice"
            );
        }
    }
}
