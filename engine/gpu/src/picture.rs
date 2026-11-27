//! An offscreen picture: drawn like a window's image, read back as RGBA or
//! PNG. One copy of what fusion (`ui/gpu.rs:298-360`), gunfight
//! (`draw/src/lib.rs:451-503`) and borrego (`offscreen.rs:436-490`) each wrote.

use crate::{Gpu, GpuError, error};

/// An offscreen image to draw into, then read back.
pub struct Picture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    size: [u32; 2],
}

impl Picture {
    /// An sRGB RGBA picture, so its bytes are what a screen would show.
    /// Sizes below 1 are raised to 1.
    pub fn new(gpu: &Gpu, size: [u32; 2]) -> Picture {
        Picture::with_format(gpu, size, wgpu::TextureFormat::Rgba8UnormSrgb)
    }

    /// A picture in `format` (draw what a game draws to its window). Its
    /// [`Picture::pixels`] are that format's bytes; [`Picture::png`] needs
    /// `Rgba8Unorm` or `Rgba8UnormSrgb`.
    pub fn with_format(gpu: &Gpu, size: [u32; 2], format: wgpu::TextureFormat) -> Picture {
        let [width, height] = size.map(|v| v.max(1));
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Picture {
            texture,
            view,
            size: [width, height],
        }
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.texture.format()
    }

    /// The picture's bytes, rows top first, without the copy's row padding;
    /// waits for the GPU.
    pub fn pixels(&self, gpu: &Gpu) -> Result<Vec<u8>, GpuError> {
        read_back(gpu, &self.texture, self.size)
    }

    /// The picture as a PNG file's bytes.
    pub fn png(&self, gpu: &Gpu) -> Result<Vec<u8>, GpuError> {
        png(gpu, &self.texture, self.size)
    }
}

/// A texture's PNG file bytes (`Rgba8Unorm` or `Rgba8UnormSrgb` only).
pub(crate) fn png(
    gpu: &Gpu,
    texture: &wgpu::Texture,
    [w, h]: [u32; 2],
) -> Result<Vec<u8>, GpuError> {
    use wgpu::TextureFormat::{Rgba8Unorm, Rgba8UnormSrgb};
    if !matches!(texture.format(), Rgba8Unorm | Rgba8UnormSrgb) {
        return Err(GpuError(format!(
            "a PNG needs RGBA bytes, not {:?}",
            texture.format()
        )));
    }
    window::png::encode(w, h, &read_back(gpu, texture, [w, h])?).map_err(GpuError)
}

/// A texture's bytes, rows top first, without the copy's row padding; waits for the GPU.
pub(crate) fn read_back(
    gpu: &Gpu,
    texture: &wgpu::Texture,
    size: [u32; 2],
) -> Result<Vec<u8>, GpuError> {
    let [width, height] = size;
    let texel = texture.format().block_copy_size(None).ok_or_else(|| {
        GpuError(format!(
            "{:?} pictures cannot be read back",
            texture.format()
        ))
    })?;
    let row = width * texel;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = row.div_ceil(align) * align;
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(padded) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    let index = gpu.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.map_async(wgpu::MapMode::Read, .., move |r| {
        let _ = tx.send(r);
    });
    gpu.device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(index),
            timeout: None,
        })
        .map_err(error)?;
    rx.recv().map_err(error)?.map_err(error)?;
    let bytes = buffer.get_mapped_range(..).map_err(error)?;
    let rgba = bytes
        .chunks(padded as usize)
        .flat_map(|line| line.get(..row as usize).unwrap_or_default())
        .copied()
        .collect();
    drop(bytes);
    buffer.unmap();
    gpu.check()?;
    Ok(rgba)
}
