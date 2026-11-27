//! A window's surface, or, in a scripted run without a window
//! ([`window::script`]), an offscreen picture the game draws into the same
//! way, saved as PNG when the script asks. Window part merged from borrego (`app.rs:173-373`: configure
//! checked in an error scope, suboptimal presented then reconfigured, lost
//! surface recreated with the old one dropped first) and fusion/gunfight (an
//! sRGB format the surface offers, errors kept, frames skipped while hidden).

use crate::{Gpu, GpuError, Options, block_on, error};
use std::sync::Arc;
use window::winit::event_loop::OwnedDisplayHandle;
use window::winit::window::Window;

pub struct Surface {
    target: Target,
    view_format: wgpu::TextureFormat,
}

enum Target {
    Window {
        window: Arc<Window>,
        /// To wait for the frames in flight before the swapchain goes (drop).
        device: wgpu::Device,
        instance: wgpu::Instance,
        /// `None` only while a lost surface is replaced.
        surface: Option<wgpu::Surface<'static>>,
        config: wgpu::SurfaceConfiguration,
        reconfigure: bool,
    },
    Offscreen {
        texture: wgpu::Texture,
        shots: window::Offscreen,
    },
}

/// One frame's image: draw into `view`, then [`Frame::present`].
pub struct Frame {
    shown: Shown,
    pub view: wgpu::TextureView,
}

enum Shown {
    Window(wgpu::SurfaceTexture, Arc<Window>),
    Offscreen(wgpu::Texture, window::Offscreen),
}

/// The offscreen image: what a window would show (sRGB RGBA), readable back.
fn offscreen_texture(gpu: &Gpu, [w, h]: [u32; 2]) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen frame"),
        size: wgpu::Extent3d {
            width: w.max(1),
            height: h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

impl Surface {
    /// Opens the GPU on `ctx`'s window (call it from `Game::open`).
    /// In a scripted run it draws offscreen instead, on a GPU without a display.
    pub fn open(ctx: &window::Ctx, options: &Options) -> Result<(Gpu, Surface), GpuError> {
        if let Some(shots) = ctx.offscreen() {
            let gpu = Gpu::headless(options)?;
            let texture = offscreen_texture(&gpu, ctx.size());
            return Ok((
                gpu,
                Surface {
                    view_format: texture.format(),
                    target: Target::Offscreen {
                        texture,
                        shots: shots.clone(),
                    },
                },
            ));
        }
        let (Some(window), Some(display)) = (ctx.window(), ctx.display()) else {
            return Err(GpuError(
                "no window to draw in (headless runner): use Gpu::headless".into(),
            ));
        };
        Surface::new(window.clone(), display, ctx.size(), options)
    }

    /// Opens the GPU on `window`, `size` physical pixels. The display handle
    /// lets the GL backend reach Wayland when Vulkan is missing.
    pub fn new(
        window: Arc<Window>,
        display: OwnedDisplayHandle,
        [w, h]: [u32; 2],
        options: &Options,
    ) -> Result<(Gpu, Surface), GpuError> {
        let instance = wgpu::Instance::new(
            wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(display)),
        );
        let surface = instance.create_surface(window.clone()).map_err(error)?;
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: options.power,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(error)?;
        let mut config = surface
            .get_default_config(&adapter, w.max(1), h.max(1))
            .ok_or_else(|| GpuError("the window's surface suits no adapter".into()))?;
        // Draw through an sRGB format: one the surface offers (fusion, gunfight),
        // else an sRGB view of its format (borrego) where views are allowed;
        // GL never allows them (no SURFACE_VIEW_FORMATS), so configuring
        // borrego's way fails there. Last resort: the format as is.
        let caps = surface.get_capabilities(&adapter);
        let views = adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::SURFACE_VIEW_FORMATS);
        let view_format = if let Some(f) = caps
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
        {
            config.format = f;
            f
        } else if views {
            config.view_formats = vec![config.format.add_srgb_suffix()];
            config.format.add_srgb_suffix()
        } else {
            config.format
        };
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 2;
        let gpu = Gpu::open(&adapter, options)?;
        let mut s = Surface {
            target: Target::Window {
                window,
                device: gpu.device.clone(),
                instance,
                surface: Some(surface),
                config,
                reconfigure: false,
            },
            view_format,
        };
        s.configure(&gpu)?;
        Ok((gpu, s))
    }

    /// The format to build pipelines for. sRGB (write linear colours) unless
    /// the platform offers none: then colours must be written encoded
    /// ([`crate::Painter`] does).
    pub fn format(&self) -> wgpu::TextureFormat {
        self.view_format
    }

    pub fn size(&self) -> [u32; 2] {
        match &self.target {
            Target::Window { config, .. } => [config.width, config.height],
            Target::Offscreen { texture, .. } => [texture.width(), texture.height()],
        }
    }

    fn configure(&mut self, gpu: &Gpu) -> Result<(), GpuError> {
        let Target::Window {
            surface, config, ..
        } = &self.target
        else {
            return Ok(());
        };
        let surface = surface
            .as_ref()
            .ok_or_else(|| GpuError("no surface".into()))?;
        let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        surface.configure(&gpu.device, config);
        match block_on(scope.pop()) {
            Some(e) => Err(GpuError(format!("cannot set up the window surface: {e}"))),
            None => Ok(()),
        }
    }

    pub fn resize(&mut self, gpu: &Gpu, [w, h]: [u32; 2]) -> Result<(), GpuError> {
        if w == 0 || h == 0 {
            return Ok(());
        }
        match &mut self.target {
            Target::Window { config, .. } => [config.width, config.height] = [w, h],
            Target::Offscreen { texture, .. } => *texture = offscreen_texture(gpu, [w, h]),
        }
        self.configure(gpu)
    }

    /// The next image, or `None` when this frame is skipped (timed out;
    /// hidden; still outdated or lost after being set up again). An image
    /// that is outdated or lost is set up again and asked for once more at
    /// once, so a resize or a lost swapchain costs no frame. After `None`
    /// call `ctx.retry_later()` (the loop tries again in 250 ms); `Err` is a
    /// window that cannot be drawn.
    pub fn frame(&mut self, gpu: &Gpu) -> Result<Option<Frame>, GpuError> {
        match self.image(gpu)? {
            Image::Got(frame) => Ok(Some(frame)),
            Image::Skipped => Ok(None),
            Image::SetUpAgain => match self.image(gpu)? {
                Image::Got(frame) => Ok(Some(frame)),
                Image::Skipped | Image::SetUpAgain => Ok(None),
            },
        }
    }

    /// One ask for the window's next image.
    fn image(&mut self, gpu: &Gpu) -> Result<Image, GpuError> {
        use wgpu::CurrentSurfaceTexture as Got;
        gpu.check()?;
        let (window, instance, surface, reconfigure) = match &mut self.target {
            Target::Offscreen { texture, shots } => {
                return Ok(Image::Got(Frame {
                    view: texture.create_view(&Default::default()),
                    shown: Shown::Offscreen(texture.clone(), shots.clone()),
                }));
            }
            Target::Window {
                window,
                instance,
                surface,
                reconfigure,
                ..
            } => (window.clone(), instance.clone(), surface, reconfigure),
        };
        if std::mem::take(reconfigure) {
            self.configure(gpu)?;
            return Ok(Image::SetUpAgain);
        }
        let texture = match surface
            .as_ref()
            .ok_or_else(|| GpuError("no surface".into()))?
            .get_current_texture()
        {
            Got::Success(t) => t,
            Got::Suboptimal(t) => {
                // Configuring while a texture is held fails: next frame.
                *reconfigure = true;
                t
            }
            Got::Outdated => {
                self.configure(gpu)?;
                return Ok(Image::SetUpAgain);
            }
            Got::Lost => {
                // Vulkan allows one swapchain per window: the old one goes first.
                *surface = None;
                *surface = Some(instance.create_surface(window.clone()).map_err(error)?);
                self.configure(gpu)?;
                return Ok(Image::SetUpAgain);
            }
            Got::Timeout | Got::Occluded => return Ok(Image::Skipped),
            Got::Validation => {
                return Err(gpu
                    .check()
                    .err()
                    .unwrap_or_else(|| GpuError("the window's image failed validation".into())));
            }
        };
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.view_format),
            ..Default::default()
        });
        Ok(Image::Got(Frame {
            shown: Shown::Window(texture, window),
            view,
        }))
    }
}

/// What one ask for the window's image gave.
enum Image {
    Got(Frame),
    /// Nothing this frame (timed out, hidden).
    Skipped,
    /// The surface was set up again: ask again now.
    SetUpAgain,
}

impl Frame {
    /// Shows the image (submit the drawing first). Offscreen: waits until the
    /// GPU has finished it (so a scripted run's frame times include the GPU,
    /// and the wait is the `gpu` part the script reports), and saves it when
    /// the script asked for this frame.
    pub fn present(self, gpu: &Gpu) {
        match self.shown {
            Shown::Window(texture, window) => {
                window.pre_present_notify();
                gpu.queue.present(texture);
            }
            Shown::Offscreen(texture, shots) => {
                let begun = std::time::Instant::now();
                let waited = gpu.device.poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: None,
                });
                shots.waited(begun.elapsed().as_secs_f64() * 1000.0);
                if let Some(path) = shots.wanted() {
                    let saved = waited
                        .map_err(|e| format!("waiting for the GPU: {e}"))
                        .and_then(|_| {
                            crate::picture::png(gpu, &texture, [texture.width(), texture.height()])
                                .map_err(|e| e.0)
                        })
                        .and_then(|png| {
                            std::fs::write(&path, png)
                                .map_err(|e| format!("{}: {e}", path.display()))
                        })
                        .map(|()| path);
                    shots.saved(saved);
                }
            }
        }
    }
}

/// A window's surface goes only after the frames already sent to the GPU are
/// done (at most [`DRAIN`]), so the swapchain never disappears under a frame
/// in flight. Once per window, not per `Gpu` handle (those are cheap clones).
impl Drop for Surface {
    fn drop(&mut self) {
        if let Target::Window { device, .. } = &self.target {
            let _ = device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(DRAIN),
            });
        }
    }
}

/// The longest a closing window waits for its frames in flight.
const DRAIN: std::time::Duration = std::time::Duration::from_secs(2);
