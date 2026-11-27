//! The sun's view for a shadow map, one way in every game: an orthographic
//! view down the sun's line onto a ball of the world, snapped to whole
//! texels of the map so shadows do not shimmer as the ball moves with the
//! eye, and safe for a sun straight overhead (the view's up is chosen off
//! the sun's line). Depth runs 0 at the sun's side to 1 beyond the ball,
//! as a plain (not reversed) depth map is drawn (`CompareFunction::Less`).

use glam::{Mat4, Vec3};

/// A sun's view of part of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// From the world to the shadow map: x and y -1..1 across it, depth
    /// 0..1 along the sun's line.
    pub view_proj: Mat4,
    /// One texel of the map, in world units.
    pub texel: f32,
}

/// The sun's view of the ball of `radius` round `centre`, into a square
/// map `texels` a side. `toward` points at the sun. Casters up to `reach`
/// beyond the ball on the sun's side (mountains between it and the sun)
/// are in the view. Snapped to whole texels: a ball that moves by less
/// than a texel moves the map by whole texels.
pub fn sun_view(centre: Vec3, toward: Vec3, radius: f32, texels: u32, reach: f32) -> Sun {
    let toward = toward.normalize_or(Vec3::Y);
    let radius = radius.max(1e-3);
    // An up off the sun's line: +Y unless the sun is nearly overhead (or
    // under foot), then +Z.
    let up = if toward.y.abs() > 0.99 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let turn = glam::camera::rh::view::look_to_mat4(Vec3::ZERO, -toward, up);
    let texel = 2.0 * radius / texels.max(1) as f32;
    let local = turn.transform_point3(centre);
    let snapped = Vec3::new(
        (local.x / texel).round() * texel,
        (local.y / texel).round() * texel,
        local.z,
    );
    let centre = turn.inverse().transform_point3(snapped);
    let reach = reach.max(0.0);
    let from = centre + toward * (radius + reach);
    let view = glam::camera::rh::view::look_to_mat4(from, -toward, up);
    let proj = glam::camera::rh::proj::directx::orthographic(
        -radius,
        radius,
        -radius,
        radius,
        0.0,
        reach + 2.0 * radius,
    );
    Sun {
        view_proj: proj * view,
        texel,
    }
}

/// An eye's view, as the cascades cut it: from `pos` along `forward`,
/// `fov_y` radians high and `aspect` wide, from `near` on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub pos: Vec3,
    pub forward: Vec3,
    pub fov_y: f32,
    pub aspect: f32,
    pub near: f32,
}

/// The sun's views of the slices of an eye's view, cut at its near
/// distance and then at each of `splits` (distances along the view). Each
/// slice is held by the smallest ball round it (its radius rounded up to a
/// sixteenth, so it does not change with every turn); see [`sun_view`].
pub fn cascades<const N: usize>(
    seen: Seen,
    splits: [f32; N],
    toward: Vec3,
    texels: u32,
    reach: f32,
) -> [Sun; N] {
    let Seen {
        pos,
        forward,
        fov_y,
        aspect,
        near,
    } = seen;
    let forward = forward.normalize_or(Vec3::NEG_Z);
    let tan_y = (fov_y * 0.5).tan();
    // How far a far corner of the view is off its axis, per unit along it.
    let wide = tan_y * (1.0 + aspect * aspect).sqrt();
    let mut from = near;
    splits.map(|to| {
        let (zn, zf) = (from, to.max(from));
        let (rn, rf) = (zn * wide, zf * wide);
        // The smallest ball holding the slice is centred on the view's axis.
        let mid = if zf > zn {
            ((zf * zf + rf * rf - zn * zn - rn * rn) / (2.0 * (zf - zn))).clamp(zn, zf)
        } else {
            zf
        };
        let radius = ((zf - mid).powi(2) + rf * rf).sqrt();
        from = zf;
        let radius = (radius * 16.0).ceil() / 16.0;
        sun_view(pos + forward * mid, toward, radius, texels, reach)
    })
}

/// A shadow map of `layers` (one a cascade), `texels` a side: the depth
/// texture to draw each layer into and read them all in a shader.
pub struct Map {
    /// Every layer, as the shader samples them (a 2D array).
    pub all: wgpu::TextureView,
    /// Each layer, to draw into.
    pub layers: Vec<wgpu::TextureView>,
}

/// The depth texture of a shadow map: [`crate::depth::FORMAT`], drawn into
/// and read by a shader.
pub fn map(device: &wgpu::Device, label: &str, texels: u32, layers: u32) -> Map {
    let layers = layers.max(1);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: texels.max(1),
            height: texels.max(1),
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: crate::depth::FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    Map {
        all: texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        }),
        layers: (0..layers)
            .map(|layer| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect(),
    }
}
