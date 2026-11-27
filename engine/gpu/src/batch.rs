//! A 2D batch: coloured rectangles and triangles in pixels, in clip batches
//! (fusion's `Paint`), drawn into any view: a whole UI, or a HUD over a 3D frame.

use wgpu::util::DeviceExt as _;
use window::font;

/// A rectangle in pixels, from its top-left corner.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect {
            x,
            y,
            w: w.max(0.0),
            h: h.max(0.0),
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// The part of both, empty if they don't meet.
    pub fn intersect(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Rect::new(
            x,
            y,
            self.right().min(o.right()) - x,
            self.bottom().min(o.bottom()) - y,
        )
    }

    pub fn shrink(&self, by: f32) -> Rect {
        Rect::new(
            self.x + by,
            self.y + by,
            self.w - 2.0 * by,
            self.h - 2.0 * by,
        )
    }

    /// Cuts `h` pixels off the top and returns them.
    pub fn take_top(&mut self, h: f32) -> Rect {
        let h = h.min(self.h);
        let top = Rect::new(self.x, self.y, self.w, h);
        self.y += h;
        self.h -= h;
        top
    }

    pub fn take_bottom(&mut self, h: f32) -> Rect {
        let h = h.min(self.h);
        self.h -= h;
        Rect::new(self.x, self.y + self.h, self.w, h)
    }

    pub fn take_left(&mut self, w: f32) -> Rect {
        let w = w.min(self.w);
        let left = Rect::new(self.x, self.y, w, self.h);
        self.x += w;
        self.w -= w;
        left
    }

    pub fn take_right(&mut self, w: f32) -> Rect {
        let w = w.min(self.w);
        self.w -= w;
        Rect::new(self.x + self.w, self.y, w, self.h)
    }
}

/// An sRGB colour as `0xRRGGBB`, and its opacity.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color {
    pub rgb: u32,
    pub alpha: f32,
}

pub const fn rgb(rgb: u32) -> Color {
    Color { rgb, alpha: 1.0 }
}

impl Color {
    pub fn with_alpha(self, alpha: f32) -> Color {
        Color { alpha, ..self }
    }

    /// Halfway (or `t` of the way) to `other`. Past either end (`t` under
    /// 0 or over 1) each channel stops at black or at full.
    pub fn mix(self, other: Color, t: f32) -> Color {
        let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as f32;
        let m = |s| {
            let mixed = ch(self.rgb, s) + (ch(other.rgb, s) - ch(self.rgb, s)) * t;
            mixed.round().clamp(0.0, 255.0) as u32
        };
        Color {
            rgb: (m(16) << 16) | (m(8) << 8) | m(0),
            alpha: self.alpha + (other.alpha - self.alpha) * t,
        }
    }

    /// sRGB-encoded RGBA in 0..=1: what a screen shows.
    pub fn encoded(self) -> [f32; 4] {
        let ch = |s: u32| ((self.rgb >> s) & 0xFF) as f32 / 255.0;
        [ch(16), ch(8), ch(0), self.alpha]
    }

    /// Linear-light RGBA, which an sRGB target encodes back on write.
    pub fn linear(self) -> [f32; 4] {
        linear(self.encoded())
    }
}

/// Decodes sRGB-encoded RGBA to linear light (alpha stays).
fn linear([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    let ch = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [ch(r), ch(g), ch(b), a]
}

/// What a mark is: a rectangle from its top-left corner (x0, y0) to its
/// bottom-right (x1, y1), in whole pixels, or a triangle on three points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Rect([f32; 4]),
    Tri([[f32; 2]; 3]),
}

/// One thing a paint draws: a shape in an sRGB-encoded colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub shape: Shape,
    pub color: [f32; 4],
}

impl Mark {
    /// Its corners: a rectangle's four, a triangle's three.
    pub fn corners(&self) -> impl Iterator<Item = [f32; 2]> {
        let pts = match self.shape {
            Shape::Rect([x0, y0, x1, y1]) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(Some),
            Shape::Tri([a, b, c]) => [Some(a), Some(b), Some(c), None],
        };
        pts.into_iter().flatten()
    }
}

/// Marks drawn under one clip rectangle: `marks[start..end]`.
#[derive(Clone, Copy, Debug)]
pub struct Batch {
    pub clip: Rect,
    pub start: usize,
    pub end: usize,
}

/// A game's own letters for [`Paint::text`]: draws `c` into the bitmap
/// font's cell at (x, top) (`top` is the letter's top row, a dot under the
/// line's top) and returns true, or returns false to leave the character to
/// the bitmap font. Every letter keeps the bitmap font's cell, so widths,
/// fits and wraps do not change.
pub type Letter = fn(paint: &mut Paint, x: f32, top: f32, c: char, color: Color) -> bool;

/// What a frame draws, in order: marks in clip batches.
#[derive(Default)]
pub struct Paint {
    pub marks: Vec<Mark>,
    pub batches: Vec<Batch>,
    clips: Vec<Rect>,
    /// The size of a font dot in pixels.
    pub dot: f32,
    /// The game's own letters, tried before the bitmap font's.
    pub letter: Option<Letter>,
    /// The smallest dot any text was drawn at (infinite: none was): what a
    /// test of "no text under this size" reads.
    pub smallest_text: f32,
}

impl Paint {
    pub fn new(screen: Rect, dot: f32) -> Paint {
        Paint {
            marks: Vec::new(),
            batches: Vec::new(),
            clips: vec![screen],
            dot: dot.max(1.0),
            letter: None,
            smallest_text: f32::INFINITY,
        }
    }

    /// The clip in force: the screen, or the innermost pushed clip.
    pub fn clip(&self) -> Rect {
        self.clips.last().copied().unwrap_or_default()
    }

    /// Clips everything drawn until the matching [`Paint::pop_clip`] to `r`
    /// (inside the clip already in force).
    pub fn push_clip(&mut self, r: Rect) {
        let r = r.intersect(&self.clip());
        self.clips.push(r);
    }

    pub fn pop_clip(&mut self) {
        if self.clips.len() > 1 {
            self.clips.pop();
        }
    }

    fn mark(&mut self, shape: Shape, color: Color) {
        let clip = self.clip();
        let start = self.marks.len();
        match self.batches.last_mut() {
            Some(b) if b.clip == clip && b.end == start => b.end += 1,
            _ => self.batches.push(Batch {
                clip,
                start,
                end: start + 1,
            }),
        }
        self.marks.push(Mark {
            shape,
            color: color.encoded(),
        });
    }

    fn tri(&mut self, pts: [[f32; 2]; 3], color: Color) {
        self.mark(Shape::Tri(pts), color);
    }

    fn quad(&mut self, [a, b, c, d]: [[f32; 2]; 4], color: Color) {
        self.tri([a, b, c], color);
        self.tri([a, c, d], color);
    }

    /// A filled rectangle, snapped to whole pixels so edges stay sharp.
    pub fn rect(&mut self, r: Rect, color: Color) {
        let (x0, y0, x1, y1) = (
            r.x.round(),
            r.y.round(),
            r.right().round(),
            r.bottom().round(),
        );
        let seen = r.intersect(&self.clip());
        if x1 > x0 && y1 > y0 && seen.w > 0.0 && seen.h > 0.0 {
            self.mark(Shape::Rect([x0, y0, x1, y1]), color);
        }
    }

    /// A filled convex polygon through `pts`, in order.
    pub fn poly(&mut self, pts: &[(f32, f32)], color: Color) {
        let Some(&(x0, y0)) = pts.first() else {
            return;
        };
        for pair in pts.get(1..).unwrap_or_default().windows(2) {
            if let [(x1, y1), (x2, y2)] = pair {
                self.tri([[x0, y0], [*x1, *y1], [*x2, *y2]], color);
            }
        }
    }

    /// A filled circle of radius `r` around `c`.
    pub fn disc(&mut self, c: (f32, f32), r: f32, color: Color) {
        self.arc(c, 0.0, r, 0.0, std::f32::consts::TAU, color);
    }

    /// A ring's piece between radii `r0` and `r1` around `c`, from angle
    /// `a0` to `a1` (radians, clockwise on screen from 3 o'clock).
    pub fn arc(&mut self, c: (f32, f32), r0: f32, r1: f32, a0: f32, a1: f32, color: Color) {
        if r1 <= 0.0 {
            return;
        }
        let n = (((a1 - a0).abs() * r1 / 5.0) as usize).clamp(3, 240);
        let at = |r: f32, a: f32| [c.0 + r * a.cos(), c.1 + r * a.sin()];
        for i in 0..n {
            let t0 = a0 + (a1 - a0) * i as f32 / n as f32;
            let t1 = a0 + (a1 - a0) * (i + 1) as f32 / n as f32;
            if r0 <= 0.0 {
                self.tri([[c.0, c.1], at(r1, t0), at(r1, t1)], color);
            } else {
                self.quad([at(r0, t0), at(r1, t0), at(r1, t1), at(r0, t1)], color);
            }
        }
    }

    /// A rectangle's outline, `w` pixels thick, inside it.
    pub fn outline(&mut self, r: Rect, w: f32, color: Color) {
        self.rect(Rect::new(r.x, r.y, r.w, w), color);
        self.rect(Rect::new(r.x, r.bottom() - w, r.w, w), color);
        self.rect(Rect::new(r.x, r.y + w, w, r.h - 2.0 * w), color);
        self.rect(Rect::new(r.right() - w, r.y + w, w, r.h - 2.0 * w), color);
    }

    /// A straight line `w` pixels wide.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), w: f32, color: Color) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len <= 0.0 {
            return;
        }
        let (nx, ny) = (-dy / len * w / 2.0, dx / len * w / 2.0);
        self.quad(
            [
                [a.0 + nx, a.1 + ny],
                [b.0 + nx, b.1 + ny],
                [b.0 - nx, b.1 - ny],
                [a.0 - nx, a.1 - ny],
            ],
            color,
        );
    }

    /// Joined lines through `pts`.
    pub fn polyline(&mut self, pts: &[(f32, f32)], w: f32, color: Color) {
        for pair in pts.windows(2) {
            if let [a, b] = pair {
                self.line(*a, *b, w, color);
            }
        }
    }

    /// How far a character moves the pen, in pixels: every letter keeps the
    /// bitmap font's cell.
    fn advance(&self) -> f32 {
        font::ADVANCE as f32 * self.dot
    }

    /// The width of `text` in pixels.
    pub fn text_width(&self, text: &str) -> f32 {
        text.chars().map(|_| self.advance()).sum()
    }

    /// The height of a line of text in pixels.
    pub fn line_height(&self) -> f32 {
        font::LINE as f32 * self.dot
    }

    /// Draws `text` with its top-left corner at (x, y), vertically centred in
    /// a line; returns where the next character would go.
    pub fn text(&mut self, x: f32, y: f32, text: &str, color: Color) -> f32 {
        let d = self.dot;
        if !text.is_empty() {
            self.smallest_text = self.smallest_text.min(d);
        }
        let (x, top) = (x.round(), (y + d).round());
        let clip = self.clip();
        let mut at = x;
        for c in text.chars() {
            let step = self.advance();
            let cell = Rect::new(at, top - d, step, (font::H + 1) as f32 * d);
            let seen = cell.intersect(&clip).w > 0.0 && cell.intersect(&clip).h > 0.0;
            let letter = self.letter;
            if seen && !letter.is_some_and(|f| f(self, at, top, c, color)) {
                for (row, col, len) in font::runs(c) {
                    self.rect(
                        Rect::new(at + col as f32 * d, top + row as f32 * d, len as f32 * d, d),
                        color,
                    );
                }
            }
            at += step;
        }
        at
    }

    /// `text` cut to fit `w` pixels, with `~` marking the cut.
    pub fn fit(&self, text: &str, w: f32) -> String {
        if self.text_width(text) <= w {
            return text.to_string();
        }
        let room = w - self.advance();
        let mut cut = String::new();
        let mut used = 0.0;
        for c in text.chars() {
            used += self.advance();
            if used > room {
                break;
            }
            cut.push(c);
        }
        if w >= self.advance() {
            cut.push('~');
        }
        cut
    }
}

const SHADER: &str = r"
override srgb: bool = false;
struct Out { @builtin(position) pos: vec4<f32>, @location(0) color: vec4<f32> };
fn out(pos: vec2<f32>, color: vec4<f32>) -> Out {
    // An sRGB target encodes what is written to it: it is given linear light.
    let c = select(color.rgb, srgb_decode(color.rgb), srgb);
    return Out(vec4<f32>(pos, 0.0, 1.0), vec4<f32>(c, color.a));
}
// A rectangle (x0, y0, x1, y1 in clip space) as two triangles: corners
// a b c and a c d, a top left and going round.
@vertex fn rect(@builtin(vertex_index) i: u32, @location(0) r: vec4<f32>, @location(1) color: vec4<f32>) -> Out {
    let right = i == 1u || i == 2u || i == 4u;
    let low = i == 2u || i == 4u || i == 5u;
    return out(vec2<f32>(select(r.x, r.z, right), select(r.y, r.w, low)), color);
}
@vertex fn tri(@location(0) pos: vec2<f32>, @location(1) color: vec4<f32>) -> Out {
    return out(pos, color);
}
@fragment fn fs(v: Out) -> @location(0) vec4<f32> { return v.color; }
";

/// A rectangle's bytes on the GPU: its corners (four floats) and its
/// colour (four bytes).
const RECT: usize = 4 * 4 + 4;
/// A triangle corner's bytes: two floats and the colour's four bytes.
const CORNER: usize = 2 * 4 + 4;

/// A run of marks of one kind under one clip: what one draw call draws.
struct Run {
    clip: Rect,
    rects: bool,
    /// Instances for rectangles, vertices for triangles.
    range: std::ops::Range<u32>,
}

/// The pipelines that draw [`Paint`]s into views of one format, and the
/// buffers they draw from, kept and grown from frame to frame. On an sRGB
/// format the shader decodes each colour and the target encodes it again;
/// on any other the colour is written as it is, so both show the same.
pub struct Painter {
    rect: wgpu::RenderPipeline,
    tri: wgpu::RenderPipeline,
    rects: Kept,
    tris: Kept,
    /// This frame's bytes for each, and its runs, kept to be filled again.
    bytes: (Vec<u8>, Vec<u8>),
    runs: Vec<Run>,
    srgb: bool,
}

impl Painter {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Painter {
        let module = crate::wgsl::module(device, "2d", &[SHADER]);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("2d"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let srgb = [("srgb", if format.is_srgb() { 1.0 } else { 0.0 })];
        let pipeline = |vs: &str, layout_of: wgpu::VertexBufferLayout| {
            let options = wgpu::PipelineCompilationOptions {
                constants: &srgb,
                ..Default::default()
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vs),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    compilation_options: options.clone(),
                    buffers: &[Some(layout_of)],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: options,
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let rect = pipeline(
            "rect",
            wgpu::VertexBufferLayout {
                array_stride: RECT as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Unorm8x4],
            },
        );
        let tri = pipeline(
            "tri",
            wgpu::VertexBufferLayout {
                array_stride: CORNER as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4],
            },
        );
        Painter {
            rect,
            tri,
            rects: Kept::new("2d rects"),
            tris: Kept::new("2d triangles"),
            bytes: (Vec::new(), Vec::new()),
            runs: Vec::new(),
            srgb: format.is_srgb(),
        }
    }

    /// The bytes the last [`Painter::draw`] sent to the GPU.
    pub fn sent(&self) -> usize {
        self.bytes.0.len() + self.bytes.1.len()
    }

    /// Records drawing `layers` in order into `view` (`size` pixels), over
    /// `clear` or over what is there.
    pub fn draw(
        &mut self,
        gpu: &crate::Gpu,
        encoder: &mut wgpu::CommandEncoder,
        (view, size): (&wgpu::TextureView, [u32; 2]),
        clear: Option<Color>,
        layers: &[&Paint],
    ) {
        let [w, h] = size.map(|v| v.max(1) as f32);
        let to_clip = |[x, y]: [f32; 2]| [x / w * 2.0 - 1.0, 1.0 - y / h * 2.0];
        let (rects, tris) = (&mut self.bytes.0, &mut self.bytes.1);
        rects.clear();
        tris.clear();
        self.runs.clear();
        for paint in layers {
            for batch in &paint.batches {
                let marks = paint.marks.get(batch.start..batch.end).unwrap_or_default();
                for mark in marks {
                    let color = mark
                        .color
                        .map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                    let (is_rect, at) = match mark.shape {
                        Shape::Rect([x0, y0, x1, y1]) => {
                            let ([x0, y0], [x1, y1]) = (to_clip([x0, y0]), to_clip([x1, y1]));
                            for f in [x0, y0, x1, y1] {
                                rects.extend(f.to_ne_bytes());
                            }
                            rects.extend(color);
                            (true, rects.len() / RECT)
                        }
                        Shape::Tri(pts) => {
                            for [x, y] in pts.map(to_clip) {
                                tris.extend(x.to_ne_bytes());
                                tris.extend(y.to_ne_bytes());
                                tris.extend(color);
                            }
                            (false, tris.len() / CORNER)
                        }
                    };
                    let (at, step) = (at as u32, if is_rect { 1 } else { 3 });
                    match self.runs.last_mut() {
                        Some(r) if r.clip == batch.clip && r.rects == is_rect => {
                            r.range.end = at;
                        }
                        _ => self.runs.push(Run {
                            clip: batch.clip,
                            rects: is_rect,
                            range: at - step..at,
                        }),
                    }
                }
            }
        }
        self.rects.fill(gpu, encoder, rects);
        self.tris.fill(gpu, encoder, tris);
        let load = match clear {
            Some(c) => {
                let c = if self.srgb { c.linear() } else { c.encoded() };
                let [r, g, b, a] = c.map(f64::from);
                wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a })
            }
            None => wgpu::LoadOp::Load,
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("2d"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        let screen = Rect::new(0.0, 0.0, w, h);
        // The kind the pass is set up for: its pipeline and buffer change
        // only when the kind does.
        let mut set = None;
        for run in &self.runs {
            let c = run.clip.intersect(&screen);
            let (x, y) = (c.x.floor().max(0.0) as u32, c.y.floor().max(0.0) as u32);
            let cw = (c.right().ceil() as u32).min(size[0]).saturating_sub(x);
            let ch = (c.bottom().ceil() as u32).min(size[1]).saturating_sub(y);
            if cw == 0 || ch == 0 {
                continue;
            }
            if set != Some(run.rects) {
                let (pipeline, kept) = if run.rects {
                    (&self.rect, &self.rects)
                } else {
                    (&self.tri, &self.tris)
                };
                let Some(buffer) = &kept.buffer else { continue };
                pass.set_pipeline(pipeline);
                pass.set_vertex_buffer(0, buffer.slice(..));
                set = Some(run.rects);
            }
            pass.set_scissor_rect(x, y, cw, ch);
            if run.rects {
                pass.draw(0..6, run.range.clone());
            } else {
                pass.draw(run.range.clone(), 0..1);
            }
        }
    }
}

/// A vertex buffer kept from draw to draw, grown when a draw's bytes do
/// not fit. A draw's bytes reach it by a copy recorded in the draw's
/// encoder, ahead of its pass: copies and passes run in the order they
/// were recorded, so each pass reads its own draw's bytes however many
/// draws come before a submit (a queue write would land before them all,
/// and the last would show in every pass).
struct Kept {
    label: &'static str,
    buffer: Option<wgpu::Buffer>,
}

impl Kept {
    fn new(label: &'static str) -> Kept {
        Kept {
            label,
            buffer: None,
        }
    }

    /// Records copying `bytes` (whole words) to the buffer's start.
    fn fill(&mut self, gpu: &crate::Gpu, encoder: &mut wgpu::CommandEncoder, bytes: &[u8]) {
        let len = bytes.len() as u64;
        if len == 0 {
            return;
        }
        if self.buffer.as_ref().is_none_or(|b| b.size() < len) {
            self.buffer = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: len.next_power_of_two().max(256),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(buffer) = &self.buffer {
            let from = gpu
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(self.label),
                    contents: bytes,
                    usage: wgpu::BufferUsages::COPY_SRC,
                });
            encoder.copy_buffer_to_buffer(&from, 0, buffer, 0, len);
        }
    }
}
