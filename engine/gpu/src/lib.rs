//! wgpu for gameta games that want it: one device opened the same way
//! everywhere (errors logged and kept, never panicked on), a window surface
//! that survives being lost, offscreen pictures read back as PNG, and a 2D
//! batch with fusion's 5x9 bitmap font. Each game keeps its own 3D pipelines
//! and shaders.
//!
//! Helpers any game can take: [`depth`] (one reversed-depth setup for a 3D
//! view), [`FrameClock`] (the GPU's time in a frame and
//! in each named pass), [`Budget`] (how much of its work a game draws, so
//! the GPU keeps within the frame's time), [`Times`] (frame-time numbers and an overlay line),
//! and [`Uploads`] (buffers sent a byte budget a frame). Pipelines made off
//! the drawing thread are engine/work's `Later`.
//!
//! # A frame
//!
//! ```no_run
//! # fn f(ctx: &mut window::Ctx) -> Result<(), gpu::GpuError> {
//! use gpu::{Options, Paint, Painter, Rect, Surface, rgb};
//! // In `Game::open`:
//! let (gpu, mut surface) = Surface::open(ctx, &Options::default())?;
//! let mut painter = Painter::new(&gpu.device, surface.format());
//! // In `Game::render`:
//! let Some(frame) = surface.frame(&gpu)? else {
//!     ctx.retry_later(); // hidden, lost or outdated: try again in 250 ms
//!     return Ok(());
//! };
//! let [w, h] = surface.size().map(|v| v as f32);
//! let mut paint = Paint::new(Rect::new(0.0, 0.0, w, h), 2.0);
//! paint.text(8.0, 8.0, "hello", rgb(0xffffff));
//! let mut encoder = gpu.device.create_command_encoder(&Default::default());
//! painter.draw(&gpu, &mut encoder, (&frame.view, surface.size()), Some(rgb(0x202830)), &[&paint]);
//! gpu.queue.submit([encoder.finish()]);
//! frame.present(&gpu);
//! # Ok(()) }
//! ```

pub mod batch;
mod budget;
mod clock;
pub mod depth;
mod dynamic;
pub mod pack;
mod picture;
pub mod post;
pub mod shadow;
mod slots;
mod surface;
mod texture;
mod times;
mod uploads;
pub mod wgsl;

pub use batch::{Color, Letter, Mark, Paint, Painter, Rect, Shape, rgb};
pub use budget::Budget;
pub use clock::{FrameClock, Reading};
pub use dynamic::Dynamic;
pub use picture::Picture;
pub use slots::{Slots, Slotted};
pub use surface::{Frame, Surface};
pub use texture::{texture, texture_with};
pub use times::{Stat, Times};
pub use uploads::{Upload, Uploads};
pub use wgpu;

use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq)]
pub struct GpuError(pub String);

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GpuError {}

impl From<GpuError> for String {
    fn from(e: GpuError) -> String {
        e.0
    }
}

pub(crate) fn error(e: impl std::fmt::Display) -> GpuError {
    GpuError(e.to_string())
}

/// What limits the device asks for. Asking for more than the adapter has is
/// an error naming the limit, not a quietly smaller device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Limits {
    /// wgpu's defaults (borrego).
    Default,
    /// Everything the adapter has (gunfight: nineteen storage buffers in a pass).
    Adapter,
    /// Exactly these: a game that needs more than the defaults raises them
    /// (`Limits::Exact(Box::new(wgpu::Limits { max_storage_buffers_per_shader_stage: 19, ..Default::default() }))`).
    Exact(Box<wgpu::Limits>),
}

#[derive(Clone, Debug)]
pub struct Options {
    pub label: &'static str,
    pub power: wgpu::PowerPreference,
    pub limits: Limits,
    /// Asked for where the adapter has them (gunfight's `TIMESTAMP_QUERY`).
    pub optional_features: wgpu::Features,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            label: "gameta",
            power: wgpu::PowerPreference::HighPerformance,
            limits: Limits::Default,
            optional_features: wgpu::Features::empty(),
        }
    }
}

/// The device and queue, and the first error wgpu reported since the last
/// [`Gpu::check`]. Cloning shares the device.
#[derive(Clone)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter: wgpu::AdapterInfo,
    /// Everything the adapter could do, asked for or not: its features
    /// and its limits (for a game to print, or to choose a path by).
    pub offers: wgpu::Features,
    pub offered: wgpu::Limits,
    failed: Arc<Mutex<Option<String>>>,
}

impl Gpu {
    /// A device with no window: for pictures (`--png`), tests, build machines.
    pub fn headless(options: &Options) -> Result<Gpu, GpuError> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: options.power,
            ..Default::default()
        }))
        .map_err(error)?;
        Gpu::open(&adapter, options)
    }

    pub(crate) fn open(adapter: &wgpu::Adapter, options: &Options) -> Result<Gpu, GpuError> {
        let required_limits = match &options.limits {
            Limits::Default => wgpu::Limits::default(),
            Limits::Adapter => adapter.limits(),
            Limits::Exact(limits) => (**limits).clone(),
        };
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some(options.label),
            required_features: adapter.features() & options.optional_features,
            required_limits,
            ..Default::default()
        }))
        .map_err(|e| GpuError(format!("{}: cannot open the device: {e}", options.label)))?;
        let failed = Arc::new(Mutex::new(None));
        let kept = failed.clone();
        let label = options.label;
        // wgpu's own handler panics; this one logs every error and keeps the
        // first for the next `check`, so a frame that went wrong is reported
        // by the caller and the game goes on.
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            eprintln!("{label}: gpu error: {e}");
            if let Ok(mut slot) = kept.lock() {
                slot.get_or_insert_with(|| e.to_string());
            }
        }));
        let gpu = Gpu {
            device,
            queue,
            adapter: adapter.get_info(),
            offers: adapter.features(),
            offered: adapter.limits(),
            failed,
        };
        gpu.check()?;
        Ok(gpu)
    }

    /// The first error wgpu reported since the last check, if any.
    pub fn check(&self) -> Result<(), GpuError> {
        match self.failed.lock().map_err(error)?.take() {
            Some(message) => Err(GpuError(message)),
            None => Ok(()),
        }
    }
}

/// Runs a future to its end on this thread. wgpu's native futures are ready
/// at once or after a device poll, so spinning is enough (no pollster).
pub fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::yield_now();
    }
}
