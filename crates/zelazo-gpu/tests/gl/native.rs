//! Frames whose planes the application makes into textures of the window's context itself (`GlPlanes`), as a vendor's
//! mapping of decoder memory would.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use glow::HasContext;
use zelazo_gpu::gl::GlPlanes;
use zelazo_ir::{MediaFit, NodeKey};
use zelazo_layout::Rect;
use zelazo_scene::{Command, DisplayList, MemoryAssets, Op, Part};
use zelazo_theme::Color;
use zelazo_video::{ColorMatrix, GpuSurface, PixelFormat, VideoFrame};

use super::{fixture::benches, strided};

const RG_EXT: u32 = 0x8227;

struct Decoded {
    planes: GlPlanes,
    in_memory: VideoFrame,
    downloads: Arc<AtomicUsize>,
}

impl GpuSurface for Decoded {
    fn native(&self) -> Option<&dyn std::any::Any> {
        Some(&self.planes)
    }

    fn download(&self) -> Option<VideoFrame> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        Some(self.in_memory.clone())
    }
}

/// One texture per plane in whatever context the renderer calls with: red, red and green, or RGBA.
fn plane_textures(gl: &glow::Context, planes: &[(usize, (u32, u32), Vec<u8>)]) -> Option<Vec<glow::Texture>> {
    let version = gl.version();
    let es2 = version.is_embedded && version.major < 3;
    planes
        .iter()
        .map(|(texel_bytes, (width, height), bytes)| {
            let (internal, format) = match (texel_bytes, es2) {
                (4, true) => (glow::RGBA, glow::RGBA),
                (4, false) => (glow::RGBA8, glow::RGBA),
                (2, true) => (RG_EXT, RG_EXT),
                (2, false) => (glow::RG8, glow::RG),
                (_, true) => (glow::LUMINANCE, glow::LUMINANCE),
                (_, false) => (glow::R8, glow::RED),
            };
            // SAFETY: the renderer calls with its context current.
            unsafe {
                let texture = gl.create_texture().ok()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    internal as i32,
                    *width as i32,
                    *height as i32,
                    0,
                    format,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(bytes)),
                );
                Some(texture)
            }
        })
        .collect()
}

fn decoded(in_memory: VideoFrame, imports: &Arc<AtomicUsize>, downloads: &Arc<AtomicUsize>) -> VideoFrame {
    let (format, size, matrix) = (
        in_memory.format(),
        (in_memory.width(), in_memory.height()),
        in_memory.matrix(),
    );
    VideoFrame::from_surface(format, size, Arc::new(decoded_surface(in_memory, imports, downloads)))
        .expect("a surface frame")
        .with_matrix(matrix)
}

fn decoded_surface(in_memory: VideoFrame, imports: &Arc<AtomicUsize>, downloads: &Arc<AtomicUsize>) -> Decoded {
    let format = in_memory.format();
    let planes: Vec<_> = in_memory
        .planes()
        .iter()
        .enumerate()
        .map(|(index, plane)| {
            let packed = plane
                .data()
                .chunks(plane.stride())
                .flat_map(|row| row.get(..plane.row_bytes()).unwrap_or(row));
            (
                format.texel_bytes(index),
                plane.size(),
                packed.copied().collect::<Vec<u8>>(),
            )
        })
        .collect();
    let imports = Arc::clone(imports);
    let gl_planes = GlPlanes::new(move |gl| {
        imports.fetch_add(1, Ordering::SeqCst);
        plane_textures(gl, &planes)
    });
    Decoded {
        planes: gl_planes,
        in_memory,
        downloads: Arc::clone(downloads),
    }
}

#[test]
fn textures_the_application_makes_are_converted_as_the_cpu_converts_their_download() {
    let (imports, downloads) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (commands, assets) = strided::every_format_as(|format, matrix, seed| {
        decoded(
            strided::strided(format, strided::TILE, matrix, seed),
            &imports,
            &downloads,
        )
    });
    let list = DisplayList::from_iter(commands);
    let frames = list.commands.len();
    for mut bench in benches() {
        let level = bench.level();
        let before = imports.load(Ordering::SeqCst);
        let (drawn, stats) = bench.draw(&list, &assets);
        let reference = bench.reference(&list, &assets);
        let result = zelazo_raster_cpu::compare(&reference, &drawn, 1).expect("equal sizes");
        assert!(result.is_identical(), "{level:?}: {result:?}");
        assert_eq!(
            (
                stats.imported_frames,
                stats.texture_bytes,
                imports.load(Ordering::SeqCst) - before
            ),
            (frames, 0, frames),
            "{level:?}: every frame from the application's textures, nothing through RAM"
        );
    }
    assert!(
        downloads.load(Ordering::SeqCst) <= frames,
        "downloaded only for the reference"
    );
}

#[test]
fn an_rgba_texture_is_copied_and_textures_that_do_not_fit_are_dropped_for_a_download() {
    let (imports, downloads) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let size = (24, 16);
    let rgba: Vec<u8> = (0..size.0 * size.1)
        .flat_map(|pixel| {
            [
                (pixel * 7 % 256) as u8,
                (pixel * 3 % 256) as u8,
                (pixel % 200) as u8,
                255,
            ]
        })
        .collect();
    let fitting = decoded(
        VideoFrame::rgba(size.0, size.1, rgba).expect("RGBA"),
        &imports,
        &downloads,
    );
    let wrong = Decoded {
        planes: GlPlanes::new(|gl| plane_textures(gl, &[(1, (24, 16), vec![9; 24 * 16])])),
        in_memory: strided::strided(PixelFormat::Nv12, size, ColorMatrix::Bt709Limited, 9),
        downloads: Arc::clone(&downloads),
    };
    let wrong = VideoFrame::from_surface(PixelFormat::Nv12, size, Arc::new(wrong))
        .expect("a surface frame")
        .with_matrix(ColorMatrix::Bt709Limited);
    let tile = |source: &str, x: f32| {
        let op = Op::Video {
            rect: Rect::new(x, 2.0, size.0 as f32, size.1 as f32),
            source: source.to_owned(),
            fit: MediaFit::Fill,
            tint: Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        };
        Command::new(NodeKey::new(source), Part::Fill, None, op)
    };
    let list = DisplayList::from_iter(vec![tile("rgba", 2.0), tile("wrong", 30.0)]);
    let assets = MemoryAssets::default()
        .with_video("rgba", fitting)
        .with_video("wrong", wrong);
    for mut bench in benches() {
        let level = bench.level();
        let (drawn, stats) = bench.draw(&list, &assets);
        let reference = bench.reference(&list, &assets);
        let result = zelazo_raster_cpu::compare(&reference, &drawn, 1).expect("equal sizes");
        assert!(result.is_identical(), "{level:?}: {result:?}");
        assert_eq!(
            stats.imported_frames, 1,
            "{level:?}: the RGBA texture; one texture does not fit an NV12 frame"
        );
    }
    assert!(
        downloads.load(Ordering::SeqCst) <= 2,
        "each frame downloaded at most once"
    );
}

/// The application's own drawing: two colors side by side and a band along the top, cleared into a texture through a
/// framebuffer of its own, then state left behind as careless drawing code leaves it.
fn drawn_by_the_application(gl: &glow::Context, (width, height): (u32, u32)) -> Option<Vec<glow::Texture>> {
    let version = gl.version();
    let es2 = version.is_embedded && version.major < 3;
    let (w, h) = (width as i32, height as i32);
    // SAFETY: the renderer calls with its context current.
    unsafe {
        let texture = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        let internal = if es2 { glow::RGBA } else { glow::RGBA8 };
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            internal as i32,
            w,
            h,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        let framebuffer = gl.create_framebuffer().ok()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(texture),
            0,
        );
        gl.viewport(0, 0, w, h);
        for (color, scissor) in DRAWN {
            let [r, g, b] = color.map(|channel| f32::from(channel) / 255.0);
            match scissor {
                Some((x, y, width, height)) => {
                    gl.enable(glow::SCISSOR_TEST);
                    gl.scissor(x, y, width.min(w), height.min(h));
                }
                None => gl.disable(glow::SCISSOR_TEST),
            }
            gl.clear_color(r, g, b, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
        let attributes = u32::try_from(gl.get_parameter_i32(glow::MAX_VERTEX_ATTRIBS)).unwrap_or(0);
        if !es2 {
            gl.bind_vertex_array(gl.create_vertex_array().ok());
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, gl.create_buffer().ok());
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 7);
        }
        for attribute in 0..attributes {
            gl.enable_vertex_attrib_array(attribute);
        }
        gl.bind_buffer(glow::ARRAY_BUFFER, gl.create_buffer().ok());
        gl.active_texture(glow::TEXTURE3);
        Some(vec![texture])
    }
}

/// What the application clears, in order: the whole, the left half, a band of four rows at the top (row 0 of a
/// texture is the top of a picture).
const DRAWN: [([u8; 3], Option<(i32, i32, i32, i32)>); 3] = [
    ([200, 40, 90], None),
    ([30, 160, 220], Some((0, 0, 16, 64))),
    ([250, 230, 10], Some((0, 0, 64, 4))),
];

fn drawn_in_ram((width, height): (u32, u32)) -> Vec<u8> {
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let [r, g, b] = match (x, y) {
                (_, 0..4) => DRAWN[2].0,
                (0..16, _) => DRAWN[1].0,
                _ => DRAWN[0].0,
            };
            [r, g, b, 255]
        })
        .collect()
}

#[test]
fn the_application_draws_into_its_texture_and_what_it_leaves_bound_does_not_reach_the_rest() {
    let size = (32, 20);
    let downloads = Arc::new(AtomicUsize::new(0));
    let drawn = Decoded {
        planes: GlPlanes::new(move |gl| drawn_by_the_application(gl, size)),
        in_memory: VideoFrame::rgba(size.0, size.1, drawn_in_ram(size)).expect("RGBA"),
        downloads: Arc::clone(&downloads),
    };
    let drawn = VideoFrame::from_surface(PixelFormat::Rgba8, size, Arc::new(drawn)).expect("a surface frame");
    let tile = |source: &str, x: f32, (width, height): (u32, u32)| {
        let op = Op::Video {
            rect: Rect::new(x, 3.0, width as f32, height as f32),
            source: source.to_owned(),
            fit: MediaFit::Fill,
            tint: Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        };
        Command::new(NodeKey::new(source), Part::Fill, None, op)
    };
    let list = DisplayList::from_iter(vec![
        tile("drawn", 2.0, size),
        tile("ram", 40.0, strided::TILE),
        super::fill("after", Rect::new(90.0, 3.0, 30.0, 20.0), 0.0, Color::rgb(90, 200, 120)),
    ]);
    let ram = strided::strided(PixelFormat::Nv12, strided::TILE, ColorMatrix::Bt709Limited, 4);
    let assets = MemoryAssets::default()
        .with_video("drawn", drawn)
        .with_video("ram", ram);
    for mut bench in benches() {
        let level = bench.level();
        let (drawn, stats) = bench.draw(&list, &assets);
        let reference = bench.reference(&list, &assets);
        let result = zelazo_raster_cpu::compare(&reference, &drawn, 1).expect("equal sizes");
        assert!(result.is_identical(), "{level:?}: {result:?}");
        assert_eq!(stats.imported_frames, 1, "{level:?}");
        assert!(stats.texture_bytes > 0, "{level:?}: the NV12 frame uploaded from RAM");
    }
}

#[test]
fn turned_frames_of_the_applications_textures_are_shown_as_the_cpu_shows_them() {
    let (imports, downloads) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (commands, assets) = strided::every_orientation_as(|format, seed| {
        let in_memory = strided::strided(format, (13, 7), ColorMatrix::Bt709Limited, seed);
        decoded(in_memory, &imports, &downloads)
    });
    let list = DisplayList::from_iter(commands);
    for mut bench in benches() {
        let level = bench.level();
        let (drawn, stats) = bench.draw(&list, &assets);
        let reference = bench.reference(&list, &assets);
        let result = zelazo_raster_cpu::compare(&reference, &drawn, 1).expect("equal sizes");
        assert!(result.is_identical(), "{level:?}: {result:?}");
        assert_eq!(
            stats.imported_frames,
            list.commands.len(),
            "{level:?}: RGBA turned in the pass too"
        );
    }
}

#[test]
fn the_applications_textures_drawn_shrunk_are_sampled_from_the_level_the_cpu_samples() {
    let (imports, downloads) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (commands, assets) = strided::every_level_as(|format, size, seed| {
        decoded(
            strided::strided(format, size, ColorMatrix::Bt601Full, seed),
            &imports,
            &downloads,
        )
    });
    let list = DisplayList::from_iter(commands);
    for mut bench in benches() {
        let level = bench.level();
        let (drawn, stats) = bench.draw(&list, &assets);
        let reference = bench.reference(&list, &assets);
        let result = zelazo_raster_cpu::compare(&reference, &drawn, 2).expect("equal sizes");
        assert!(result.is_identical(), "{level:?}: {result:?}");
        assert_eq!(stats.imported_frames, list.commands.len(), "{level:?}");
    }
}

/// A surface that counts how many of its kind are alive: a decoder's pool gets one back when it drops.
struct Counted {
    surface: Decoded,
    live: Arc<AtomicUsize>,
}

impl GpuSurface for Counted {
    fn native(&self) -> Option<&dyn std::any::Any> {
        self.surface.native()
    }

    fn download(&self) -> Option<VideoFrame> {
        self.surface.download()
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.live.fetch_sub(1, Ordering::SeqCst);
    }
}

#[test]
fn a_frame_drawn_from_the_applications_textures_is_let_go_once_the_stream_moves_on() {
    let (imports, downloads, live) = (
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicUsize::new(0)),
    );
    let size = (24, 16);
    let op = Op::Video {
        rect: Rect::new(2.0, 2.0, size.0 as f32, size.1 as f32),
        source: "stream".to_owned(),
        fit: MediaFit::Fill,
        tint: Color::white(),
        sampling: zelazo_ir::Sampling::Linear,
    };
    let list = DisplayList::from_iter(vec![Command::new(NodeKey::new("stream"), Part::Fill, None, op)]);
    for mut bench in benches() {
        let level = bench.level();
        let mut shown: Option<MemoryAssets> = None;
        for seed in 0..6 {
            let in_memory = strided::strided(PixelFormat::Nv12, size, ColorMatrix::Bt709Limited, seed);
            live.fetch_add(1, Ordering::SeqCst);
            let surface = Counted {
                surface: decoded_surface(in_memory, &imports, &downloads),
                live: Arc::clone(&live),
            };
            let frame = VideoFrame::from_surface(PixelFormat::Nv12, size, Arc::new(surface))
                .expect("a surface frame")
                .with_matrix(ColorMatrix::Bt709Limited);
            let assets = MemoryAssets::default().with_video("stream", frame);
            let (_, stats) = bench.draw(&list, &assets);
            assert_eq!(stats.imported_frames, 1, "{level:?}");
            drop(shown.replace(assets));
            assert_eq!(
                live.load(Ordering::SeqCst),
                1,
                "{level:?}: only the frame on screen is held"
            );
        }
        drop(shown);
        assert_eq!(
            live.load(Ordering::SeqCst),
            0,
            "{level:?}: the renderer holds no frame of its own"
        );
    }
}
