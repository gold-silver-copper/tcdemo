//! What needs a real device: the device's error keeping, pictures read
//! back, the painter's pixels, depth, uploads, the frame clock and the
//! offscreen surface of a scripted run. Pictures are a few pixels a side,
//! and single pixels are asked about, never whole images. On a machine
//! with no GPU each test says so and passes.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::panic)]

use gpu::{
    Budget, Color, FrameClock, Gpu, Limits, Options, Paint, Painter, Picture, Rect, Surface, Times,
    Upload, Uploads, depth, rgb, wgpu,
};
use std::cell::Cell;

/// A device, or None (said on stderr) where the machine has none.
fn device(options: &Options) -> Option<Gpu> {
    match Gpu::headless(options) {
        Ok(gpu) => Some(gpu),
        Err(e) => {
            eprintln!("skipped: no GPU to test on here ({e})");
            None
        }
    }
}

/// A device with the GPU's clock where the adapter has one.
fn timed_device() -> Option<Gpu> {
    device(&Options {
        optional_features: wgpu::Features::TIMESTAMP_QUERY,
        ..Options::default()
    })
}

/// Draws `layers` into `picture`, over `clear` or over what is there.
fn paint(gpu: &Gpu, picture: &Picture, clear: Option<Color>, layers: &[&Paint]) {
    let mut painter = Painter::new(&gpu.device, picture.format());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    painter.draw(
        gpu,
        &mut encoder,
        (&picture.view, picture.size()),
        clear,
        layers,
    );
    gpu.queue.submit([encoder.finish()]);
}

/// The pixel at (x, y) of a picture's four-byte pixels.
fn pixel(bytes: &[u8], [w, _]: [u32; 2], x: u32, y: u32) -> [u8; 4] {
    let at = ((y * w + x) * 4) as usize;
    [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
}

/// `color`'s bytes, give or take the one a conversion to linear light and
/// back may cost.
fn is(px: [u8; 4], color: u32) -> bool {
    let want = [(color >> 16) as u8, (color >> 8) as u8, color as u8, 255];
    px.iter()
        .zip(want)
        .all(|(got, want)| got.abs_diff(want) <= 1)
}

fn wait(gpu: &Gpu) {
    let done = gpu.device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    assert!(done.is_ok(), "{done:?}");
}

/// A buffer's bytes (it must allow `COPY_SRC`).
fn bytes_of(gpu: &Gpu, buffer: &wgpu::Buffer) -> Vec<u8> {
    let read = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test read"),
        size: buffer.size(),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &read, 0, buffer.size());
    gpu.queue.submit([encoder.finish()]);
    read.map_async(wgpu::MapMode::Read, .., |r| assert!(r.is_ok()));
    wait(gpu);
    let bytes = read.get_mapped_range(..).unwrap().to_vec();
    read.unmap();
    bytes
}

/// A headless device opens with no error waiting, with the features and
/// limits asked for, and says what the adapter could do besides.
fn a_headless_device_opens_clean_and_says_what_the_adapter_offers(gpu: &Gpu) {
    assert_eq!(gpu.check(), Ok(()));
    assert!(gpu.offers.contains(gpu.device.features()));
    assert!(
        !gpu.device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
    );
    let (asked, offered) = (gpu.device.limits(), &gpu.offered);
    assert_eq!(
        asked.max_texture_dimension_2d,
        wgpu::Limits::default().max_texture_dimension_2d
    );
    assert!(offered.max_texture_dimension_2d >= asked.max_texture_dimension_2d);

    // An optional feature is had exactly where the adapter has it.
    let Some(timed) = timed_device() else { return };
    assert_eq!(
        timed
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY),
        timed.offers.contains(wgpu::Features::TIMESTAMP_QUERY)
    );
}

/// The limits asked for are the limits had: the adapter's own, or exactly
/// those given; asking for more than the adapter has is an error naming
/// the device and the limit, not a quietly smaller device.
#[test]
fn asking_for_more_than_the_adapter_has_is_an_error_naming_the_limit() {
    let Some(all) = device(&Options {
        limits: Limits::Adapter,
        ..Options::default()
    }) else {
        return;
    };
    assert_eq!(
        all.device.limits().max_texture_dimension_2d,
        all.offered.max_texture_dimension_2d
    );
    assert_eq!(
        all.device.limits().max_bind_groups,
        all.offered.max_bind_groups
    );

    let exact = Limits::Exact(Box::new(wgpu::Limits {
        max_texture_dimension_2d: 4096,
        ..wgpu::Limits::default()
    }));
    let small = Gpu::headless(&Options {
        limits: exact,
        ..Options::default()
    })
    .unwrap();
    assert_eq!(small.device.limits().max_texture_dimension_2d, 4096);

    let too_much = Limits::Exact(Box::new(wgpu::Limits {
        max_texture_dimension_2d: u32::MAX,
        ..wgpu::Limits::default()
    }));
    let Err(e) = Gpu::headless(&Options {
        label: "greedy game",
        limits: too_much,
        ..Options::default()
    }) else {
        panic!("a device opened with a texture limit no adapter has");
    };
    assert!(
        e.0.starts_with("greedy game: cannot open the device"),
        "{e}"
    );
    assert!(e.0.contains("max_texture_dimension_2d"), "{e}");
    // As a `String` and as text it is the message itself.
    assert!(String::from(e.clone()).starts_with("greedy game: cannot open the device"));
    assert!(
        e.to_string()
            .starts_with("greedy game: cannot open the device")
    );
}

/// A wgpu error does not panic: the first since the last check is kept
/// for the next `check` (once), a clone of the `Gpu` shares it, and the
/// device goes on working.
fn the_first_error_is_kept_for_the_next_check_and_the_device_goes_on(gpu: &Gpu) {
    let twin = gpu.clone();
    let broken = |label: &'static str| {
        // No texture is 0 pixels wide.
        let none_wide = wgpu::Extent3d {
            width: 0,
            ..Default::default()
        };
        twin.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            usage: wgpu::TextureUsages::COPY_SRC,
            format: wgpu::TextureFormat::Rgba8Unorm,
            dimension: wgpu::TextureDimension::D2,
            size: none_wide,
            sample_count: 1,
            mip_level_count: 1,
            view_formats: &[],
        })
    };
    drop(broken("first mistake"));
    drop(broken("second mistake"));
    wait(gpu);
    let Err(e) = gpu.check() else {
        panic!("a texture of no width raised no error");
    };
    assert!(
        e.0.contains("first mistake") && !e.0.contains("second mistake"),
        "{e}"
    );
    assert_eq!(gpu.check(), Ok(()), "an error is reported once");
    assert_eq!(twin.check(), Ok(()));

    // A picture read back while an error waits reports it rather than
    // passing off what may be a broken frame.
    let picture = Picture::new(gpu, [2, 2]);
    drop(broken("third mistake"));
    assert!(picture.pixels(gpu).is_err());
    paint(gpu, &picture, Some(rgb(0x336699)), &[]);
    let pixels = picture.pixels(gpu).unwrap();
    assert!(is(pixel(&pixels, [2, 2], 1, 1), 0x336699));
}

/// A picture is at least a pixel each way, and its bytes come back rows
/// top first with no padding, whatever its width.
fn a_pictures_bytes_are_its_pixels_with_no_row_padding(gpu: &Gpu) {
    let none = Picture::new(gpu, [0, 0]);
    assert_eq!(none.size(), [1, 1]);
    assert_eq!(none.format(), wgpu::TextureFormat::Rgba8UnormSrgb);
    assert_eq!(none.pixels(gpu).unwrap().len(), 4);

    // Widths whose rows are not the copy's 256-byte multiple, and one that is.
    for size in [[5, 3], [1, 9], [64, 2], [67, 2]] {
        let picture = Picture::new(gpu, size);
        assert_eq!(picture.size(), size);
        // One pixel lit in each row, a step further right each row down.
        let mut dots = Paint::new(Rect::new(0.0, 0.0, size[0] as f32, size[1] as f32), 1.0);
        for y in 0..size[1] {
            dots.rect(
                Rect::new((y % size[0]) as f32, y as f32, 1.0, 1.0),
                rgb(0xff8000),
            );
        }
        paint(gpu, &picture, Some(rgb(0x000040)), &[&dots]);
        let pixels = picture.pixels(gpu).unwrap();
        assert_eq!(pixels.len(), (size[0] * size[1] * 4) as usize);
        for y in 0..size[1] {
            for x in 0..size[0] {
                let lit = x == y % size[0];
                let want = if lit { 0xff8000 } else { 0x000040 };
                assert!(is(pixel(&pixels, size, x, y), want), "{size:?} at {x},{y}");
            }
        }
    }
    assert_eq!(gpu.check(), Ok(()));
}

/// A rectangle's pixels are the colour asked for and the pixels outside it
/// the colour cleared to, on an sRGB picture and on a plain one alike.
fn a_drawn_rectangle_is_its_colour_inside_and_the_clear_colour_outside(gpu: &Gpu) {
    let size = [16, 12];
    let inside = Rect::new(4.0, 3.0, 6.0, 5.0);
    let mut one = Paint::new(Rect::new(0.0, 0.0, 16.0, 12.0), 1.0);
    one.rect(inside, rgb(0xffc040));
    for format in [
        wgpu::TextureFormat::Rgba8UnormSrgb,
        wgpu::TextureFormat::Rgba8Unorm,
    ] {
        let picture = Picture::with_format(gpu, size, format);
        assert_eq!(picture.format(), format);
        paint(gpu, &picture, Some(rgb(0x102030)), &[&one]);
        let pixels = picture.pixels(gpu).unwrap();
        for y in 0..size[1] {
            for x in 0..size[0] {
                let want = if inside.contains((x as f32 + 0.5, y as f32 + 0.5)) {
                    0xffc040
                } else {
                    0x102030
                };
                let px = pixel(&pixels, size, x, y);
                assert!(is(px, want), "{format:?} at {x},{y}: {px:?}");
            }
        }
    }
    assert_eq!(gpu.check(), Ok(()));
}

/// Drawing under a clip shows only inside it; a clip that lies off the
/// picture draws nothing and is no error.
fn a_clip_cuts_what_is_drawn_and_one_off_the_picture_draws_nothing(gpu: &Gpu) {
    let size = [16, 12];
    // A screen bigger than the picture: its far clips lie off it.
    let mut clipped = Paint::new(Rect::new(0.0, 0.0, 100.0, 100.0), 1.0);
    clipped.push_clip(Rect::new(8.0, 2.0, 5.0, 100.0));
    clipped.rect(Rect::new(0.0, 0.0, 100.0, 100.0), rgb(0xff0000));
    clipped.pop_clip();
    clipped.push_clip(Rect::new(50.0, 50.0, 10.0, 10.0));
    clipped.rect(Rect::new(0.0, 0.0, 100.0, 100.0), rgb(0x00ff00));
    clipped.pop_clip();
    clipped.push_clip(Rect::new(14.0, 0.0, 30.0, 1.0));
    clipped.line((0.0, 0.0), (16.0, 12.0), 40.0, rgb(0x0000ff));
    assert_eq!(clipped.batches.len(), 3);
    let picture = Picture::new(gpu, size);
    paint(gpu, &picture, Some(rgb(0x000000)), &[&clipped]);
    let pixels = picture.pixels(gpu).unwrap();
    assert_eq!(gpu.check(), Ok(()));
    for y in 0..size[1] {
        for x in 0..size[0] {
            let px = pixel(&pixels, size, x, y);
            let want = if (8..13).contains(&x) && y >= 2 {
                0xff0000
            } else if x >= 14 && y == 0 {
                // This clip runs off the picture's right edge.
                0x0000ff
            } else {
                0x000000
            };
            assert!(is(px, want), "at {x},{y}: {px:?}");
        }
    }
}

/// Layers are drawn in order, the later over the earlier; with no clear
/// colour what was there stays; a half-clear colour lets it show through.
fn later_layers_cover_earlier_ones_and_no_clear_keeps_what_was_there(gpu: &Gpu) {
    let size = [8, 4];
    let screen = Rect::new(0.0, 0.0, 8.0, 4.0);
    let (mut under, mut over, mut after) = (
        Paint::new(screen, 1.0),
        Paint::new(screen, 1.0),
        Paint::new(screen, 1.0),
    );
    under.rect(Rect::new(0.0, 0.0, 6.0, 4.0), rgb(0xff0000));
    over.rect(Rect::new(2.0, 0.0, 6.0, 4.0), rgb(0x00ff00));
    over.rect(Rect::new(4.0, 0.0, 2.0, 4.0), rgb(0x0000ff));
    after.rect(Rect::new(6.0, 0.0, 2.0, 2.0), rgb(0xffffff).with_alpha(0.5));
    after.rect(Rect::new(0.0, 2.0, 1.0, 2.0), rgb(0xffffff));
    let picture = Picture::new(gpu, size);
    paint(gpu, &picture, Some(rgb(0x000000)), &[&under, &over]);
    // Nothing drawn and nothing cleared changes nothing.
    paint(gpu, &picture, None, &[]);
    paint(gpu, &picture, None, &[&Paint::new(screen, 1.0), &after]);
    let pixels = picture.pixels(gpu).unwrap();
    assert_eq!(gpu.check(), Ok(()));
    let at = |x, y| pixel(&pixels, size, x, y);
    assert!(is(at(0, 0), 0xff0000) && is(at(1, 3), 0xff0000));
    assert!(is(at(2, 1), 0x00ff00) && is(at(3, 2), 0x00ff00));
    assert!(is(at(4, 0), 0x0000ff) && is(at(5, 3), 0x0000ff));
    assert!(is(at(6, 3), 0x00ff00) && is(at(7, 2), 0x00ff00));
    assert!(is(at(0, 2), 0xffffff) && is(at(0, 3), 0xffffff));
    // Half-clear white over green: green stays full, red and blue come
    // part of the way up.
    let [r, g, b, _] = at(7, 0);
    assert!(
        g >= 254 && r == b && (60..=220).contains(&r),
        "{:?}",
        at(7, 0)
    );

    // Clearing with no layers is a picture of one colour.
    paint(gpu, &picture, Some(rgb(0x808080)), &[]);
    let pixels = picture.pixels(gpu).unwrap();
    assert!(
        pixels
            .chunks(4)
            .all(|px| is([px[0], px[1], px[2], px[3]], 0x808080))
    );
}

/// Rectangles and triangles are drawn in the order they were recorded,
/// whichever kind comes next; one painter draws frame after frame, more
/// and then less, from the buffers it keeps; and it sends 20 bytes for a
/// rectangle and 36 for a triangle.
fn rectangles_and_triangles_keep_their_order_frame_after_frame(gpu: &Gpu) {
    let size = [8, 4];
    let screen = Rect::new(0.0, 0.0, 8.0, 4.0);
    let picture = Picture::new(gpu, size);
    let mut painter = Painter::new(&gpu.device, picture.format());
    let mut frame = |paint: &Paint| {
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let target = (&picture.view, picture.size());
        painter.draw(gpu, &mut encoder, target, Some(rgb(0x000000)), &[paint]);
        gpu.queue.submit([encoder.finish()]);
        let sent = painter.sent();
        (picture.pixels(gpu).unwrap(), sent)
    };
    // Red everywhere, a green triangle over the left half (a quad of two),
    // and a blue rectangle over its top left corner.
    let mut paint = Paint::new(screen, 1.0);
    paint.rect(screen, rgb(0xff0000));
    paint.poly(
        &[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)],
        rgb(0x00ff00),
    );
    paint.rect(Rect::new(0.0, 0.0, 2.0, 2.0), rgb(0x0000ff));
    let few = Paint::new(screen, 1.0);
    let mut many = Paint::new(screen, 1.0);
    for k in 0..500 {
        many.rect(Rect::new((k % 8) as f32, 0.0, 1.0, 4.0), rgb(0x808080));
    }
    many.rect(screen, rgb(0xffffff));
    for (paint, sent) in [
        (&paint, 2 * 20 + 2 * 36),
        (&many, 501 * 20),
        (&few, 0),
        (&paint, 2 * 20 + 2 * 36),
    ] {
        let (pixels, got) = frame(paint);
        assert_eq!(got, sent);
        let at = |x, y| pixel(&pixels, size, x, y);
        if std::ptr::eq(paint, &many) {
            assert!(
                pixels
                    .chunks(4)
                    .all(|px| is([px[0], px[1], px[2], px[3]], 0xffffff))
            );
        } else if std::ptr::eq(paint, &few) {
            assert!(is(at(3, 3), 0x000000));
        } else {
            assert!(
                is(at(0, 0), 0x0000ff) && is(at(1, 1), 0x0000ff),
                "{:?}",
                at(0, 0)
            );
            assert!(is(at(3, 0), 0x00ff00) && is(at(0, 3), 0x00ff00) && is(at(3, 3), 0x00ff00));
            assert!(is(at(4, 0), 0xff0000) && is(at(7, 3), 0xff0000));
        }
    }
    assert_eq!(gpu.check(), Ok(()));
}

/// Two draws by one painter before one submit each show their own paint:
/// in one encoder, and in two encoders submitted together.
fn two_draws_before_one_submit_each_show_their_own_paint(gpu: &Gpu) {
    let size = [4, 4];
    let screen = Rect::new(0.0, 0.0, 4.0, 4.0);
    let (mut red, mut blue) = (Paint::new(screen, 1.0), Paint::new(screen, 1.0));
    red.rect(screen, rgb(0xff0000));
    blue.rect(screen, rgb(0x0000ff));
    blue.poly(&[(0.0, 0.0), (2.0, 0.0), (2.0, 2.0)], rgb(0x00ff00));
    let (a, b) = (Picture::new(gpu, size), Picture::new(gpu, size));
    let mut painter = Painter::new(&gpu.device, a.format());
    let black = Some(rgb(0x000000));
    for together in [false, true] {
        let mut first = gpu.device.create_command_encoder(&Default::default());
        painter.draw(gpu, &mut first, (&a.view, size), black, &[&red]);
        if together {
            let mut second = gpu.device.create_command_encoder(&Default::default());
            painter.draw(gpu, &mut second, (&b.view, size), black, &[&blue]);
            gpu.queue.submit([first.finish(), second.finish()]);
        } else {
            painter.draw(gpu, &mut first, (&b.view, size), black, &[&blue]);
            gpu.queue.submit([first.finish()]);
        }
        let (pa, pb) = (a.pixels(gpu).unwrap(), b.pixels(gpu).unwrap());
        for (x, y) in [(0, 3), (3, 0), (3, 3)] {
            let (got_a, got_b) = (pixel(&pa, size, x, y), pixel(&pb, size, x, y));
            assert!(
                is(got_a, 0xff0000),
                "together {together}: A at {x},{y} is {got_a:?}"
            );
            assert!(
                is(got_b, 0x0000ff),
                "together {together}: B at {x},{y} is {got_b:?}"
            );
        }
        assert!(is(pixel(&pb, size, 1, 0), 0x00ff00), "together {together}");
        assert!(is(pixel(&pa, size, 1, 0), 0xff0000), "together {together}");
    }
    assert_eq!(gpu.check(), Ok(()));
}

/// Text drawn into a picture lights pixels in its own cells and none
/// elsewhere.
fn drawn_text_lights_pixels_in_its_own_cells_only(gpu: &Gpu) {
    let size = [64, 40];
    let mut words = Paint::new(Rect::new(0.0, 0.0, 64.0, 40.0), 2.0);
    let end = words.text(8.0, 6.0, "Ab3", rgb(0xffffff));
    // Three characters of 6 dots of 2 pixels from 8, a line 11 dots high.
    assert_eq!(end, 8.0 + 3.0 * 12.0);
    let cells = Rect::new(8.0, 6.0, 36.0, 22.0);
    let picture = Picture::new(gpu, size);
    paint(gpu, &picture, Some(rgb(0x000000)), &[&words]);
    let pixels = picture.pixels(gpu).unwrap();
    let mut lit = 0;
    for y in 0..size[1] {
        for x in 0..size[0] {
            if !is(pixel(&pixels, size, x, y), 0x000000) {
                assert!(cells.contains((x as f32, y as f32)), "lit {x},{y}");
                lit += 1;
            }
        }
    }
    assert!(lit >= 30, "{lit} pixels of text");
    assert_eq!(gpu.check(), Ok(()));
}

/// A PNG is made of RGBA pictures only; any picture's bytes are its own
/// format's.
fn a_png_holds_an_rgba_picture_and_other_formats_give_their_own_bytes(gpu: &Gpu) {
    let mut red = Paint::new(Rect::new(0.0, 0.0, 7.0, 5.0), 1.0);
    red.rect(Rect::new(0.0, 0.0, 7.0, 5.0), rgb(0xff0000));

    let picture = Picture::new(gpu, [7, 5]);
    paint(gpu, &picture, None, &[&red]);
    let png = picture.png(gpu).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[16..24], [0, 0, 0, 7, 0, 0, 0, 5], "7 wide, 5 high");
    assert_eq!(&png[24..26], [8, 6], "eight bits a channel, RGBA");
    assert!(png.len() > 7 * 5 * 4, "too short for its pixels");

    let bgra = Picture::with_format(gpu, [7, 5], wgpu::TextureFormat::Bgra8Unorm);
    paint(gpu, &bgra, None, &[&red]);
    assert_eq!(
        pixel(&bgra.pixels(gpu).unwrap(), [7, 5], 3, 2),
        [0, 0, 255, 255]
    );
    let e = bgra.png(gpu).unwrap_err();
    assert!(e.0.contains("Bgra8Unorm"), "{e}");

    let wide = Picture::with_format(gpu, [3, 2], wgpu::TextureFormat::Rgba16Float);
    assert_eq!(wide.pixels(gpu).unwrap().len(), 3 * 2 * 8);
    assert!(wide.png(gpu).is_err());

    // A format with no plain bytes says so instead of failing on the GPU.
    let stencil = Picture::with_format(gpu, [3, 2], wgpu::TextureFormat::Depth24PlusStencil8);
    let e = stencil.pixels(gpu).unwrap_err();
    assert!(e.0.contains("cannot be read back"), "{e}");
    assert_eq!(gpu.check(), Ok(()));
}

/// The projection looks down -z: depth is 1 at the near plane and falls
/// towards 0 with distance, never reaching it; the view's top and side
/// edges land on the edge of clip space.
#[test]
fn the_projection_puts_near_at_depth_one_and_the_horizon_at_zero() {
    for (fov, aspect, near) in [
        (1.0f32, 16.0 / 9.0, 0.05f32),
        (0.4, 1.0, 0.5),
        (2.2, 0.5, 0.01),
    ] {
        let proj = depth::projection(fov, aspect, near);
        let at = |x: f32, y: f32, z: f32| proj * glam::Vec4::new(x, y, z, 1.0);
        let mut last = f32::INFINITY;
        for step in 0..60 {
            let far = near * 1.5f32.powi(step);
            let clip = at(0.0, 0.0, -far);
            assert!((clip.w - far).abs() <= far * 1e-5, "w is the distance");
            let depth = clip.z / clip.w;
            assert!(depth.is_finite() && depth > depth::CLEAR && depth <= 1.0 + 1e-6);
            assert!(
                (depth - near / far).abs() < 1e-5,
                "{depth} at {far} from {near}"
            );
            assert!(depth < last, "{depth} at {far} is not behind {last}");
            last = depth;
        }
        // Far off: still in front of the horizon, and next to it.
        let depth_at = |far: f32| at(0.0, 0.0, -far).z / at(0.0, 0.0, -far).w;
        assert!(depth_at(1e30) >= depth::CLEAR && depth_at(1e30) < 1e-20);
        if near == 0.05 {
            // A surface 5 mm behind another is behind it, 10 m off and
            // 20 km off (as an f32: the precision is where the distance is).
            assert!(depth_at(10.0) > depth_at(10.005));
            assert!(depth_at(20_000.0) > depth_at(20_000.005));
        }
        let far = 7.0;
        let half = far * (fov / 2.0).tan();
        let top = at(0.0, half, -far);
        let side = at(half * aspect, 0.0, -far);
        assert!(
            (top.y / top.w - 1.0).abs() < 1e-4 && top.x == 0.0,
            "{top:?}"
        );
        assert!(
            (side.x / side.w - 1.0).abs() < 1e-4 && side.y == 0.0,
            "{side:?}"
        );
        assert!(
            at(0.0, 0.0, far).w < 0.0,
            "what is behind the eye is behind the clip"
        );
    }
}

/// The settings a pipeline and a pass take from `depth` say what its docs
/// say: 32-bit float depth, the nearer surface greater, cleared to nothing.
#[test]
fn the_depth_settings_are_reversed_float_depth_cleared_to_the_horizon() {
    assert_eq!(depth::FORMAT, wgpu::TextureFormat::Depth32Float);
    assert_eq!(depth::CLEAR, 0.0);
    for (write, compare) in [(true, depth::NEARER), (false, depth::NEARER_OR_SAME)] {
        let state = depth::state(write, compare);
        assert_eq!(state.format, depth::FORMAT);
        assert_eq!(state.depth_write_enabled, Some(write));
        assert_eq!(state.depth_compare, Some(compare));
    }
    assert_eq!(depth::NEARER, wgpu::CompareFunction::Greater);
    assert_eq!(depth::NEARER_OR_SAME, wgpu::CompareFunction::GreaterEqual);
}

/// One triangle in clip space and its colour.
type Tri = ([[f32; 4]; 3], [f32; 4]);

/// Draws `tris` in order into a small picture under `compare`, with depth
/// from `depth`, and returns the middle pixel.
fn middle_pixel(gpu: &Gpu, compare: wgpu::CompareFunction, tris: &[Tri]) -> [u8; 4] {
    let size = [8, 8];
    let picture = Picture::new(gpu, size);
    let deep = depth::texture(&gpu.device, size, 1, wgpu::TextureUsages::empty());
    let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("test 3d"),
        source: wgpu::ShaderSource::Wgsl(
            "struct V { @builtin(position) p: vec4<f32>, @location(0) c: vec4<f32> };
             @vertex fn vs(@location(0) p: vec4<f32>, @location(1) c: vec4<f32>) -> V { return V(p, c); }
             @fragment fn fs(v: V) -> @location(0) vec4<f32> { return v.c; }"
                .into(),
        ),
    });
    let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
    let pipeline = gpu
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("test 3d"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 32,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(picture.format().into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth::state(true, compare)),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
    let floats = tris
        .iter()
        .flat_map(|(corners, color)| corners.iter().flat_map(move |p| p.iter().chain(color)));
    let bytes: Vec<u8> = floats.flat_map(|f| f.to_ne_bytes()).collect();
    let vertices = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test 3d"),
        size: bytes.len() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&vertices, 0, &bytes);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("test 3d"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &picture.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(depth::cleared(&deep)),
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.draw(0..tris.len() as u32 * 3, 0..1);
    }
    gpu.queue.submit([encoder.finish()]);
    let pixels = picture.pixels(gpu).unwrap();
    pixel(&pixels, size, 4, 4)
}

/// With `depth`'s projection, texture, pipeline state and cleared
/// attachment, the nearer surface is the one seen, whichever is drawn
/// first; a surface at the horizon (depth 0, the sky) is seen only under
/// `NEARER_OR_SAME`, where nothing nearer is.
fn the_nearer_surface_is_seen_whichever_is_drawn_first(gpu: &Gpu) {
    let proj = depth::projection(1.0, 1.0, 0.1);
    // A triangle across the whole view, `far` in front of the eye.
    let across = |far: f32, color: [f32; 4]| -> Tri {
        let corner =
            |x: f32, y: f32| (proj * glam::Vec4::new(x * far, y * far, -far, 1.0)).to_array();
        (
            [corner(-9.0, -9.0), corner(9.0, -9.0), corner(0.0, 9.0)],
            color,
        )
    };
    let (red, green, blue) = (
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
    );
    let (near, far) = (across(2.0, red), across(2.002, green));
    // The sky: a triangle over everything, at depth 0.
    let sky: Tri = (
        [
            [-3.0, -1.0, 0.0, 1.0],
            [3.0, -1.0, 0.0, 1.0],
            [0.0, 3.0, 0.0, 1.0],
        ],
        blue,
    );

    for compare in [depth::NEARER, depth::NEARER_OR_SAME] {
        assert!(
            is(middle_pixel(gpu, compare, &[near, far]), 0xff0000),
            "{compare:?}"
        );
        assert!(
            is(middle_pixel(gpu, compare, &[far, near]), 0xff0000),
            "{compare:?}"
        );
        assert!(
            is(middle_pixel(gpu, compare, &[far]), 0x00ff00),
            "{compare:?}"
        );
        // A surface 50 km off still hides the sky drawn after it.
        let hill = across(50_000.0, green);
        assert!(
            is(middle_pixel(gpu, compare, &[hill, sky]), 0x00ff00),
            "{compare:?}"
        );
    }
    assert!(is(
        middle_pixel(gpu, depth::NEARER_OR_SAME, &[sky]),
        0x0000ff
    ));
    assert!(is(middle_pixel(gpu, depth::NEARER, &[sky]), 0x000000));
    assert_eq!(gpu.check(), Ok(()));
}

/// A depth texture is at least a pixel each way, of the samples asked
/// for, and can be read in a shader when asked to be.
fn a_depth_texture_is_made_at_any_size_and_sample_count_without_error(gpu: &Gpu) {
    for (size, samples, usage) in [
        ([0, 0], 1, wgpu::TextureUsages::empty()),
        ([33, 7], 4, wgpu::TextureUsages::empty()),
        ([16, 16], 1, wgpu::TextureUsages::TEXTURE_BINDING),
    ] {
        let view = depth::texture(&gpu.device, size, samples, usage);
        let texture = view.texture();
        assert_eq!(
            [texture.width(), texture.height()],
            size.map(|v: u32| v.max(1))
        );
        assert_eq!(texture.format(), depth::FORMAT);
        assert_eq!(texture.sample_count(), samples);
        assert!(
            texture
                .usage()
                .contains(usage | wgpu::TextureUsages::RENDER_ATTACHMENT)
        );
    }
    assert_eq!(gpu.check(), Ok(()));
}

struct Chunk {
    name: u32,
    vertices: Vec<u8>,
    indices: Vec<u8>,
}

impl Upload for Chunk {
    fn parts(&self) -> impl Iterator<Item = (wgpu::BufferUsages, &[u8])> {
        let copy = wgpu::BufferUsages::COPY_SRC;
        [
            (wgpu::BufferUsages::VERTEX | copy, self.vertices.as_slice()),
            (wgpu::BufferUsages::INDEX | copy, self.indices.as_slice()),
        ]
        .into_iter()
    }
}

/// Queued things arrive on the GPU a budget a frame, the most urgent
/// first, and are handed over only whole: each buffer holds its part's
/// bytes (a part with none has no buffer) and has the usage asked for.
fn uploads_arrive_whole_on_the_gpu_a_budget_at_a_time(gpu: &Gpu) {
    let bytes = |name: u32, len: usize| (0..len).map(|i| (name as usize * 50 + i) as u8).collect();
    let mut uploads = Uploads::new();
    assert!(uploads.is_empty());
    for (name, far, vertices, indices) in [(1, 30.0, 70, 6), (2, 10.0, 33, 0), (3, 20.0, 5, 12)] {
        let chunk = Chunk {
            name,
            vertices: bytes(name, vertices),
            indices: bytes(name + 100, indices),
        };
        uploads.push(&gpu.device, far, chunk);
    }
    assert_eq!((uploads.len(), uploads.bytes()), (3, 126));
    assert_eq!(
        uploads.iter().map(|c| c.name).collect::<Vec<_>>(),
        [2, 3, 1]
    );

    let mut handed = Vec::new();
    let mut handed_in = Vec::new();
    let mut owed = uploads.bytes();
    for frame in 1..=40 {
        let done = uploads.drain(&gpu.queue, 16);
        assert!(
            owed - uploads.bytes() <= 16,
            "more than the budget in a frame"
        );
        owed = uploads.bytes();
        for (chunk, buffers) in done {
            assert_eq!(buffers.len(), 2);
            for (buffer, (usage, part)) in buffers.iter().zip(chunk.parts()) {
                let Some(buffer) = buffer else {
                    assert!(part.is_empty(), "a part with bytes got no buffer");
                    continue;
                };
                assert!(
                    buffer
                        .usage()
                        .contains(usage | wgpu::BufferUsages::COPY_DST)
                );
                assert_eq!(buffer.size() as usize, part.len().next_multiple_of(4));
                assert_eq!(&bytes_of(gpu, buffer)[..part.len()], part);
            }
            assert_eq!(buffers[1].is_none(), chunk.indices.is_empty());
            handed.push(chunk.name);
            handed_in.push(frame);
        }
    }
    assert_eq!(handed, [2, 3, 1]);
    // By hand, 16 bytes a frame in whole words: chunk 2's 33 bytes take
    // 16, 16 and a word; the 12 left in frame 3 send chunk 3's 5 (as 8)
    // and 4 of its 12, and frame 4 the other 8, with 8 over for chunk 1.
    // Its 70 take 8, 16, 16, 16 and (frame 8) the last 14 as 16; its 6
    // indices wait for frame 9.
    assert_eq!(handed_in, [3, 4, 9]);
    assert!(uploads.is_empty() && uploads.bytes() == 0);
    assert_eq!(gpu.check(), Ok(()));
}

/// One frame through `clock`: a pass for each name (render passes into
/// `picture`, a name beginning `sim` a compute pass), submitted.
fn clocked_frame(gpu: &Gpu, clock: &mut FrameClock, picture: &Picture, passes: &[&'static str]) {
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    clock.begin(&gpu.device, &mut encoder);
    for &name in passes {
        if name.starts_with("sim") {
            let pass = clock.compute_pass(&mut encoder, name);
            drop(pass);
            continue;
        }
        let desc = wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &picture.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::GREEN),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        };
        drop(clock.render_pass(&mut encoder, name, &desc));
    }
    clock.submit(gpu, encoder);
    wait(gpu);
}

/// On a device with no timestamps the same calls draw the same passes and
/// time nothing; frames are still counted, from 1.
fn a_clock_on_a_device_without_timestamps_draws_the_passes_and_times_nothing(gpu: &Gpu) {
    let mut clock = FrameClock::new(&gpu.device, &gpu.queue);
    let picture = Picture::new(gpu, [4, 4]);
    assert!(!clock.timed());
    assert_eq!(clock.frame(), 0);
    let mut times = Times::new(8);
    for frame in 1..=5 {
        clocked_frame(gpu, &mut clock, &picture, &["world", "sim", "hud"]);
        assert_eq!(clock.frame(), frame);
        times.gpu(&clock);
    }
    assert_eq!(clock.frame_ms(), None);
    assert_eq!(clock.reading(), None);
    assert_eq!(clock.readings(), 0);
    assert!(clock.spans_ms().is_empty());
    assert_eq!(times.line(), "");
    // The passes were begun all the same: the last cleared the picture.
    assert!(is(
        pixel(&picture.pixels(gpu).unwrap(), [4, 4], 2, 2),
        0x00ff00
    ));
    assert_eq!(gpu.check(), Ok(()));
}

/// With timestamps a frame's time and its passes' land a few frames
/// later: none negative, the passes in the order they began with those of
/// one name added up, and the reading says which frame it is of. `Times`
/// counts each reading once.
fn a_timed_frame_is_read_back_later_with_its_passes_in_order(gpu: &Gpu) {
    let mut clock = FrameClock::new(&gpu.device, &gpu.queue);
    if !clock.timed() {
        eprintln!("skipped: this GPU keeps no timestamps");
        return;
    }
    let picture = Picture::new(gpu, [4, 4]);
    assert_eq!(
        (clock.frame_ms(), clock.reading(), clock.readings()),
        (None, None, 0)
    );
    let mut times = Times::new(1);
    let (mut seen, mut read_of) = (0, 0);
    for frame in 1..=40 {
        clocked_frame(gpu, &mut clock, &picture, &["world", "sim", "world", "hud"]);
        assert_eq!(clock.frame(), frame);
        if clock.readings() == seen {
            continue;
        }
        assert_eq!(clock.readings(), seen + 1, "one reading a frame at most");
        seen = clock.readings();
        let (Some(ms), Some(reading)) = (clock.frame_ms(), clock.reading()) else {
            panic!("a reading with no frame in it");
        };
        assert!(ms.is_finite() && ms >= 0.0, "{ms}");
        assert_eq!(reading.ms, ms);
        assert!(
            reading.frame >= 1 && reading.frame < frame,
            "frame {} read in {frame}",
            reading.frame
        );
        assert!(
            reading.frame > read_of,
            "frame {} read again",
            reading.frame
        );
        read_of = reading.frame;
        // No pass took longer than the frame it is part of.
        for &(name, pass) in clock.spans_ms() {
            assert!(pass <= ms, "{name} {pass} of {ms}");
        }
        let names: Vec<_> = clock.spans_ms().iter().map(|s| s.0).collect();
        assert_eq!(names, ["world", "sim", "hud"]);
        assert!(
            clock
                .spans_ms()
                .iter()
                .all(|s| s.1.is_finite() && s.1 >= 0.0)
        );

        // `Times` takes the reading once: a second ask adds nothing.
        times.gpu(&clock);
        assert_eq!(times.stat("gpu").map(|s| s.worst), Some(ms));
        let names: Vec<_> = times.stats().map(|(name, _)| name).collect();
        assert_eq!(names, ["gpu", "world", "sim", "hud"]);
        times.push("gpu", 1e9);
        times.gpu(&clock);
        assert_eq!(times.stat("gpu").map(|s| s.worst), Some(1e9));
        times.clear();
    }
    assert!(seen >= 2, "{seen} frames read back of 40");
    assert_eq!(gpu.check(), Ok(()));
}

/// A frame times at most `SPANS` passes; the ones after are begun untimed
/// and nothing goes wrong. A frame ended and never asked for goes untimed
/// and the clock times the next.
fn passes_past_the_most_are_begun_untimed_and_a_frame_never_asked_for_is_skipped(gpu: &Gpu) {
    const NAMES: [&str; 20] = [
        "sim0", "sim1", "sim2", "sim3", "sim4", "sim5", "sim6", "sim7", "sim8", "sim9", "sim10",
        "sim11", "sim12", "sim13", "sim14", "sim15", "sim16", "sim17", "sim18", "sim19",
    ];
    let mut clock = FrameClock::new(&gpu.device, &gpu.queue);
    let picture = Picture::new(gpu, [4, 4]);

    // Frame 1 is ended and submitted, and its stamps never asked for.
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    clock.begin(&gpu.device, &mut encoder);
    clock.end(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    wait(gpu);
    // Frame 2 is begun and thrown away.
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    clock.begin(&gpu.device, &mut encoder);
    drop(clock.compute_pass(&mut encoder, "sim"));
    drop(encoder);

    for _ in 0..40 {
        clocked_frame(gpu, &mut clock, &picture, &NAMES);
        if let Some(reading) = clock.reading() {
            assert!(
                reading.frame > 2,
                "frame {} was never asked for",
                reading.frame
            );
            let names: Vec<_> = clock.spans_ms().iter().map(|s| s.0).collect();
            // Sixteen passes a frame are timed (`SPANS`).
            assert_eq!(names, NAMES[..16]);
        }
    }
    assert_eq!(
        clock.timed(),
        clock.readings() > 0,
        "no frame was read back"
    );
    assert_eq!(gpu.check(), Ok(()));
}

/// `Budget::frame` is `Budget::step` with the clock's numbers and the time
/// between the frames' own beginnings; a frame said to begin before the
/// last took no time. (The instants are an origin and offsets from it: the
/// test waits for nothing.)
fn a_budget_fed_frames_keeps_the_time_between_them_itself(gpu: &Gpu) {
    let clock = FrameClock::new(&gpu.device, &gpu.queue);
    let period = std::time::Duration::from_micros(16_667);
    let origin = std::time::Instant::now();
    let (mut fed, mut stepped) = (Budget::new(0.1), Budget::new(0.1));
    fed.set_load(1.0);
    stepped.set_load(1.0);
    // Offsets (ms) of each frame's beginning: on time, then four late
    // frames in a row, one out of order, then on time for two seconds.
    let mut offsets = vec![0, 16, 32, 60, 88, 116, 144, 100];
    offsets.extend((1..=130).map(|i| 144 + i * 16));
    let (mut last, mut lowered) = (None, false);
    for at in offsets {
        let now = origin + std::time::Duration::from_millis(at);
        let wall = std::time::Duration::from_millis(last.map_or(0, |l: u64| at.saturating_sub(l)));
        last = Some(at);
        let load = fed.frame(&clock, now, period);
        let same = stepped.step(
            clock.frame(),
            clock.timed(),
            clock.reading(),
            wall.as_secs_f32() * 1000.0,
            period.as_secs_f32() * 1000.0,
        );
        assert_eq!(load, same, "at {at} ms");
        // By hand: whole until the fourth late frame in a row (the one
        // beginning at 144 ms), which takes a fifth off and holds until
        // there has been a second on time (after the late frame at 160 ms).
        if !lowered && at != 144 {
            assert_eq!(load, 1.0, "at {at} ms");
        } else if at <= 1100 {
            assert!((load - 0.8).abs() < 1e-5, "{load} at {at} ms");
        }
        lowered |= load < 1.0;
    }
    assert!(lowered, "four late frames took nothing off");
    assert!(fed.load() > 0.85, "two seconds on time won nothing back");
}

/// A game that draws one rectangle through whatever surface it is given,
/// as a windowed game would.
#[derive(Default)]
struct Card {
    gfx: Option<(Gpu, Surface, Painter)>,
    /// A size to make the surface before the next frame.
    resize: Cell<Option<[u32; 2]>>,
    frames: u32,
}

impl window::Game for Card {
    fn open(&mut self, ctx: &mut window::Ctx) -> Result<(), String> {
        let (gpu, surface) = Surface::open(ctx, &Options::default())?;
        let painter = Painter::new(&gpu.device, surface.format());
        self.gfx = Some((gpu, surface, painter));
        Ok(())
    }

    fn render(&mut self, _ctx: &mut window::Ctx, _blend: f32) -> Result<(), String> {
        let Some((gpu, surface, painter)) = &mut self.gfx else {
            return Err("no surface".into());
        };
        if let Some(size) = self.resize.take() {
            surface.resize(gpu, size)?;
        }
        let Some(frame) = surface.frame(gpu)? else {
            return Err("an offscreen surface skipped a frame".into());
        };
        let [w, h] = surface.size().map(|v| v as f32);
        let mut card = Paint::new(Rect::new(0.0, 0.0, w, h), 1.0);
        card.rect(Rect::new(1.0, 1.0, w - 2.0, h - 2.0), rgb(0xffffff));
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        painter.draw(
            gpu,
            &mut encoder,
            (&frame.view, surface.size()),
            Some(rgb(0x2050a0)),
            &[&card],
        );
        gpu.queue.submit([encoder.finish()]);
        frame.present(gpu);
        self.frames += 1;
        gpu.check().map_err(String::from)
    }
}

/// The width and height a PNG file says it has; the file must hold what
/// `Card` drew at that size (rows are stored as they are, uncompressed): a
/// row of blue, white from the second pixel to the last but one, blue.
fn png_size(path: &std::path::Path) -> [u32; 2] {
    let png = std::fs::read(path).unwrap();
    let wide = u32::from_be_bytes([png[16], png[17], png[18], png[19]]) as usize;
    let (blue, white) = ([0x20, 0x50, 0xa0, 0xff], [0xff; 4]);
    let mut row = blue.to_vec();
    row.extend(white.repeat(wide - 2));
    row.extend(blue);
    assert!(
        png.windows(row.len()).any(|w| w == row.as_slice()),
        "the drawn pixels are not in the saved frame"
    );
    // The first row is all blue: the card begins a pixel down.
    assert!(
        png.windows(wide * 4)
            .any(|w| w == blue.repeat(wide).as_slice())
    );
    assert_eq!(
        &png[..8],
        b"\x89PNG\r\n\x1a\n",
        "{} is no PNG",
        path.display()
    );
    let number = |at: usize| u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]);
    assert!(
        png.len() as u32 > number(16) * number(20) * 4,
        "too short for its pixels"
    );
    [number(16), number(20)]
}

/// In a scripted run with no window the game's surface is an offscreen
/// picture of the run's size, drawn into the same way, every frame; a
/// `shot` saves the frame as a PNG of the surface's size, and a resize
/// takes effect (none to a size with no pixels).
#[test]
fn a_scripted_run_draws_into_an_offscreen_surface_and_saves_the_frames_asked_for() {
    if device(&Options::default()).is_none() {
        return;
    }
    let config = window::Config::new("card");
    let mut run = window::Script::new(&config, || Ok(Card::default()), [24, 16], true).unwrap();
    let surface = |run: &window::Script<Card>| {
        let (_, surface, _) = run.game().gfx.as_ref().unwrap();
        (surface.size(), surface.format())
    };
    assert_eq!(
        surface(&run),
        ([24, 16], wgpu::TextureFormat::Rgba8UnormSrgb)
    );

    let answer = run.command("frames 3", &|| false).unwrap().unwrap();
    assert!(answer.starts_with("ok frames 3 "), "{answer}");
    // The surface told the run how long each frame waited for the GPU.
    assert!(
        answer.contains(" cpu ") && answer.contains(" gpu "),
        "{answer}"
    );
    assert!(run.game().frames >= 3);
    // "ok frames 3 ms p50 A p95 B max C cpu p50 D p95 E max F gpu p50 G p95
    // H max I": the whole frame's numbers first, and no part of a frame
    // longer than the frame.
    let words: Vec<&str> = answer.split_whitespace().collect();
    assert_eq!(
        (words[3], words[4], words[10], words[17]),
        ("ms", "p50", "cpu", "gpu"),
        "{answer}"
    );
    let number = |i: usize| words[i].parse::<f64>().unwrap();
    assert!(
        number(16) <= number(9) && number(23) <= number(9),
        "{answer}"
    );

    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let shot = |run: &mut window::Script<Card>, name: &str| {
        let path = folder.join(name);
        let _ = std::fs::remove_file(&path);
        let answer = run.command(&format!("shot {}", path.display()), &|| false);
        assert_eq!(answer, Ok(Some(format!("ok shot {}", path.display()))));
        let size = png_size(&path);
        let _ = std::fs::remove_file(&path);
        size
    };
    assert_eq!(shot(&mut run, "gpu-device-shot-1.png"), [24, 16]);
    // Frames not asked for are not saved.
    assert!(run.command("frames 1", &|| false).is_ok());
    assert!(!folder.join("gpu-device-shot-1.png").exists());

    run.game().resize.set(Some([10, 6]));
    assert_eq!(shot(&mut run, "gpu-device-shot-2.png"), [10, 6]);
    assert_eq!(surface(&run).0, [10, 6]);
    run.game().resize.set(Some([0, 9]));
    assert_eq!(shot(&mut run, "gpu-device-shot-3.png"), [10, 6]);
    assert_eq!(surface(&run).0, [10, 6]);
}

/// A headless run that draws no pictures has no window and no offscreen
/// surface: opening one is an error that says what to use instead.
#[test]
fn a_run_with_no_window_and_no_pictures_has_no_surface_to_open() {
    let config = window::Config::new("card");
    let Err(e) = window::Script::new(&config, || Ok(Card::default()), [24, 16], false) else {
        panic!("a surface opened with nothing to draw in");
    };
    assert!(
        e.contains("no window") && e.contains("Gpu::headless"),
        "{e}"
    );
}

/// A `Gpu` is a cheap, shared handle: dropping a clone does not wait for
/// the GPU (a game that clones it each frame would lose the overlap of
/// CPU and GPU work).
fn dropping_a_clone_of_the_gpu_does_not_wait_for_the_device(gpu: &Gpu) {
    let encoder = gpu.device.create_command_encoder(&Default::default());
    gpu.queue.submit([encoder.finish()]);
    // A work-done callback runs only when the device is polled: had the
    // drop waited on the GPU, this one would have run by the assert.
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = done.clone();
    gpu.queue
        .on_submitted_work_done(move || flag.store(true, std::sync::atomic::Ordering::SeqCst));
    drop(gpu.clone());
    assert!(
        !done.load(std::sync::atomic::Ordering::SeqCst),
        "dropping a clone polled the device"
    );
    wait(gpu);
    assert!(
        done.load(std::sync::atomic::Ordering::SeqCst),
        "the work was never done"
    );
}

// Each test below opens one device and runs on it the checks above that
// need the same kind of device (opening a device is most of a test's time).
// Each check ends by asking the device for errors, so one cannot leave a
// fault for the next.

/// The device itself and the painter, on one device.
#[test]
fn one_device_keeps_its_errors_reads_back_pictures_and_paints_them() {
    let Some(gpu) = device(&Options::default()) else {
        return;
    };
    a_headless_device_opens_clean_and_says_what_the_adapter_offers(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "a_headless_device_opens_clean_and_says_what_the_adapter_offers left an error on the device"
    );
    the_first_error_is_kept_for_the_next_check_and_the_device_goes_on(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "the_first_error_is_kept_for_the_next_check_and_the_device_goes_on left an error on the device"
    );
    a_pictures_bytes_are_its_pixels_with_no_row_padding(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "a_pictures_bytes_are_its_pixels_with_no_row_padding left an error on the device"
    );
    a_drawn_rectangle_is_its_colour_inside_and_the_clear_colour_outside(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "a_drawn_rectangle_is_its_colour_inside_and_the_clear_colour_outside left an error on the device"
    );
    a_clip_cuts_what_is_drawn_and_one_off_the_picture_draws_nothing(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "a_clip_cuts_what_is_drawn_and_one_off_the_picture_draws_nothing left an error on the device"
    );
    later_layers_cover_earlier_ones_and_no_clear_keeps_what_was_there(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "later_layers_cover_earlier_ones_and_no_clear_keeps_what_was_there left an error on the device"
    );
    rectangles_and_triangles_keep_their_order_frame_after_frame(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "rectangles_and_triangles_keep_their_order_frame_after_frame left an error on the device"
    );
    two_draws_before_one_submit_each_show_their_own_paint(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "two_draws_before_one_submit_each_show_their_own_paint left an error on the device"
    );
    drawn_text_lights_pixels_in_its_own_cells_only(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "drawn_text_lights_pixels_in_its_own_cells_only left an error on the device"
    );
    a_png_holds_an_rgba_picture_and_other_formats_give_their_own_bytes(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "a_png_holds_an_rgba_picture_and_other_formats_give_their_own_bytes left an error on the device"
    );
}

/// In a scripted run the budget goes by the run's own time alone: fed a
/// clock that reads the GPU's time, it does exactly what it does with no
/// clock at all, so two runs of one script draw the same frames.
fn in_a_scripted_run_the_budget_does_not_read_the_gpus_clock(gpu: &Gpu) {
    struct Idle;
    impl window::Game for Idle {
        fn render(&mut self, _: &mut window::Ctx, _: f32) -> Result<(), String> {
            Ok(())
        }
    }
    let run =
        window::Script::new(&window::Config::new("idle"), || Ok(Idle), [8, 8], false).unwrap();
    assert!(window::scripted());
    let mut clock = FrameClock::new(&gpu.device, &gpu.queue);
    let picture = Picture::new(gpu, [4, 4]);
    let period = std::time::Duration::from_micros(16_667);
    let ms = period.as_secs_f32() * 1000.0;
    let origin = std::time::Instant::now();
    let (mut fed, mut untimed) = (Budget::new(0.1), Budget::new(0.1));
    for i in 0..200u32 {
        clocked_frame(gpu, &mut clock, &picture, &["sim"]);
        let load = fed.frame(&clock, origin + period * i, period);
        let wall = if i == 0 { 0.0 } else { ms };
        assert_eq!(
            load,
            untimed.step(clock.frame(), false, None, wall, ms),
            "frame {i}"
        );
    }
    assert_eq!(fed.used(), None, "no reading was taken");
    assert!(clock.readings() > 0, "the clock read frames back");
    drop(run);
    assert!(!window::scripted());
    assert_eq!(gpu.check(), Ok(()));
}

/// A growing buffer is made at the first bytes (256 at least) and made
/// anew only when bytes no longer fit (to the next power of two); a write
/// of an odd length is padded, never refused; nothing written makes none.
fn a_dynamic_buffer_grows_only_when_its_bytes_no_longer_fit(gpu: &Gpu) {
    let mut d = gpu::Dynamic::new("test", wgpu::BufferUsages::VERTEX);
    assert!(d.buffer().is_none());
    assert!(!d.write(gpu, &[]));
    assert!(d.buffer().is_none() && d.is_empty());
    assert!(d.write(gpu, &[1u8; 100]), "the first write makes it");
    assert_eq!(d.buffer().unwrap().size(), 256);
    assert!(!d.write(gpu, &[2u8; 256]), "256 bytes fit 256");
    assert!(d.write(gpu, &[3u8; 257]), "257 do not");
    assert_eq!(d.buffer().unwrap().size(), 512);
    assert!(!d.write(gpu, &[4u8; 7]));
    assert_eq!(d.len(), 7);
    assert_eq!(gpu.check(), Ok(()));
}

/// A texture of bytes takes exactly its bytes: 2 x 2 RGBA is 16; 15 or 17
/// are refused naming the size, as is a format with no texel size and a
/// size too big to count.
fn a_texture_holds_exactly_its_bytes(gpu: &Gpu) {
    let f = wgpu::TextureFormat::Rgba8Unorm;
    assert!(gpu::texture_with(gpu, "t", [2, 2], f, &[7u8; 16]).is_ok());
    for n in [15, 17, 0] {
        let e = gpu::texture_with(gpu, "t", [2, 2], f, &vec![7u8; n]).unwrap_err();
        assert!(e.0.contains("2x2"), "{n}: {e}");
    }
    let half = wgpu::TextureFormat::Rgba16Float;
    assert!(gpu::texture_with(gpu, "h", [3, 1], half, &[0u8; 24]).is_ok());
    // A size whose bytes no number holds is refused, not a panic.
    let wide = wgpu::TextureFormat::Rgba32Float;
    let e = gpu::texture_with(gpu, "w", [u32::MAX, u32::MAX], wide, &[]).unwrap_err();
    assert!(e.0.contains("too big"), "{e}");
    assert_eq!(gpu.check(), Ok(()));
}

/// Depth, uploads, the untimed frame clock, the budget and clones, on one device.
#[test]
fn one_device_draws_depth_uploads_frames_and_clones() {
    let Some(gpu) = device(&Options::default()) else {
        return;
    };
    the_nearer_surface_is_seen_whichever_is_drawn_first(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "the_nearer_surface_is_seen_whichever_is_drawn_first left an error on the device"
    );
    a_depth_texture_is_made_at_any_size_and_sample_count_without_error(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "a_depth_texture_is_made_at_any_size_and_sample_count_without_error left an error on the device"
    );
    uploads_arrive_whole_on_the_gpu_a_budget_at_a_time(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "uploads_arrive_whole_on_the_gpu_a_budget_at_a_time left an error on the device"
    );
    a_clock_on_a_device_without_timestamps_draws_the_passes_and_times_nothing(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "a_clock_on_a_device_without_timestamps_draws_the_passes_and_times_nothing left an error on the device"
    );
    a_budget_fed_frames_keeps_the_time_between_them_itself(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "a_budget_fed_frames_keeps_the_time_between_them_itself left an error on the device"
    );
    a_dynamic_buffer_grows_only_when_its_bytes_no_longer_fit(&gpu);
    a_texture_holds_exactly_its_bytes(&gpu);
    dropping_a_clone_of_the_gpu_does_not_wait_for_the_device(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "dropping_a_clone_of_the_gpu_does_not_wait_for_the_device left an error on the device"
    );
}

/// The frame clock with the GPU's clock, on one device that has it.
#[test]
fn one_device_with_the_gpus_clock_times_its_frames() {
    let Some(gpu) = timed_device() else {
        return;
    };
    a_timed_frame_is_read_back_later_with_its_passes_in_order(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "a_timed_frame_is_read_back_later_with_its_passes_in_order left an error on the device"
    );
    passes_past_the_most_are_begun_untimed_and_a_frame_never_asked_for_is_skipped(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "passes_past_the_most_are_begun_untimed_and_a_frame_never_asked_for_is_skipped left an error on the device"
    );
    in_a_scripted_run_the_budget_does_not_read_the_gpus_clock(&gpu);
    assert_eq!(
        gpu.check(),
        Ok(()),
        "in_a_scripted_run_the_budget_does_not_read_the_gpus_clock left an error on the device"
    );
}
