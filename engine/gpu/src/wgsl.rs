//! Shader source: one prelude of the pieces every game's WGSL wrote for
//! itself, one way to join a shader from parts, and one check that a
//! shader is valid WGSL (for tests, with no device).
//!
//! ```no_run
//! # fn f(device: &wgpu::Device) {
//! const POST: &str = "
//! @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
//!     return fullscreen(i);
//! }
//! @fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
//!     return vec4<f32>(aces(vec3<f32>(hash2(p.xy))), 1.0);
//! }";
//! let module = gpu::wgsl::module(device, "post", &[POST]);
//! # }
//! ```

/// What every shader joined by [`join`] or [`module`] starts with:
///
/// - `fullscreen(i)`: the clip position of vertex `i` of the one triangle
///   that covers the screen (draw 3 vertices); `fullscreen_uv(i)` its
///   texture coordinates, 0..1 with v down, as a texture is read.
/// - `aces(c)`: the fitted ACES film curve, 0..1.
/// - `srgb_encode(c)`, `srgb_decode(c)`: the exact sRGB transfer, both ways.
/// - `hash2(p)`: a 2D point's hash, 0..1 (Dave Hoskins' hash without sine).
/// - `value_noise(p)`: smooth value noise over the integer lattice, 0..1.
pub const PRELUDE: &str = r"
fn fullscreen(i: u32) -> vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn fullscreen_uv(i: u32) -> vec2<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec2<f32>(p.x, 1.0 - p.y);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn srgb_encode(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn srgb_decode(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((max(c, vec3<f32>(0.0)) + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn hash2(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2<f32>(1.0, 0.0));
    let c = hash2(i + vec2<f32>(0.0, 1.0));
    let d = hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}
";

/// A shader's source: [`PRELUDE`], then `parts` in order, each on lines of
/// its own.
pub fn join(parts: &[&str]) -> String {
    let mut out = String::from(PRELUDE);
    for part in parts {
        out.push('\n');
        out.push_str(part);
    }
    out
}

/// The shader module of [`join`]`(parts)`.
pub fn module(device: &wgpu::Device, label: &str, parts: &[&str]) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(join(parts).into()),
    })
}

/// Whether `source` is a valid WGSL module, with every capability a
/// device may offer (a shader that needs one is checked against the
/// device when it is made): the parse or validation error, with where it
/// is, if not. For tests: no device is needed.
pub fn check(source: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(source).map_err(|e| e.emit_to_string(source))?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map(drop)
    .map_err(|e| e.emit_to_string(source))
}
