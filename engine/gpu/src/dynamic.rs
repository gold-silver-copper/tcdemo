//! A buffer that grows with what it is given each frame: written from its
//! start, made anew (to the next power of two) only when the bytes no
//! longer fit, so a frame that draws more than the last costs one new
//! buffer, not one a frame.

/// The smallest a buffer is made (bytes).
const LEAST: u64 = 256;

/// A growing buffer of one use.
pub struct Dynamic {
    label: &'static str,
    usage: wgpu::BufferUsages,
    buffer: Option<wgpu::Buffer>,
    /// How many bytes the last write put.
    len: u64,
}

impl Dynamic {
    /// A buffer of `usage` (`VERTEX`, `INDEX`, `STORAGE`, `INDIRECT`, ...;
    /// copying into it is added). None is made until there is something
    /// to hold.
    pub fn new(label: &'static str, usage: wgpu::BufferUsages) -> Dynamic {
        Dynamic {
            label,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            buffer: None,
            len: 0,
        }
    }

    /// Writes `bytes` from the buffer's start, made anew first when they do
    /// not fit (or none was made): true when it was, and what was bound to
    /// the old one must be bound to [`Dynamic::buffer`] again. A tail of
    /// under four bytes is padded with zeros, as a copy must be whole
    /// words.
    pub fn write(&mut self, gpu: &crate::Gpu, bytes: &[u8]) -> bool {
        let len = bytes.len() as u64;
        self.len = len;
        if len == 0 {
            return false;
        }
        let padded = len.next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT);
        let made = match &self.buffer {
            Some(b) if b.size() >= padded => false,
            _ => {
                self.buffer = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(self.label),
                    size: padded.next_power_of_two().max(LEAST),
                    usage: self.usage,
                    mapped_at_creation: false,
                }));
                true
            }
        };
        if let Some(b) = &self.buffer {
            let whole = bytes.len() - bytes.len() % 4;
            let (head, tail) = bytes.split_at(whole);
            if !head.is_empty() {
                gpu.queue.write_buffer(b, 0, head);
            }
            if !tail.is_empty() {
                let mut word = [0u8; 4];
                word.get_mut(..tail.len())
                    .unwrap_or_default()
                    .copy_from_slice(tail);
                gpu.queue.write_buffer(b, whole as u64, &word);
            }
        }
        made
    }

    /// The buffer, once anything was written.
    pub fn buffer(&self) -> Option<&wgpu::Buffer> {
        self.buffer.as_ref()
    }

    /// How many bytes the last write put (what to draw or bind of it).
    pub fn len(&self) -> u64 {
        self.len
    }

    /// The last write put nothing.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}
