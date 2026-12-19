//! YUV video frames converted on the GPU against the CPU conversion of the reference renderer.
//! Needs a graphics adapter (lavapipe is enough); `ZELAZO_NO_GPU=1` says there is none.

use std::sync::Arc;

#[path = "common/strided.rs"]
mod strided;

use zelazo_gpu::{Gpu, OffscreenTarget, SceneRenderer, read_pixels, wgpu};
use zelazo_ir::NodeKey;
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, Frame, compare};
use zelazo_scene::{Assets, Command, DisplayList, Op, Part, Rgba8Image};
use zelazo_text::SharedText;
use zelazo_theme::Color;
use zelazo_video::{ColorMatrix, VideoFrame, byte_len};

const SIZE: (u32, u32) = (200, 120);
const BACKGROUND: Color = Color::rgb(24, 26, 32);

/// Swappable frames, so one renderer can be shown a stream.
#[derive(Default)]
struct Streams(Vec<(String, Arc<VideoFrame>)>);

impl Assets for Streams {
    fn image(&self, _: &str) -> Option<Arc<Rgba8Image>> {
        None
    }

    fn video_frame(&self, source: &str) -> Option<Arc<VideoFrame>> {
        self.0
            .iter()
            .find(|(name, _)| name == source)
            .map(|(_, frame)| Arc::clone(frame))
    }
}

/// Planes with gradients in every direction and a different pattern in each chroma plane, so a swapped plane or a
/// misplaced chroma sample shows.
fn planes(width: u32, height: u32, shift: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
    let y = (0..height)
        .flat_map(|row| (0..width).map(move |column| ((column * 7 + row * 3 + shift) % 220 + 16) as u8))
        .collect();
    let u = (0..ch)
        .flat_map(|_row| (0..cw).map(move |column| ((column * 9 + shift) % 200 + 28) as u8))
        .collect();
    let v = (0..ch)
        .flat_map(|row| (0..cw).map(move |_| ((row * 11 + shift) % 200 + 28) as u8))
        .collect();
    (y, u, v)
}

fn i420(width: u32, height: u32, shift: u32) -> VideoFrame {
    let (mut data, u, v) = planes(width, height, shift);
    data.extend(u);
    data.extend(v);
    VideoFrame::i420(width, height, data).expect("an I420 frame")
}

fn nv12(width: u32, height: u32, shift: u32) -> VideoFrame {
    let (y, u, v) = planes(width, height, shift);
    let uv: Vec<u8> = u.iter().zip(&v).flat_map(|(&u, &v)| [u, v]).collect();
    VideoFrame::nv12(width, height, [y, uv].concat()).expect("an NV12 frame")
}

fn video(rect: Rect, source: &str) -> Command {
    Command::new(
        NodeKey::new(source),
        Part::Fill,
        None,
        Op::Video {
            rect,
            source: source.to_owned(),
            fit: zelazo_ir::MediaFit::Fill,
            tint: Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        },
    )
}

#[test]
fn yuv_frames_converted_on_the_gpu_match_the_cpu_conversion() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    let mut reference = CpuRenderer::new(text);
    let list = DisplayList::from_iter(vec![
        video(Rect::new(4.0, 4.0, 63.0, 47.0), "odd"),
        video(Rect::new(80.0, 4.0, 64.0, 48.0), "nv12"),
        video(Rect::new(4.0, 60.0, 64.0, 48.0), "hd"),
    ]);
    let mut streams = Streams(vec![
        ("odd".to_owned(), Arc::new(i420(63, 47, 0))),
        ("nv12".to_owned(), Arc::new(nv12(64, 48, 5))),
        (
            "hd".to_owned(),
            Arc::new(i420(64, 48, 9).with_matrix(ColorMatrix::Bt709Limited)),
        ),
    ]);
    let mut draw = |streams: &Streams| {
        let stats = renderer.prepare(&gpu.device, &gpu.queue, &list, streams, SIZE, BACKGROUND);
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        renderer.draw(&mut encoder, &target.view);
        gpu.queue.submit([encoder.finish()]);
        let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
        let expected = reference
            .render(&list, SIZE.0, SIZE.1, BACKGROUND, streams)
            .expect("a reference frame");
        let drawn = Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame");
        (compare(&expected.frame, &drawn, 1).expect("equal sizes"), stats)
    };

    let (result, stats) = draw(&streams);
    assert!(
        result.is_identical(),
        "within 1 level of the CPU conversion: {result:?}"
    );
    assert_eq!((stats.textures, stats.texture_uploads, stats.missing_media), (3, 3, 0));
    let planes =
        byte_len(zelazo_video::PixelFormat::I420, 63, 47) + 2 * byte_len(zelazo_video::PixelFormat::I420, 64, 48);
    assert_eq!(stats.texture_bytes, planes, "only the planes go up, not RGBA");

    let (_, again) = draw(&streams);
    assert_eq!(again.texture_uploads, 0, "the same frame is not uploaded again");

    streams.0[1].1 = Arc::new(nv12(64, 48, 77));
    let (result, next) = draw(&streams);
    assert!(result.is_identical(), "{result:?}");
    assert_eq!(
        (next.textures, next.texture_uploads),
        (3, 1),
        "only the stream with a new frame"
    );
}

#[test]
fn a_fitted_frame_is_placed_as_the_cpu_places_it() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    let mut reference = CpuRenderer::new(text);
    let fitted = |rect, fit| {
        Command::new(
            NodeKey::new("camera"),
            Part::Fill,
            None,
            Op::Video {
                rect,
                source: "camera".to_owned(),
                fit,
                tint: Color::white(),
                sampling: zelazo_ir::Sampling::Linear,
            },
        )
    };
    let list = DisplayList::from_iter(vec![
        fitted(Rect::new(4.0, 4.0, 128.0, 48.0), zelazo_ir::MediaFit::Cover),
        fitted(Rect::new(4.0, 60.0, 128.0, 48.0), zelazo_ir::MediaFit::Contain),
    ]);
    let streams = Streams(vec![("camera".to_owned(), Arc::new(i420(64, 48, 3)))]);
    renderer.prepare(&gpu.device, &gpu.queue, &list, &streams, SIZE, BACKGROUND);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    let expected = reference
        .render(&list, SIZE.0, SIZE.1, BACKGROUND, &streams)
        .expect("a reference frame");
    let drawn = Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame");
    let result = compare(&expected.frame, &drawn, 8).expect("equal sizes");
    assert!(
        result.differing * 100 < result.total,
        "the same place, scaled within a few levels: {result:?}"
    );
}

#[test]
fn strided_frames_of_every_format_and_matrix_match_the_cpu_conversion() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let size = (160, 80);
    let target = OffscreenTarget::new(&gpu.device, size.0, size.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    let mut reference = CpuRenderer::new(text);
    let (commands, assets) = strided::every_format();
    let list = DisplayList::from_iter(commands);
    let stats = renderer.prepare(&gpu.device, &gpu.queue, &list, &assets, size, BACKGROUND);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    let expected = reference
        .render(&list, size.0, size.1, BACKGROUND, &assets)
        .expect("a reference frame");
    let drawn = Frame::from_rgba(size.0, size.1, pixels).expect("a frame");
    let result = compare(&expected.frame, &drawn, 1).expect("equal sizes");
    assert!(
        result.is_identical(),
        "within 1 level of the CPU conversion: {result:?}"
    );
    let planes: usize = strided::FORMATS
        .iter()
        .map(|&format| strided::MATRICES.len() * byte_len(format, strided::TILE.0, strided::TILE.1))
        .sum();
    assert_eq!(
        stats.texture_bytes, planes,
        "the planes without their padding, nothing converted on the CPU"
    );
}

struct Downloaded {
    frame: VideoFrame,
    downloads: Arc<std::sync::atomic::AtomicUsize>,
    dropped: Arc<std::sync::atomic::AtomicUsize>,
}

impl zelazo_video::GpuSurface for Downloaded {
    fn download(&self) -> Option<VideoFrame> {
        self.downloads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Some(self.frame.clone())
    }
}

impl Drop for Downloaded {
    fn drop(&mut self) {
        self.dropped.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[test]
fn a_surface_frame_wgpu_cannot_import_is_downloaded_once_and_not_kept_after_its_upload() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    use std::sync::atomic::{AtomicUsize, Ordering};
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    let mut reference = CpuRenderer::new(text);
    let (downloads, dropped) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let surface = Downloaded {
        frame: strided::strided(zelazo_video::PixelFormat::Nv12, (64, 48), ColorMatrix::Bt709Limited, 3),
        downloads: Arc::clone(&downloads),
        dropped: Arc::clone(&dropped),
    };
    let frame = VideoFrame::from_surface(zelazo_video::PixelFormat::Nv12, (64, 48), Arc::new(surface))
        .unwrap()
        .with_matrix(ColorMatrix::Bt709Limited);
    let list = DisplayList::from_iter(vec![video(Rect::new(4.0, 4.0, 64.0, 48.0), "camera")]);
    let mut streams = Streams(vec![("camera".to_owned(), Arc::new(frame))]);
    let stats = renderer.prepare(&gpu.device, &gpu.queue, &list, &streams, SIZE, BACKGROUND);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    let expected = reference
        .render(&list, SIZE.0, SIZE.1, BACKGROUND, &streams)
        .expect("a reference frame");
    let drawn = Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame");
    let result = compare(&expected.frame, &drawn, 1).expect("equal sizes");
    assert!(result.is_identical(), "{result:?}");
    assert_eq!((stats.imported_frames, downloads.load(Ordering::SeqCst)), (0, 1));
    streams.0.clear();
    assert_eq!(
        dropped.load(Ordering::SeqCst),
        1,
        "the renderer holds no frame it has uploaded"
    );
}

#[test]
fn turned_and_mirrored_frames_are_shown_as_the_cpu_shows_them() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let size = (132, 84);
    let target = OffscreenTarget::new(&gpu.device, size.0, size.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    let (commands, assets) = strided::every_orientation();
    let list = DisplayList::from_iter(commands);
    renderer.prepare(&gpu.device, &gpu.queue, &list, &assets, size, BACKGROUND);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    let expected = CpuRenderer::new(text)
        .render(&list, size.0, size.1, BACKGROUND, &assets)
        .expect("a reference frame");
    let drawn = Frame::from_rgba(size.0, size.1, pixels).expect("a frame");
    let result = compare(&expected.frame, &drawn, 1).expect("equal sizes");
    assert!(result.is_identical(), "{result:?}");
}

#[test]
fn frames_drawn_shrunk_are_sampled_from_the_level_the_cpu_samples() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    let size = (210, 126);
    let target = OffscreenTarget::new(&gpu.device, size.0, size.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    let (commands, assets) = strided::every_level();
    let list = DisplayList::from_iter(commands);
    renderer.prepare(&gpu.device, &gpu.queue, &list, &assets, size, BACKGROUND);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    let expected = CpuRenderer::new(text)
        .render(&list, size.0, size.1, BACKGROUND, &assets)
        .expect("a reference frame");
    let drawn = Frame::from_rgba(size.0, size.1, pixels).expect("a frame");
    let result = compare(&expected.frame, &drawn, 2).expect("equal sizes");
    assert!(result.is_identical(), "{result:?}");
}
