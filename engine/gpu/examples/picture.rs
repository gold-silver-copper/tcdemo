//! No window: a 2D batch with text drawn into a picture and written as PNG.
//! `cargo run -p gpu --example picture -- out.png`
use gpu::{Gpu, Options, Paint, Painter, Picture, Rect, rgb};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "picture.png".into());
    let gpu = Gpu::headless(&Options::default())?;
    println!("adapter: {} ({:?})", gpu.adapter.name, gpu.adapter.backend);
    let picture = Picture::new(&gpu, [320, 180]);
    let mut painter = Painter::new(&gpu.device, picture.format());
    let mut paint = Paint::new(Rect::new(0.0, 0.0, 320.0, 180.0), 2.0);
    paint.rect(Rect::new(20.0, 20.0, 120.0, 60.0), rgb(0xffc040));
    paint.line((160.0, 20.0), (300.0, 80.0), 3.0, rgb(0x60c0ff));
    paint.text(20.0, 100.0, "gameta gpu", rgb(0xffffff));
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    painter.draw(
        &gpu,
        &mut encoder,
        (&picture.view, picture.size()),
        Some(rgb(0x202830)),
        &[&paint],
    );
    gpu.queue.submit([encoder.finish()]);
    let png = picture.png(&gpu)?;
    std::fs::write(&out, &png)?;
    println!("wrote {out} ({} bytes)", png.len());
    Ok(())
}
