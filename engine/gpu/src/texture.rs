//! Textures, made one way in every game: a target to draw into (and read
//! back in a later pass), or a texture holding bytes the game made.

use crate::{GpuError, error};
use wgpu::util::DeviceExt as _;

/// A 2D texture `size` pixels of `format`, `samples` per pixel, used as
/// `usage` says (`RENDER_ATTACHMENT` to draw into it, `TEXTURE_BINDING`
/// to read it in a shader), and its whole view. A size of 0 is made 1.
pub fn texture(
    device: &wgpu::Device,
    label: &str,
    [width, height]: [u32; 2],
    samples: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples.max(1),
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// A 2D texture to read in a shader holding `bytes`: `size` pixels of
/// `format`, rows top first with no padding. An error naming the sizes
/// when the bytes are not exactly the texture's, or the format is not one
/// whose texels have a size, or the size is too big to count its bytes.
pub fn texture_with(
    gpu: &crate::Gpu,
    label: &str,
    [width, height]: [u32; 2],
    format: wgpu::TextureFormat,
    bytes: &[u8],
) -> Result<wgpu::TextureView, GpuError> {
    let texel = format
        .block_copy_size(None)
        .ok_or_else(|| GpuError(format!("{label}: {format:?} has no texel size")))?;
    let want = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|n| n.checked_mul(u64::from(texel)))
        .ok_or_else(|| {
            GpuError(format!(
                "{label}: a {width}x{height} {format:?} texture is too big"
            ))
        })?;
    if bytes.len() as u64 != want || width == 0 || height == 0 {
        return Err(GpuError(format!(
            "{label}: a {width}x{height} {format:?} texture is {want} bytes, not {}",
            bytes.len()
        )));
    }
    let texture = gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytes,
    );
    gpu.check().map_err(|e| error(format!("{label}: {e}")))?;
    Ok(texture.create_view(&Default::default()))
}
