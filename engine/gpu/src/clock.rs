//! The GPU's own clock for a frame: how long the GPU worked on the whole
//! frame and on each pass the game names, read back a frame or two later
//! without waiting. What a frame costs the GPU, which a vsynced frame time
//! can't show (it is held at the display's period), and which pass it goes
//! to, which otherwise takes switching passes off one at a time to find.
//!
//! ```no_run
//! # fn f(gpu: &gpu::Gpu, clock: &mut gpu::FrameClock, desc: &gpu::wgpu::RenderPassDescriptor) {
//! let mut encoder = gpu.device.create_command_encoder(&Default::default());
//! clock.begin(&gpu.device, &mut encoder);
//! {
//!     let mut pass = clock.render_pass(&mut encoder, "world", desc);
//!     // set_pipeline, draw ...
//! }
//! clock.submit(gpu, encoder);
//! clock.frame_ms(); // Some(3.1): the last frame read back
//! clock.spans_ms(); // [("world", 2.4)]
//! # }
//! ```
//!
//! Where the device has no timestamps (ask for
//! `wgpu::Features::TIMESTAMP_QUERY` in `Options::optional_features`) the
//! same calls begin the same passes and time nothing: `frame_ms` stays
//! `None` and `spans_ms` empty.

use crate::Gpu;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

/// The most passes a frame can have timed; the ones after are begun
/// untimed.
pub const SPANS: usize = 16;

/// Timestamps: the frame's two, then two for each span.
const STAMPS: u32 = 2 + 2 * SPANS as u32;
const BYTES: u64 = STAMPS as u64 * 8;

pub struct FrameClock {
    stamps: Option<Stamps>,
    /// The last frame read back (ms).
    frame: Option<f32>,
    /// That frame's spans, in the order their passes began.
    spans: Vec<(&'static str, f32)>,
    /// How many frames have been read back.
    readings: u64,
    /// How many frames have been begun, and which of them the last reading
    /// is of.
    begun: u64,
    read_of: u64,
}

/// A frame the clock read back: which frame it was ([`FrameClock::frame`]
/// when it was begun) and the GPU's time for it (ms). A reading lands some
/// frames after its frame, so whoever acts on one checks which frame it is
/// of ([`crate::Budget`] does).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub frame: u64,
    pub ms: f32,
}

/// What a device with timestamps has.
struct Stamps {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    /// The read-back's state: 0 free, 1 written, 2 mapping, 3 mapped.
    state: Arc<AtomicU8>,
    /// Nanoseconds a tick.
    period: f32,
    /// Whether this frame's encoder writes the stamps (the read-back of an
    /// earlier frame may still be on its way: then this one is not timed).
    now: bool,
    /// The spans of the frame being encoded, then of the one in flight,
    /// and which frame that is.
    names: Vec<&'static str>,
    of: u64,
    /// The stamps last read back (kept, so a reading allocates nothing).
    ticks: Vec<u64>,
}

impl FrameClock {
    /// A clock for `device`'s frames; one that times nothing where the
    /// device has no timestamps.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> FrameClock {
        let timed = device.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let buffer = |label, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        FrameClock {
            stamps: timed.then(|| Stamps {
                queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("frame clock"),
                    ty: wgpu::QueryType::Timestamp,
                    count: STAMPS,
                }),
                resolve: buffer(
                    "frame clock resolved",
                    wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                ),
                read: buffer(
                    "frame clock read",
                    wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                ),
                state: Arc::new(AtomicU8::new(0)),
                period: queue.get_timestamp_period(),
                now: false,
                names: Vec::with_capacity(SPANS),
                of: 0,
                ticks: Vec::with_capacity(STAMPS as usize),
            }),
            frame: None,
            spans: Vec::with_capacity(SPANS),
            readings: 0,
            begun: 0,
            read_of: 0,
        }
    }

    /// First in a frame's encoder: takes the times that have landed (never
    /// waiting for them) and stamps where this frame begins.
    pub fn begin(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) {
        self.begun += 1;
        let Some(s) = &mut self.stamps else { return };
        let _ = device.poll(wgpu::PollType::Poll);
        // Stamps written and never asked for (a frame ended and dropped, or
        // submitted with no `after`): that frame goes untimed, and the
        // clock times this one.
        let _ = s
            .state
            .compare_exchange(1, 0, Ordering::AcqRel, Ordering::Acquire);
        if s.state.load(Ordering::Acquire) == 3 {
            if let Ok(range) = s.read.get_mapped_range(..) {
                let (stamps, _) = range.as_chunks::<8>();
                s.ticks.clear();
                s.ticks
                    .extend(stamps.iter().copied().map(u64::from_le_bytes));
                if let Some(frame) = read(&s.ticks, &s.names, s.period, &mut self.spans) {
                    self.frame = Some(frame);
                    self.readings += 1;
                    self.read_of = s.of;
                }
            }
            s.read.unmap();
            s.state.store(0, Ordering::Release);
        }
        s.now = s.state.load(Ordering::Acquire) == 0;
        if !s.now {
            return;
        }
        s.names.clear();
        s.of = self.begun;
        drop(encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("frame clock begin"),
            timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                query_set: &s.queries,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: None,
            }),
        }));
    }

    /// The stamps the next pass writes, under `name`: None when this frame
    /// is not timed or already has [`SPANS`] passes.
    fn span(&mut self, name: &'static str) -> Option<(&wgpu::QuerySet, u32)> {
        let s = self.stamps.as_mut().filter(|s| s.now)?;
        if s.names.len() >= SPANS {
            return None;
        }
        s.names.push(name);
        Some((&s.queries, s.names.len() as u32 * 2))
    }

    /// Begins the render pass `desc` describes, timed under `name` (its
    /// label too, when it has none). Passes of the same name in a frame add
    /// up. Between [`FrameClock::begin`] and the frame's end. The clock's
    /// stamps take the place of any `timestamp_writes` in `desc`.
    pub fn render_pass<'e>(
        &mut self,
        encoder: &'e mut wgpu::CommandEncoder,
        name: &'static str,
        desc: &wgpu::RenderPassDescriptor<'_>,
    ) -> wgpu::RenderPass<'e> {
        let timestamp_writes =
            self.span(name)
                .map(|(query_set, at)| wgpu::RenderPassTimestampWrites {
                    query_set,
                    beginning_of_pass_write_index: Some(at),
                    end_of_pass_write_index: Some(at + 1),
                });
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: desc.label.or(Some(name)),
            timestamp_writes,
            ..desc.clone()
        })
    }

    /// Begins a compute pass timed under `name` (its label too).
    pub fn compute_pass<'e>(
        &mut self,
        encoder: &'e mut wgpu::CommandEncoder,
        name: &'static str,
    ) -> wgpu::ComputePass<'e> {
        let timestamp_writes =
            self.span(name)
                .map(|(query_set, at)| wgpu::ComputePassTimestampWrites {
                    query_set,
                    beginning_of_pass_write_index: Some(at),
                    end_of_pass_write_index: Some(at + 1),
                });
        encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(name),
            timestamp_writes,
        })
    }

    /// After the frame's last pass, whoever drew it: stamps where the frame
    /// ends and readies the stamps for reading. [`FrameClock::submit`] does
    /// this, the submission and [`FrameClock::after`] in one call; a game
    /// that calls this itself submits the encoder and then calls `after`
    /// (a frame ended with no `after` goes untimed).
    pub fn end(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some(s) = self.stamps.as_mut().filter(|s| s.now) else {
            return;
        };
        // The frame is over: nothing more is stamped until the next `begin`.
        s.now = false;
        drop(encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("frame clock end"),
            timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                query_set: &s.queries,
                beginning_of_pass_write_index: None,
                end_of_pass_write_index: Some(1),
            }),
        }));
        // Only the stamps this frame wrote: the rest hold nothing.
        let written = 2 + 2 * s.names.len() as u32;
        encoder.resolve_query_set(&s.queries, 0..written, &s.resolve, 0);
        encoder.copy_buffer_to_buffer(&s.resolve, 0, &s.read, 0, u64::from(written) * 8);
        s.state.store(1, Ordering::Release);
    }

    /// After the frame's submission: its stamps asked for.
    pub fn after(&self) {
        let Some(s) = &self.stamps else { return };
        if s.state.load(Ordering::Acquire) != 1 {
            return;
        }
        s.state.store(2, Ordering::Release);
        let state = s.state.clone();
        s.read.map_async(wgpu::MapMode::Read, .., move |r| {
            state.store(if r.is_ok() { 3 } else { 0 }, Ordering::Release);
        });
    }

    /// Ends the frame, submits `encoder` and asks for its stamps.
    pub fn submit(
        &mut self,
        gpu: &Gpu,
        mut encoder: wgpu::CommandEncoder,
    ) -> wgpu::SubmissionIndex {
        self.end(&mut encoder);
        let index = gpu.queue.submit([encoder.finish()]);
        self.after();
        index
    }

    /// Whether the device keeps time at all (it has timestamps).
    pub fn timed(&self) -> bool {
        self.stamps.is_some()
    }

    /// The GPU's time for the last frame read back (ms), from
    /// [`FrameClock::begin`] to its end. None until one has landed, and
    /// always where the device has no timestamps.
    pub fn frame_ms(&self) -> Option<f32> {
        self.frame
    }

    /// That frame's named passes and the GPU's time in each (ms), in the
    /// order they began.
    pub fn spans_ms(&self) -> &[(&'static str, f32)] {
        &self.spans
    }

    /// How many frames have been begun: the number of the frame being
    /// drawn, from 1, on a device with timestamps or without.
    pub fn frame(&self) -> u64 {
        self.begun
    }

    /// The last frame read back and which frame it was. One frame is timed
    /// at a time, and its reading lands a few frames later.
    pub fn reading(&self) -> Option<Reading> {
        Some(Reading {
            frame: self.read_of,
            ms: self.frame?,
        })
    }

    /// How many frames have been read back: it moves when
    /// [`FrameClock::frame_ms`] and [`FrameClock::spans_ms`] are a new
    /// frame's.
    pub fn readings(&self) -> u64 {
        self.readings
    }
}

/// A frame's time (ms) from its stamps, and its spans' into `spans`: the
/// frame's begin and end, then each span's. A span whose stamps make no
/// sense (an end before its begin) is left out; spans of one name add up.
/// With no frame in the stamps, `spans` is left as it was.
fn read(
    ticks: &[u64],
    names: &[&'static str],
    period: f32,
    spans: &mut Vec<(&'static str, f32)>,
) -> Option<f32> {
    let ms = |begun: u64, ended: u64| ended.saturating_sub(begun) as f32 * period / 1e6;
    let frame = ms(*ticks.first()?, *ticks.get(1)?);
    let (pairs, _) = ticks.get(2..)?.as_chunks::<2>();
    spans.clear();
    for (name, &[begun, ended]) in names.iter().zip(pairs) {
        if ended < begun {
            continue;
        }
        match spans.iter_mut().find(|s| s.0 == *name) {
            Some(s) => s.1 += ms(begun, ended),
            None => spans.push((name, ms(begun, ended))),
        }
    }
    Some(frame)
}

#[cfg(test)]
mod tests {
    //! `read`: a frame's stamps turned into milliseconds. (The clock on a
    //! real device is tried in `tests/device.rs`.)
    use super::read;

    /// A tick of a nanosecond: a million ticks are a millisecond.
    const NS: f32 = 1.0;

    /// The frame's time is its two stamps apart, times the tick's length.
    #[test]
    fn a_frames_time_is_its_end_less_its_begin_in_milliseconds() {
        let mut spans = Vec::new();
        assert_eq!(
            read(&[1_000_000, 4_000_000], &[], NS, &mut spans),
            Some(3.0)
        );
        assert_eq!(
            read(&[1_000_000, 4_000_000], &[], 2.5, &mut spans),
            Some(7.5)
        );
        assert_eq!(read(&[5, 5], &[], NS, &mut spans), Some(0.0));
        assert!(spans.is_empty());
    }

    /// Stamps that hold no frame (none, or only its begin) read as nothing
    /// and leave the last frame's spans as they were.
    #[test]
    fn stamps_with_no_frame_in_them_read_as_nothing_and_change_nothing() {
        let mut spans = vec![("world", 2.0)];
        assert_eq!(read(&[], &["sky"], NS, &mut spans), None);
        assert_eq!(read(&[7], &["sky"], NS, &mut spans), None);
        assert_eq!(spans, [("world", 2.0)]);
    }

    /// Each named pass gets its own two stamps, in the order the passes
    /// began; a new frame's spans take the place of the last one's.
    #[test]
    fn spans_come_in_the_order_their_passes_began() {
        let mut spans = vec![("old", 9.0)];
        let ticks = [0, 10_000_000, 1_000_000, 3_000_000, 3_000_000, 7_500_000];
        assert_eq!(read(&ticks, &["world", "sky"], NS, &mut spans), Some(10.0));
        assert_eq!(spans, [("world", 2.0), ("sky", 4.5)]);
    }

    /// A pass too short to measure (its two stamps the same) is there
    /// with no time: only an end before a begin is left out.
    #[test]
    fn a_pass_too_short_to_measure_is_there_with_no_time() {
        let mut spans = Vec::new();
        let ticks = [
            0, 5_000_000, 4_000_000, 1_000_000, 7, 7, 1_000_000, 2_000_000,
        ];
        assert_eq!(read(&ticks, &["a", "b", "c"], NS, &mut spans), Some(5.0));
        assert_eq!(spans, [("b", 0.0), ("c", 1.0)]);
    }

    /// Passes of one name in a frame add up under that name, where it
    /// first came.
    #[test]
    fn passes_of_one_name_add_up() {
        let mut spans = Vec::new();
        let ticks = [
            0, 9_000_000, 0, 1_000_000, 1_000_000, 3_000_000, 3_000_000, 6_000_000,
        ];
        read(&ticks, &["shadow", "world", "shadow"], NS, &mut spans);
        assert_eq!(spans, [("shadow", 4.0), ("world", 2.0)]);
    }

    /// A span whose end is before its begin is left out, a frame whose end
    /// is before its begin took no time, and names with no stamps (or a
    /// stamp with no partner) are left out too: never a negative time.
    #[test]
    fn stamps_that_make_no_sense_never_give_a_negative_time() {
        let mut spans = Vec::new();
        let ticks = [
            8_000_000, 2_000_000, 5_000_000, 1_000_000, 1_000_000, 2_000_000, 77,
        ];
        let frame = read(&ticks, &["broken", "fine", "half", "none"], NS, &mut spans);
        assert_eq!(frame, Some(0.0));
        assert_eq!(spans, [("fine", 1.0)]);

        // Any stamps at all: whole, finite, not negative.
        let mut state = 99u64;
        let mut roll = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            state >> (state >> 59)
        };
        const NAMES: [&str; 5] = ["a", "b", "a", "c", "b"];
        for _ in 0..500 {
            let ticks: Vec<u64> = (0..roll() % 14).map(|_| roll()).collect();
            let names = &NAMES[..(roll() % 6) as usize];
            let frame = read(&ticks, names, 0.5, &mut spans);
            assert_eq!(frame.is_some(), ticks.len() >= 2);
            assert!(frame.is_none_or(|ms| ms.is_finite() && ms >= 0.0));
            assert!(spans.len() <= 3, "{spans:?}");
            for (i, (name, ms)) in spans.iter().enumerate() {
                assert!(ms.is_finite() && *ms >= 0.0, "{name}: {ms}");
                assert!(
                    spans.iter().skip(i + 1).all(|s| s.0 != *name),
                    "{name} twice"
                );
            }
        }
    }
}
