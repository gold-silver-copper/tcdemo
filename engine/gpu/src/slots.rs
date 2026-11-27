//! Many meshes of one shape in one vertex buffer: ground chunks, every one
//! the same grid with the same index list. Each mesh has a slot of its own
//! in the buffer, and each pass draws all of its meshes in one indirect
//! call, where a draw call a mesh was hundreds a pass.
//!
//! A mesh is queued, ranked as [`crate::Uploads`] ranks things (a lower
//! rank goes sooner), and sent a budget of bytes a frame; it is drawn only
//! once every byte is there. A mesh queued again for a key that is drawn
//! (new light, new data) leaves the old one drawn until the new one is
//! whole. The buffer doubles when it is full; the meshes used least lately
//! are freed by [`Slots::evict`].
//!
//! ```no_run
//! # use gpu::wgpu;
//! struct Chunk { key: (i32, i32), far: f32, vertices: Vec<[f32; 4]> }
//! impl gpu::Slotted for Chunk {
//!     type Key = (i32, i32);
//!     type Vertex = [f32; 4];
//!     fn key(&self) -> (i32, i32) { self.key }
//!     fn vertices(&self) -> &[[f32; 4]] { &self.vertices }
//! }
//! # fn f(gpu: &gpu::Gpu, slots: &mut gpu::Slots<Chunk>, chunk: Chunk, pass: &mut wgpu::RenderPass) -> Result<(), gpu::GpuError> {
//! // when a chunk is built:
//! let far = chunk.far;
//! slots.push(gpu, far, chunk)?;
//! // each frame: up to 1 MB, then what each pass draws
//! for chunk in slots.send(gpu, 1 << 20) { /* its side data is the game's */ }
//! slots.next_frame();
//! slots.begin_draws();
//! let view = slots.pass([(0, 0), (0, 1)]);
//! slots.finish_draws(gpu);
//! // in the render pass, with the game's pipeline set:
//! slots.draw(pass, view);
//! # Ok(()) }
//! ```

use crate::GpuError;
use crate::uploads::{Upload, Uploads};
use std::collections::HashMap;
use std::hash::Hash;
use wgpu::util::DeviceExt as _;

/// A mesh that fills one slot: the game's own thing (its key, its
/// vertices and whatever else it keeps), handed back when it is whole on
/// the GPU.
pub trait Slotted {
    type Key: Copy + Eq + Hash;
    /// The vertex, as the game's pipeline reads it.
    type Vertex: bytemuck::Pod;
    fn key(&self) -> Self::Key;
    /// Its vertices: exactly a slot's.
    fn vertices(&self) -> &[Self::Vertex];
}

/// A queued mesh and the slot it is being written into.
struct Pending<T> {
    slot: u32,
    what: T,
}

impl<T: Slotted> Upload for Pending<T> {
    fn parts(&self) -> impl Iterator<Item = (wgpu::BufferUsages, &[u8])> {
        let bytes = bytemuck::cast_slice(self.what.vertices());
        std::iter::once((wgpu::BufferUsages::VERTEX, bytes))
    }
}

/// A mesh that is drawn: its slot, and the last frame it was used.
struct Held {
    slot: u32,
    used: u64,
}

/// One indirect draw's arguments: an indexed draw of the shared index list
/// at a slot's first vertex.
const DRAW: u64 = std::mem::size_of::<wgpu::util::DrawIndexedIndirectArgs>() as u64;

/// A pass's draws: the first of them among the frame's, how many, and
/// whether each is numbered (its instance index is its place in the pass).
struct Pass {
    first: usize,
    count: u32,
    numbered: bool,
}

pub struct Slots<T: Slotted> {
    label: &'static str,
    /// Vertices in a slot, and its bytes.
    vertices: u32,
    slot_bytes: u64,
    buffer: wgpu::Buffer,
    /// Slots the buffer has, and the free ones.
    count: u32,
    free: Vec<u32>,
    held: HashMap<T::Key, Held>,
    queued: Uploads<Pending<T>>,
    frame: u64,
    indices: wgpu::Buffer,
    index_count: u32,
    /// The frame's draws: each mesh's first vertex, pass after pass.
    bases: Vec<i32>,
    passes: Vec<Pass>,
    indirect: crate::Dynamic,
    /// Whether an indirect draw may start at an instance other than 0.
    first_instance: bool,
}

impl<T: Slotted> Slots<T> {
    /// Slots of `vertices` vertices each, drawn with the one index list
    /// `indices`; room for `first` slots to begin with (no
    /// more than the device's largest buffer holds). An error when a slot
    /// would hold no bytes, or not whole words (4 bytes) of them.
    pub fn new(
        device: &wgpu::Device,
        label: &'static str,
        vertices: u32,
        indices: &[u32],
        first: u32,
    ) -> Result<Slots<T>, GpuError> {
        let slot_bytes = u64::from(vertices) * std::mem::size_of::<T::Vertex>() as u64;
        // A mesh goes to the GPU in whole words: a slot of part of one
        // would be written over by the slot before it, and past the end.
        if slot_bytes == 0 || !slot_bytes.is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT) {
            return Err(GpuError(format!(
                "{label}: slots of {slot_bytes} bytes ({vertices} vertices of {}): a slot holds whole words of {} bytes, and more than none",
                std::mem::size_of::<T::Vertex>(),
                wgpu::COPY_BUFFER_ALIGNMENT
            )));
        }
        // No more than the device's largest buffer holds (and at least one).
        let most = device.limits().max_buffer_size / slot_bytes.max(1);
        let first = first.min(u32::try_from(most).unwrap_or(u32::MAX)).max(1);
        Ok(Slots {
            label,
            vertices,
            slot_bytes,
            buffer: slots_buffer(device, label, u64::from(first) * slot_bytes),
            count: first,
            free: (0..first).rev().collect(),
            held: HashMap::new(),
            queued: Uploads::new(),
            frame: 0,
            indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            index_count: indices.len() as u32,
            bases: Vec::new(),
            passes: Vec::new(),
            indirect: crate::Dynamic::new(label, wgpu::BufferUsages::INDIRECT),
            first_instance: device
                .features()
                .contains(wgpu::Features::INDIRECT_FIRST_INSTANCE),
        })
    }

    /// Queues `what` at `rank` (a lower rank is sent sooner) into a slot of
    /// its own, the buffer doubling when none is free. Something already
    /// queued under its key is dropped; a mesh drawn under its key stays
    /// drawn until this one is whole. An error, and nothing queued, when
    /// its vertices are not exactly a slot's, or no slot is free and the
    /// device's largest buffer holds no more.
    pub fn push(&mut self, gpu: &crate::Gpu, rank: f32, what: T) -> Result<(), GpuError> {
        let n = what.vertices().len();
        if n != self.vertices as usize {
            return Err(GpuError(format!(
                "{}: a mesh of {n} vertices for slots of {}",
                self.label, self.vertices
            )));
        }
        let key = what.key();
        let free = &mut self.free;
        self.queued.retain(|p| {
            let stays = p.what.key() != key;
            if !stays {
                free.push(p.slot);
            }
            stays
        });
        let slot = match self.free.pop() {
            Some(slot) => slot,
            None => self.grow(gpu)?,
        };
        self.queued.queue_with(rank, Pending { slot, what });
        Ok(())
    }

    /// Doubles the buffer (its meshes copied over on the GPU), or grows it
    /// to the most slots the device's largest buffer holds, and gives one of
    /// the new slots; an error when it holds no more.
    fn grow(&mut self, gpu: &crate::Gpu) -> Result<u32, GpuError> {
        let most = gpu.device.limits().max_buffer_size / self.slot_bytes.max(1);
        let most = u32::try_from(most).unwrap_or(u32::MAX);
        let count = self.count.saturating_mul(2).min(most);
        if count <= self.count {
            return Err(GpuError(format!(
                "{}: all {} slots are taken, and the device's largest buffer holds no more",
                self.label, self.count
            )));
        }
        let grown = slots_buffer(&gpu.device, self.label, u64::from(count) * self.slot_bytes);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        // Writes queued to the old buffer land before this copy runs.
        encoder.copy_buffer_to_buffer(
            &self.buffer,
            0,
            &grown,
            0,
            u64::from(self.count) * self.slot_bytes,
        );
        gpu.queue.submit([encoder.finish()]);
        self.buffer = grown;
        self.free.extend((self.count + 1..count).rev());
        let slot = self.count;
        self.count = count;
        Ok(slot)
    }

    /// Sends up to `budget` bytes of the queue, the lowest rank first, and
    /// hands back what is now whole on the GPU and drawn from now on (the
    /// mesh it replaces, if any, freed).
    pub fn send(&mut self, gpu: &crate::Gpu, budget: usize) -> Vec<T> {
        let (buffer, slot_bytes) = (&self.buffer, self.slot_bytes);
        let whole = self.queued.feed_with(budget, |pending, at, bytes| {
            let offset = u64::from(pending.slot) * slot_bytes + at as u64;
            gpu.queue.write_buffer(buffer, offset, bytes);
        });
        whole
            .into_iter()
            .map(|Pending { slot, what }| {
                let held = Held {
                    slot,
                    used: self.frame,
                };
                if let Some(old) = self.held.insert(what.key(), held) {
                    self.free.push(old.slot);
                }
                what
            })
            .collect()
    }

    /// Ranks the queue again (the eye moved).
    pub fn rank(&mut self, mut rank: impl FnMut(&T) -> f32) {
        self.queued.rank(|p| rank(&p.what));
    }

    /// Keeps, queued and drawn, only the keys `keep` wants; the rest are
    /// freed.
    pub fn retain(&mut self, mut keep: impl FnMut(T::Key) -> bool) {
        let free = &mut self.free;
        self.queued.retain(|p| {
            let stays = keep(p.what.key());
            if !stays {
                free.push(p.slot);
            }
            stays
        });
        self.held.retain(|key, held| {
            let stays = keep(*key);
            if !stays {
                free.push(held.slot);
            }
            stays
        });
    }

    /// Whether `key` is drawn.
    pub fn has(&self, key: T::Key) -> bool {
        self.held.contains_key(&key)
    }

    /// Whether a mesh for `key` is queued.
    pub fn is_queued(&self, key: T::Key) -> bool {
        self.queued.iter().any(|p| p.what.key() == key)
    }

    /// What is queued, the lowest rank first.
    pub fn queue(&self) -> impl Iterator<Item = &T> {
        self.queued.iter().map(|p| &p.what)
    }

    /// The keys drawn.
    pub fn keys(&self) -> impl Iterator<Item = T::Key> + '_ {
        self.held.keys().copied()
    }

    /// How many meshes are drawn.
    pub fn len(&self) -> usize {
        self.held.len()
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Begins a frame: what is used from now on is used in it.
    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    /// Marks `key` used this frame.
    pub fn touch(&mut self, key: T::Key) {
        if let Some(held) = self.held.get_mut(&key) {
            held.used = self.frame;
        }
    }

    /// Frees the meshes used least lately while more than `keep` are
    /// drawn, never one used in the last `fresh` frames (0: this frame);
    /// gives back the keys freed.
    pub fn evict(&mut self, keep: usize, fresh: u64) -> Vec<T::Key> {
        if self.held.len() <= keep {
            return Vec::new();
        }
        let mut ages: Vec<u64> = self.held.values().map(|h| h.used).collect();
        ages.sort_unstable();
        let floor = self.frame.saturating_sub(fresh);
        let cut = ages
            .get(self.held.len() - keep)
            .copied()
            .unwrap_or(0)
            .min(floor);
        let mut gone = Vec::new();
        let free = &mut self.free;
        self.held.retain(|key, held| {
            let stays = held.used >= cut;
            if !stays {
                free.push(held.slot);
                gone.push(*key);
            }
            stays
        });
        gone
    }

    /// Forgets the frame's draws, to lay them out again.
    pub fn begin_draws(&mut self) {
        self.bases.clear();
        self.passes.clear();
    }

    /// Lays out a pass that draws the drawn ones of `keys`, in order; gives
    /// the pass's number for [`Slots::draw`].
    pub fn pass(&mut self, keys: impl IntoIterator<Item = T::Key>) -> usize {
        self.lay_out(keys, false)
    }

    /// As [`Slots::pass`], each draw numbered: its instance index is its
    /// place among the pass's draws (0, 1, 2...), to read its own data
    /// from an instance buffer the game binds.
    pub fn pass_numbered(&mut self, keys: impl IntoIterator<Item = T::Key>) -> usize {
        self.lay_out(keys, true)
    }

    fn lay_out(&mut self, keys: impl IntoIterator<Item = T::Key>, numbered: bool) -> usize {
        let first = self.bases.len();
        for key in keys {
            if let Some(held) = self.held.get(&key) {
                self.bases
                    .push(held.slot.saturating_mul(self.vertices) as i32);
            }
        }
        self.passes.push(Pass {
            first,
            count: (self.bases.len() - first) as u32,
            numbered,
        });
        self.passes.len() - 1
    }

    /// Sends the frame's draws (once a frame, after laying out its passes).
    pub fn finish_draws(&mut self, gpu: &crate::Gpu) {
        let mut args = Vec::with_capacity(self.bases.len() * DRAW as usize);
        for pass in &self.passes {
            let bases = self.bases.iter().skip(pass.first).take(pass.count as usize);
            for (n, &base_vertex) in bases.enumerate() {
                let draw = wgpu::util::DrawIndexedIndirectArgs {
                    index_count: self.index_count,
                    instance_count: 1,
                    first_index: 0,
                    base_vertex,
                    first_instance: if pass.numbered { n as u32 } else { 0 },
                };
                args.extend_from_slice(draw.as_bytes());
            }
        }
        self.indirect.write(gpu, &args);
    }

    /// The one index list every slot is drawn with (a `Uint32` buffer), for
    /// meshes of the same grid kept elsewhere.
    pub fn indices(&self) -> &wgpu::Buffer {
        &self.indices
    }

    /// How many meshes pass `pass` draws.
    pub fn drawn(&self, pass: usize) -> u32 {
        self.passes.get(pass).map_or(0, |p| p.count)
    }

    /// Draws pass `pass` into `render` (the game's pipeline and other
    /// bindings set; the slots take vertex buffer 0 and the index buffer):
    /// one indirect call, or, for a numbered pass on a device without
    /// indirect first instances, one draw a mesh.
    pub fn draw(&self, render: &mut wgpu::RenderPass, pass: usize) {
        let (Some(p), Some(indirect)) = (self.passes.get(pass), self.indirect.buffer()) else {
            return;
        };
        if p.count == 0 {
            return;
        }
        render.set_vertex_buffer(0, self.buffer.slice(..));
        render.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        if !p.numbered || self.first_instance {
            render.multi_draw_indexed_indirect(indirect, p.first as u64 * DRAW, p.count);
            return;
        }
        let bases = self.bases.iter().skip(p.first).take(p.count as usize);
        for (n, &base) in (0u32..).zip(bases) {
            render.draw_indexed(0..self.index_count, base, n..n + 1);
        }
    }
}

/// A vertex buffer of `size` bytes of slots.
fn slots_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::VERTEX
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}
