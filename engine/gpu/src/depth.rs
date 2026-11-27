//! Depth for a 3D view, set up one way in every game: reversed 32-bit
//! float depth with the far plane at infinity. The near plane is depth 1
//! and the horizon 0, so the float's precision goes where the distance is:
//! a surface a few millimetres off another stays in front of it tens of
//! kilometres away (shapes/mesh's `lift`). What still fights for depth is
//! two faces in one plane, which a mesh check finds.
//!
//! ```no_run
//! # fn f(device: &wgpu::Device, fov: f32, aspect: f32, view: glam::Mat4) {
//! let proj = gpu::depth::projection(fov, aspect, 0.05);
//! let view_proj = proj * view;
//! let depth = gpu::depth::texture(device, [1280, 720], 4, wgpu::TextureUsages::empty());
//! // A pipeline: depth_stencil: Some(gpu::depth::state(true, gpu::depth::NEARER)),
//! // A pass: depth_stencil_attachment: Some(gpu::depth::cleared(&depth)),
//! # }
//! ```

/// The depth texture's format.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The depth of nothing (infinitely far): what a pass clears to.
pub const CLEAR: f32 = 0.0;

/// The nearer surface wins.
pub const NEARER: wgpu::CompareFunction = wgpu::CompareFunction::Greater;

/// The nearer surface or one at the same depth wins: a second pass over
/// what is drawn, or the sky at infinity where nothing is.
pub const NEARER_OR_SAME: wgpu::CompareFunction = wgpu::CompareFunction::GreaterEqual;

/// A view's projection (right-handed, looking down -z): `fov_y` radians
/// high, `aspect` wide over high, depth 1 at `near` and 0 at infinity.
pub fn projection(fov_y: f32, aspect: f32, near: f32) -> glam::Mat4 {
    glam::camera::rh::proj::directx::perspective_infinite_reverse(fov_y, aspect, near)
}

/// A pipeline's depth test: whether it writes depth, and which surface
/// wins ([`NEARER`], [`NEARER_OR_SAME`]).
pub fn state(write: bool, compare: wgpu::CompareFunction) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: FORMAT,
        depth_write_enabled: Some(write),
        depth_compare: Some(compare),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

/// A depth texture `size` pixels, of `samples` per pixel, drawn into and
/// used besides as `usage` says (`TEXTURE_BINDING` to read it in a shader).
pub fn texture(
    device: &wgpu::Device,
    [width, height]: [u32; 2],
    samples: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// A pass's depth attachment: `view` cleared to [`CLEAR`] and kept.
pub fn cleared(view: &wgpu::TextureView) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load: wgpu::LoadOp::Clear(CLEAR),
            store: wgpu::StoreOp::Store,
        }),
        stencil_ops: None,
    }
}
