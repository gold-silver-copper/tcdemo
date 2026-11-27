//! A window drawn through wgpu: a batch of rects, lines and text. Held
//! arrows move the square at a fixed 120 Hz step, each press nudges it 20
//! pixels, Escape quits.
//! `cargo run -p gpu --example windowed`
use gpu::{Gpu, Options, Paint, Painter, Rect, Surface, rgb};
use window::{Clock, Config, Ctx, Game, Input, KeyCode, run};

#[derive(Default)]
struct Hud {
    gfx: Option<(Gpu, Surface, Painter)>,
    x: f32,
}

impl Game for Hud {
    fn open(&mut self, ctx: &mut Ctx) -> Result<(), String> {
        let (gpu, surface) = Surface::open(ctx, &Options::default())?;
        eprintln!(
            "adapter: {} ({:?}), format {:?}",
            gpu.adapter.name,
            gpu.adapter.backend,
            surface.format()
        );
        let painter = Painter::new(&gpu.device, surface.format());
        self.gfx = Some((gpu, surface, painter));
        Ok(())
    }

    fn resized(&mut self, _ctx: &mut Ctx, size: [u32; 2]) {
        if let Some((gpu, surface, _)) = &mut self.gfx
            && let Err(e) = surface.resize(gpu, size)
        {
            eprintln!("{e}");
        }
    }

    fn frame(&mut self, ctx: &mut Ctx, input: &mut Input, _dt: f32) {
        if input.key_pressed(KeyCode::Escape) {
            ctx.exit();
        }
    }

    fn step(&mut self, _ctx: &mut Ctx, input: &mut Input, dt: f32) {
        let tap = |key| 20.0 * f32::from(u8::from(input.key_pressed(key)));
        self.x += tap(KeyCode::ArrowRight) - tap(KeyCode::ArrowLeft);
        self.x += input.axis(KeyCode::ArrowRight, KeyCode::ArrowLeft) * 300.0 * dt;
    }

    fn render(&mut self, ctx: &mut Ctx, _blend: f32) -> Result<(), String> {
        let Some((gpu, surface, painter)) = &mut self.gfx else {
            return Ok(());
        };
        let Some(frame) = surface.frame(gpu)? else {
            ctx.retry_later();
            return Ok(());
        };
        let size = surface.size();
        let [w, h] = size.map(|v| v as f32);
        let mut paint = Paint::new(Rect::new(0.0, 0.0, w, h), 2.0);
        paint.rect(Rect::new(40.0 + self.x, 80.0, 120.0, 120.0), rgb(0xffc040));
        paint.outline(Rect::new(20.0, 60.0, w - 40.0, 160.0), 2.0, rgb(0x8090a0));
        paint.polyline(
            &[
                (40.0, 260.0),
                (160.0, 320.0),
                (280.0, 250.0),
                (400.0, 330.0),
            ],
            4.0,
            rgb(0x60c0ff),
        );
        paint.text(
            20.0,
            20.0,
            "gpu batch: arrows move, esc quits",
            rgb(0xffffff),
        );
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        painter.draw(
            gpu,
            &mut encoder,
            (&frame.view, size),
            Some(rgb(0x202830)),
            &[&paint],
        );
        gpu.queue.submit([encoder.finish()]);
        frame.present(gpu);
        Ok(())
    }
}

fn main() -> Result<(), String> {
    let config = Config {
        size: [640.0, 360.0],
        fixed: Some(Clock::new(120, 4)),
        ..Config::new("windowed")
    };
    run(config, Hud::default()).map(drop)
}
