//! Slots on a real device: meshes drawn only once whole, a new mesh for a
//! key replacing the old only once whole, the buffer growing with every
//! mesh kept, the least lately used freed, and numbered passes. Each mesh
//! is a quad over one pixel column of an 8 x 1 picture, in its own colour;
//! the pixels say what was drawn. On a machine with no GPU each test says
//! so and passes.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::panic)]

use gpu::{Gpu, Options, Picture, Slots, Slotted, wgpu};

/// A quad over column `column` in `rgb`: four corners of x, y (clip
/// space) and r, g, b, a.
struct Quad {
    column: u32,
    corners: Vec<[f32; 6]>,
}

impl Slotted for Quad {
    type Key = u32;
    type Vertex = [f32; 6];
    fn key(&self) -> u32 {
        self.column
    }
    fn vertices(&self) -> &[[f32; 6]] {
        &self.corners
    }
}

const VERTEX: u64 = 6 * 4;
const QUAD: usize = 4 * VERTEX as usize;

fn quad(column: u32, rgb: u32) -> Quad {
    let (x0, x1) = (column as f32 / 4.0 - 1.0, (column + 1) as f32 / 4.0 - 1.0);
    let c = [16, 8, 0].map(|s| ((rgb >> s) & 0xff) as f32 / 255.0);
    let corners = [(x0, -1.0), (x1, -1.0), (x1, 1.0), (x0, 1.0)];
    let corners = corners.map(|(x, y)| [x, y, c[0], c[1], c[2], 1.0]).to_vec();
    Quad { column, corners }
}

const SHADER: &str = "
struct Out { @builtin(position) pos: vec4<f32>, @location(0) color: vec4<f32> };
@vertex fn vs(@location(0) pos: vec2<f32>, @location(1) color: vec4<f32>) -> Out {
    return Out(vec4<f32>(pos, 0.0, 1.0), color);
}
@vertex fn numbered(@location(0) pos: vec2<f32>, @location(1) color: vec4<f32>, @location(2) own: vec4<f32>) -> Out {
    return Out(vec4<f32>(pos, 0.0, 1.0), own);
}
@fragment fn fs(v: Out) -> @location(0) vec4<f32> { return v.color; }
";

struct Kit {
    gpu: Gpu,
    picture: Picture,
    plain: wgpu::RenderPipeline,
    numbered: wgpu::RenderPipeline,
}

/// A device with `features` where the adapter has them.
fn kit_with(features: wgpu::Features) -> Option<Kit> {
    let gpu = match Gpu::headless(&Options {
        optional_features: features,
        ..Options::default()
    }) {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("skipped: no GPU to test on here ({e})");
            return None;
        }
    };
    let picture = Picture::with_format(&gpu, [8, 1], wgpu::TextureFormat::Rgba8Unorm);
    let module = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
    let layout = gpu
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[],
            immediate_size: 0,
        });
    let vertices = wgpu::VertexBufferLayout {
        array_stride: VERTEX,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
    };
    let own = wgpu::VertexBufferLayout {
        array_stride: 16,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![2 => Float32x4],
    };
    let pipeline = |vs: &str, buffers: &[Option<wgpu::VertexBufferLayout>]| {
        gpu.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                vertex: wgpu::VertexState {
                    buffers,
                    entry_point: Some(vs),
                    module: &module,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    targets: &[Some(picture.format().into())],
                    entry_point: Some("fs"),
                    module: &module,
                    compilation_options: Default::default(),
                }),
                label: None,
                layout: Some(&layout),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
    };
    let plain = pipeline("vs", &[Some(vertices.clone())]);
    let numbered = pipeline("numbered", &[Some(vertices), Some(own)]);
    Some(Kit {
        gpu,
        picture,
        plain,
        numbered,
    })
}

fn kit() -> Option<Kit> {
    kit_with(wgpu::Features::INDIRECT_FIRST_INSTANCE)
}

fn slots(kit: &Kit, first: u32) -> Slots<Quad> {
    Slots::new(&kit.gpu.device, "test slots", 4, &[0, 1, 2, 0, 2, 3], first).unwrap()
}

/// The colours of the eight columns after drawing `columns` (in order) in
/// one pass over black.
fn shown(kit: &Kit, slots: &mut Slots<Quad>, columns: &[u32]) -> [u32; 8] {
    slots.begin_draws();
    let pass = slots.pass(columns.iter().copied());
    slots.finish_draws(&kit.gpu);
    render(kit, |render| {
        render.set_pipeline(&kit.plain);
        slots.draw(render, pass);
    })
}

fn render(kit: &Kit, draw: impl FnOnce(&mut wgpu::RenderPass)) -> [u32; 8] {
    let gpu = &kit.gpu;
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    {
        // Cleared to black, and kept.
        let ops = wgpu::Operations {
            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            store: wgpu::StoreOp::Store,
        };
        let target = wgpu::RenderPassColorAttachment {
            ops,
            view: &kit.picture.view,
            resolve_target: None,
            depth_slice: None,
        };
        let mut render = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(target)],
            ..Default::default()
        });
        draw(&mut render);
    }
    gpu.queue.submit([encoder.finish()]);
    let pixels = kit.picture.pixels(gpu).unwrap();
    assert_eq!(gpu.check(), Ok(()));
    std::array::from_fn(|i| {
        let p = &pixels[i * 4..i * 4 + 3];
        (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2])
    })
}

const RED: u32 = 0xff0000;
const GREEN: u32 = 0x00ff00;
const BLUE: u32 = 0x0000ff;

/// A mesh is drawn only once all its bytes arrived, a budget at a time;
/// a new mesh for a drawn key leaves the old one drawn until it is whole;
/// a mesh of the wrong size is refused.
#[test]
fn a_mesh_is_drawn_once_whole_and_replaces_the_old_one_only_then() {
    let Some(kit) = kit() else { return };
    let mut slots = slots(&kit, 2);
    slots.push(&kit.gpu, 0.0, quad(0, RED)).unwrap();
    slots.push(&kit.gpu, 1.0, quad(1, GREEN)).unwrap();
    // Less than one mesh's bytes: nothing is whole, nothing is drawn.
    assert!(slots.send(&kit.gpu, QUAD / 2).is_empty());
    assert!(!slots.has(0) && slots.is_queued(0));
    assert_eq!(shown(&kit, &mut slots, &[0, 1]), [0; 8]);
    // The rest of the first, lowest rank first.
    let whole: Vec<u32> = slots
        .send(&kit.gpu, QUAD / 2)
        .iter()
        .map(|q| q.column)
        .collect();
    assert_eq!(whole, [0]);
    let whole: Vec<u32> = slots
        .send(&kit.gpu, QUAD)
        .iter()
        .map(|q| q.column)
        .collect();
    assert_eq!(whole, [1]);
    assert_eq!(shown(&kit, &mut slots, &[0, 1])[..2], [RED, GREEN]);

    // Blue for column 0: red stays until blue is whole.
    slots.push(&kit.gpu, 0.0, quad(0, BLUE)).unwrap();
    assert!(slots.send(&kit.gpu, QUAD / 2).is_empty());
    assert_eq!(shown(&kit, &mut slots, &[0, 1])[..2], [RED, GREEN]);
    assert_eq!(slots.send(&kit.gpu, QUAD).len(), 1);
    assert_eq!(shown(&kit, &mut slots, &[0, 1])[..2], [BLUE, GREEN]);
    assert_eq!(slots.len(), 2);

    let short = Quad {
        column: 5,
        corners: vec![[0.0; 6]; 3],
    };
    let e = slots.push(&kit.gpu, 0.0, short).unwrap_err();
    assert!(e.0.contains("3 vertices"), "{e}");
    assert!(!slots.is_queued(5));
}

/// The buffer grows as meshes come, and every mesh is still drawn where it
/// was; only the keys asked for are drawn, in a pass of their own.
#[test]
fn the_buffer_grows_and_keeps_every_mesh() {
    let Some(kit) = kit() else { return };
    let mut slots = slots(&kit, 1);
    let colours = [
        RED, GREEN, BLUE, 0xffff00, 0x00ffff, 0xff00ff, 0x808080, 0xffffff,
    ];
    for (column, &rgb) in (0u32..).zip(&colours) {
        slots
            .push(&kit.gpu, column as f32, quad(column, rgb))
            .unwrap();
        // Half of them sent at once, so some grow while others wait.
        if column % 2 == 1 {
            slots.send(&kit.gpu, usize::MAX);
        }
    }
    assert_eq!(slots.len(), 8);
    let all: Vec<u32> = (0..8).collect();
    assert_eq!(shown(&kit, &mut slots, &all), colours);
    let some = shown(&kit, &mut slots, &[6, 2]);
    assert_eq!(some, [0, 0, BLUE, 0, 0, 0, 0x808080, 0]);
}

/// Over the count kept, the meshes used least lately are freed (never one
/// used in the frames kept fresh); retain frees what is not wanted; freed
/// slots are used again.
#[test]
fn the_least_lately_used_are_freed_and_their_slots_used_again() {
    let Some(kit) = kit() else { return };
    let mut slots = slots(&kit, 8);
    for column in 0..8 {
        slots.push(&kit.gpu, 0.0, quad(column, RED)).unwrap();
    }
    slots.send(&kit.gpu, usize::MAX);
    for frame in 0..4 {
        slots.next_frame();
        // Columns 0..4 are used every frame; 4..8 not since they came.
        for column in 0..4 {
            slots.touch(column);
        }
        if frame == 0 {
            // Within the frames kept fresh, nothing goes.
            assert!(slots.evict(4, 5).is_empty());
        }
    }
    let mut gone = slots.evict(4, 0);
    gone.sort_unstable();
    assert_eq!(gone, [4, 5, 6, 7]);
    assert!((0..4).all(|c| slots.has(c)) && (4..8).all(|c| !slots.has(c)));
    slots.retain(|c| c != 3);
    assert!(!slots.has(3) && slots.len() == 3);
    // Five new meshes fit in the five freed slots: no slot is lost.
    for column in 3..8 {
        slots.push(&kit.gpu, 0.0, quad(column, GREEN)).unwrap();
    }
    slots.send(&kit.gpu, usize::MAX);
    let all: Vec<u32> = (0..8).collect();
    assert_eq!(
        shown(&kit, &mut slots, &all),
        [RED, RED, RED, GREEN, GREEN, GREEN, GREEN, GREEN]
    );
}

/// In a numbered pass each draw's instance index is its place in the pass:
/// it reads its own colour from the game's instance buffer. The same on a
/// device that cannot start an indirect draw at an instance (one draw a
/// mesh there).
#[test]
fn a_numbered_pass_gives_each_draw_its_place() {
    for features in [
        wgpu::Features::INDIRECT_FIRST_INSTANCE,
        wgpu::Features::empty(),
    ] {
        let Some(kit) = kit_with(features) else {
            return;
        };
        numbered_pass(&kit);
    }
}

fn numbered_pass(kit: &Kit) {
    let mut slots = slots(kit, 4);
    for column in [1, 3, 5] {
        slots.push(&kit.gpu, 0.0, quad(column, 0xffffff)).unwrap();
    }
    slots.send(&kit.gpu, usize::MAX);
    // Instance colours: red, green, blue for draws 0, 1, 2.
    let own: Vec<u8> = [
        [1.0f32, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
    ]
    .iter()
    .flatten()
    .flat_map(|f| f.to_ne_bytes())
    .collect();
    let instances = wgpu::util::DeviceExt::create_buffer_init(
        &kit.gpu.device,
        &wgpu::util::BufferInitDescriptor {
            label: None,
            contents: &own,
            usage: wgpu::BufferUsages::VERTEX,
        },
    );
    slots.begin_draws();
    let plain = slots.pass([1]);
    // Column 4 has no mesh: it takes no place.
    let numbered = slots.pass_numbered([5, 4, 1, 3]);
    slots.finish_draws(&kit.gpu);
    assert_eq!((slots.drawn(plain), slots.drawn(numbered)), (1, 3));
    let got = render(kit, |render| {
        render.set_pipeline(&kit.numbered);
        render.set_vertex_buffer(1, instances.slice(..));
        slots.draw(render, numbered);
    });
    assert_eq!(got, [0, GREEN, 0, BLUE, 0, RED, 0, 0]);
}

/// The buffer grows no larger than the device's largest buffer: a mesh
/// with no slot left to grow into is refused, and every mesh queued before
/// it is still drawn.
#[test]
fn the_buffer_never_grows_past_the_largest_the_device_allows() {
    // A device whose largest buffer is three quads and a half: slots for 3.
    let gpu = match Gpu::headless(&Options {
        limits: gpu::Limits::Exact(Box::new(wgpu::Limits {
            max_buffer_size: 3 * QUAD as u64 + QUAD as u64 / 2,
            ..Default::default()
        })),
        ..Options::default()
    }) {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("skipped: no GPU to test on here ({e})");
            return;
        }
    };
    let mut slots: Slots<Quad> =
        Slots::new(&gpu.device, "test slots", 4, &[0, 1, 2, 0, 2, 3], 1).unwrap();
    for column in 0..3 {
        slots.push(&gpu, 0.0, quad(column, RED)).unwrap();
    }
    let e = slots.push(&gpu, 0.0, quad(3, RED)).unwrap_err();
    assert!(e.0.contains("3 slots"), "{e}");
    assert_eq!(gpu.check(), Ok(()));
    assert_eq!(slots.send(&gpu, usize::MAX).len(), 3);
    assert_eq!(gpu.check(), Ok(()));
}

/// A three-byte vertex, for slots that are not whole words.
struct Odd {
    vertices: Vec<[u8; 3]>,
}

impl Slotted for Odd {
    type Key = u32;
    type Vertex = [u8; 3];
    fn key(&self) -> u32 {
        0
    }
    fn vertices(&self) -> &[[u8; 3]] {
        &self.vertices
    }
}

/// Slots that are not whole words (a copy to the GPU is) or hold nothing
/// are refused when they are made, before any buffer: whole words of odd
/// vertices are not.
#[test]
fn slots_of_no_bytes_or_not_whole_words_are_refused() {
    let Some(kit) = kit() else { return };
    let device = &kit.gpu.device;
    let odd = Slots::<Odd>::new(device, "odd", 1, &[0, 0, 0], 2)
        .err()
        .unwrap();
    assert!(odd.0.contains("3 bytes"), "{odd}");
    let empty = Slots::<Quad>::new(device, "empty", 0, &[0, 1, 2], 2)
        .err()
        .unwrap();
    assert!(empty.0.contains("0 bytes"), "{empty}");
    // Four three-byte vertices are three words.
    assert!(Slots::<Odd>::new(device, "words", 4, &[0, 1, 2], 2).is_ok());
    assert_eq!(kit.gpu.check(), Ok(()));
}
