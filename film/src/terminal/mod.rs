//! TERMINAL COLLECTIVE: classic terminals in a dark room, lit by their own
//! screens. A raymarcher of its own (core.wgsl, shade.wgsl), one file a
//! scene (scene_NN.wgsl, each built into a shader of its own), the
//! machines in models.wgsl, and a post pass
//! (post.wgsl) for the glow, the light rays through the haze, the depth of
//! field and the demo's transitions. What the screens say is typed on the
//! CPU (tty.rs, text.rs) and handed over as a buffer each frame.
//!
//! The march runs at `FILM_SCALE` (0.5 when unset) of the picture's size.

mod keys;
mod text;
mod tty;

use gpu::Gpu;

/// The beat everything moves to (the film's bpm must match).
pub const BPM: f32 = 140.0;

/// Each scene's transition in and out (post.wgsl): 0 a plain cut,
/// 1 glitch, 2 ASCII cells, 3 the tube's power. A cut's two sides match.
const FX: [(f32, f32); 11] = [
    (0.0, 0.0), // teletype: fades up from black
    (0.0, 0.0), // teletype_wide
    (3.0, 0.0), // tek: the first tube comes on
    (0.0, 2.0), // adm3a
    (2.0, 1.0), // pet (after the VT100)
    (2.0, 0.0), // ibm
    (0.0, 2.0), // vt100
    (1.0, 0.0), // vt220
    (0.0, 1.0), // keys
    (1.0, 2.0), // wall
    (2.0, 3.0), // end: switched off to a dot
];

const SCENES: [&str; 11] = [
    include_str!("scene_00.wgsl"),
    include_str!("scene_01.wgsl"),
    include_str!("scene_02.wgsl"),
    include_str!("scene_03.wgsl"),
    include_str!("scene_04.wgsl"),
    include_str!("scene_05.wgsl"),
    include_str!("scene_06.wgsl"),
    include_str!("scene_07.wgsl"),
    include_str!("scene_08.wgsl"),
    include_str!("scene_09.wgsl"),
    include_str!("scene_10.wgsl"),
];
const CORE: &str = include_str!("core.wgsl");
const MODELS: &str = include_str!("models.wgsl");
const SHADE: &str = include_str!("shade.wgsl");
const POST: &str = include_str!("post.wgsl");

/// Scene `which`'s shader (the march's, or the post's with `tail`): the
/// core, the machines, scene 00 (with the scenes' shared helpers) and its
/// own, and the five calls the rest makes of it.
/// One scene a module keeps each small: quick to build and to run.
fn parts(which: usize, tail: &'static str) -> Vec<String> {
    let mut v: Vec<String> = vec![CORE.into(), MODELS.into()];
    let mut scenes = vec![0];
    if which != 0 {
        scenes.push(which);
    }
    v.extend(scenes.iter().filter_map(|&i| SCENES.get(i)).map(|s| String::from(*s)));
    let n = format!("{which:02}");
    v.push(format!(
        "fn map(p: vec3<f32>) -> vec2<f32> {{ return map_{n}(p); }}\n\
         fn look() -> Look {{ return look_{n}(); }}\n\
         fn screen(k: i32) -> Screen {{ return screen_{n}(k); }}\n\
         fn decal(p: vec3<f32>, m: f32) -> vec4<f32> {{ return decal_{n}(p, m); }}\n\
         fn art(k: i32, uv: vec2<f32>, px: f32) -> f32 {{ return 0.0; }}\n"
    ));
    v.push(tail.into());
    v
}

fn module(gpu: &Gpu, label: &str, parts: &[String]) -> wgpu::ShaderModule {
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    gpu::wgsl::module(&gpu.device, label, &refs)
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    res: [f32; 2],
    out: [f32; 2],
    t: f32,
    len: f32,
    scene: f32,
    bpm: f32,
    fx_in: f32,
    fx_out: f32,
    pad: [f32; 2],
}

const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

fn scale() -> f32 {
    std::env::var("FILM_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(0.5f32).clamp(0.25, 1.0)
}

/// The textures sized to the picture: the march's, the glow's, and the
/// bind groups that read them.
struct Sized {
    out: [u32; 2],
    hdr: wgpu::TextureView,
    glow: wgpu::TextureView,
    hdr_size: [u32; 2],
    glow_size: [u32; 2],
    glow_bind: wgpu::BindGroup,
    final_bind: wgpu::BindGroup,
}

struct Gfx {
    march: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    finish: wgpu::RenderPipeline,
    march_bind: wgpu::BindGroup,
    post_layout: wgpu::BindGroupLayout,
    uniform: [wgpu::Buffer; 3],
    text: wgpu::Buffer,
    sampler: wgpu::Sampler,
    dummy: wgpu::TextureView,
    sized: Option<Sized>,
}

pub struct Shader {
    which: u32,
    /// The font and the keyboards: the buffer's part that never changes.
    base: Vec<u32>,
    gfx: Option<Gfx>,
}

/// Every shot by name, in the scenes' order (scene_NN.wgsl).
pub const NAMES: [&str; 11] = ["teletype", "teletype_wide", "tek", "adm3a", "pet", "ibm", "vt100", "vt220", "keys", "wall", "end"];

/// The shot called `name`.
pub fn find(name: &str) -> Option<Box<dyn crate::stage::Scene>> {
    let which = NAMES.iter().position(|n| *n == name)? as u32;
    Some(Box::new(Shader { which, base: base(), gfx: None }))
}

/// The text buffer's part that never changes: the font and the keyboards.
fn base() -> Vec<u32> {
    let mut base = vec![0u32; tty::WORDS];
    if let Some(f) = base.get_mut(..tty::FONT_WORDS) {
        f.copy_from_slice(&tty::font());
    }
    for (slot, rows) in keys::all() {
        let start = tty::FONT_WORDS + slot * tty::GRID_WORDS;
        if let Some(dst) = base.get_mut(start..start + tty::GRID_WORDS) {
            dst.copy_from_slice(&keys::words(&rows));
        }
    }
    base
}

fn storage(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn hdr_target() -> wgpu::ColorTargetState {
    wgpu::ColorTargetState { format: HDR, blend: None, write_mask: wgpu::ColorWrites::ALL }
}

fn pass(encoder: &mut wgpu::CommandEncoder, label: &str, view: &wgpu::TextureView, pipeline: &wgpu::RenderPipeline, bind: &wgpu::BindGroup) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind, &[]);
    pass.draw(0..3, 0..1);
}

impl Gfx {
    fn uniform_buffer(gpu: &Gpu) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terminal"),
            size: std::mem::size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn post_bind(&self, gpu: &Gpu, uniform: &wgpu::Buffer, hdr: &wgpu::TextureView, glow: &wgpu::TextureView) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("terminal post"),
            layout: &self.post_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: self.text.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(hdr) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(glow) },
            ],
        })
    }

    fn resize(&mut self, gpu: &Gpu, out: [u32; 2]) {
        if self.sized.as_ref().is_some_and(|s| s.out == out) {
            return;
        }
        let k = scale();
        let hdr_size = out.map(|v| ((v as f32 * k) as u32).max(1));
        let glow_size = hdr_size.map(|v| (v / 4).max(1));
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let hdr = gpu::texture(&gpu.device, "terminal hdr", hdr_size, 1, HDR, usage);
        let glow = gpu::texture(&gpu.device, "terminal glow", glow_size, 1, HDR, usage);
        let [_, u1, u2] = &self.uniform;
        let glow_bind = self.post_bind(gpu, u1, &hdr, &self.dummy);
        let final_bind = self.post_bind(gpu, u2, &hdr, &glow);
        self.sized = Some(Sized { out, hdr, glow, hdr_size, glow_size, glow_bind, final_bind });
    }
}

impl crate::stage::Scene for Shader {
    fn open(&mut self, gpu: &Gpu, format: wgpu::TextureFormat, _size: [u32; 2]) -> Result<(), String> {
        let which = self.which as usize;
        let march_mod = module(gpu, "terminal march", &parts(which, SHADE));
        let post_mod = module(gpu, "terminal post", &parts(which, POST));
        let march_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terminal march"),
            entries: &[gpu::post::uniform(0), storage(1)],
        });
        let post_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terminal post"),
            entries: &[gpu::post::uniform(0), storage(1), gpu::post::picture(2, true), gpu::post::sampler(3), gpu::post::picture(4, true)],
        });
        let march = gpu::post::pipeline(&gpu.device, "terminal march", &march_layout, &march_mod, "fs", hdr_target());
        let glow = gpu::post::pipeline(&gpu.device, "terminal glow", &post_layout, &post_mod, "fs_glow", hdr_target());
        let finish = gpu::post::pipeline(&gpu.device, "terminal final", &post_layout, &post_mod, "fs_final", format.into());
        let uniform = [Gfx::uniform_buffer(gpu), Gfx::uniform_buffer(gpu), Gfx::uniform_buffer(gpu)];
        let text = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terminal text"),
            size: (tty::WORDS * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let [u0, _, _] = &uniform;
        let march_bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("terminal march"),
            layout: &march_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: u0.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: text.as_entire_binding() },
            ],
        });
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let dummy = gpu::texture(&gpu.device, "terminal dummy", [1, 1], 1, HDR, wgpu::TextureUsages::TEXTURE_BINDING);
        self.gfx = Some(Gfx { march, glow, finish, march_bind, post_layout, uniform, text, sampler, dummy, sized: None });
        Ok(())
    }

    fn draw(&mut self, gpu: &Gpu, target: &wgpu::TextureView, size: [u32; 2], t: f32, length: f32) -> Result<(), String> {
        let Some(g) = &mut self.gfx else { return Ok(()) };
        g.resize(gpu, size);
        let Some(s) = &g.sized else { return Ok(()) };
        let (fx_in, fx_out) = FX.get(self.which as usize).copied().unwrap_or((0.0, 0.0));
        let base = Uniform {
            res: [0.0; 2],
            out: size.map(|v| v as f32),
            t,
            len: length,
            scene: self.which as f32,
            bpm: BPM,
            fx_in,
            fx_out,
            pad: [0.0; 2],
        };
        let sizes = [s.hdr_size, s.glow_size, size];
        for (buf, res) in g.uniform.iter().zip(sizes) {
            let u = Uniform { res: res.map(|v| v as f32), ..base };
            gpu.queue.write_buffer(buf, 0, bytemuck::bytes_of(&u));
        }
        let grids = text::grids(self.which, t, 60.0 / BPM);
        let words = tty::buffer(&self.base, &grids);
        gpu.queue.write_buffer(&g.text, 0, bytemuck::cast_slice(&words));
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        pass(&mut encoder, "terminal march", &s.hdr, &g.march, &g.march_bind);
        pass(&mut encoder, "terminal glow", &s.glow, &g.glow, &s.glow_bind);
        pass(&mut encoder, "terminal final", target, &g.finish, &s.final_bind);
        gpu.queue.submit([encoder.finish()]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_scenes_shaders_compile() {
        for which in 0..super::SCENES.len() {
            for (name, tail) in [("march", super::SHADE), ("post", super::POST)] {
                let parts = super::parts(which, tail);
                let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
                if let Err(e) = gpu::wgsl::check(&gpu::wgsl::join(&refs)) {
                    panic!("scene {which} {name}: {e}");
                }
            }
        }
    }

    #[test]
    fn every_scene_has_text_that_fits_the_buffer() {
        for which in 0..super::SCENES.len() as u32 {
            for t in [0.0, 3.0, 10.0, 30.0] {
                let grids = super::text::grids(which, t, 60.0 / super::BPM);
                assert!(grids.iter().all(|(slot, _)| *slot < super::tty::GRIDS));
            }
        }
    }
}
