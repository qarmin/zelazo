//! Frames a decoder made as textures of the window's own wgpu device, drawn without a copy through RAM.
//! Needs a graphics adapter (lavapipe is enough); `ZELAZO_NO_GPU=1` says there is none.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[path = "common/strided.rs"]
#[expect(
    dead_code,
    reason = "the frames are made here, not by every_format or every_orientation"
)]
mod strided;
#[cfg(target_os = "linux")]
#[path = "common/udmabuf.rs"]
mod udmabuf;

use zelazo_gpu::{Gpu, OffscreenTarget, SceneFrameStats, SceneRenderer, WgpuDevice, WgpuPlanes, read_pixels, wgpu};
use zelazo_ir::{MediaFit, NodeKey};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, Frame, compare};
use zelazo_scene::{Command, DisplayList, MemoryAssets, Op, Part};
use zelazo_text::SharedText;
use zelazo_theme::Color;
use zelazo_video::{
    ColorMatrix, DRM_FORMAT_MOD_LINEAR, DmaBuf, DmaBufPlane, FrameBuffer, GpuSurface, PixelFormat, VideoFrame,
};

const BACKGROUND: Color = Color::rgb(24, 26, 32);

/// What a decoder on the window's device hands over: its textures, and the same picture in RAM for a renderer that
/// cannot sample them.
struct Decoded {
    planes: WgpuPlanes,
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

/// The planes of `in_memory` written into textures of `device` as a decoder would write them.
fn decoded(device: &WgpuDevice, in_memory: VideoFrame, downloads: &Arc<AtomicUsize>) -> VideoFrame {
    let format = in_memory.format();
    let textures = in_memory
        .planes()
        .iter()
        .enumerate()
        .map(|(index, plane)| {
            let (texel, usage) = match (format, format.texel_bytes(index)) {
                (PixelFormat::Rgba8, _) => (wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::COPY_SRC),
                (_, 2) => (wgpu::TextureFormat::Rg8Unorm, wgpu::TextureUsages::TEXTURE_BINDING),
                _ => (wgpu::TextureFormat::R8Unorm, wgpu::TextureUsages::TEXTURE_BINDING),
            };
            let (width, height) = plane.size();
            let texture = device.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("decoder plane"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: texel,
                usage: usage | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            device.queue.write_texture(
                texture.as_image_copy(),
                plane.data(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(plane.stride() as u32),
                    rows_per_image: None,
                },
                texture.size(),
            );
            texture
        })
        .collect();
    let (size, matrix) = ((in_memory.width(), in_memory.height()), in_memory.matrix());
    let surface = Decoded {
        planes: WgpuPlanes::new(device, textures),
        in_memory,
        downloads: Arc::clone(downloads),
    };
    VideoFrame::from_surface(format, size, Arc::new(surface))
        .expect("a surface frame")
        .with_matrix(matrix)
}

/// The list drawn by wgpu and by the CPU renderer, with the GPU frame's statistics.
fn drawn_and_reference(
    gpu: &Gpu,
    list: &DisplayList,
    assets: &MemoryAssets,
    size: (u32, u32),
) -> (Frame, Frame, SceneFrameStats) {
    let text = SharedText::new();
    let target = OffscreenTarget::new(&gpu.device, size.0, size.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone());
    let stats = renderer.prepare(&gpu.device, &gpu.queue, list, assets, size, BACKGROUND);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    let drawn = Frame::from_rgba(size.0, size.1, pixels).expect("a frame");
    let reference = CpuRenderer::new(text)
        .render(list, size.0, size.1, BACKGROUND, assets)
        .expect("a reference frame")
        .frame;
    (drawn, reference, stats)
}

fn native_device(gpu: &Gpu) -> WgpuDevice {
    gpu.render_device()
        .native::<WgpuDevice>()
        .cloned()
        .expect("a wgpu render device carries its device")
}

#[test]
fn decoder_textures_of_every_format_are_converted_as_the_cpu_converts_their_download() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let device = native_device(gpu);
    let downloads = Arc::new(AtomicUsize::new(0));
    let (commands, assets) = strided::every_format_as(|format, matrix, seed| {
        decoded(
            &device,
            strided::strided(format, strided::TILE, matrix, seed),
            &downloads,
        )
    });
    let list = DisplayList::from_iter(commands);
    let (drawn, reference, stats) = drawn_and_reference(gpu, &list, &assets, (160, 80));
    let result = compare(&reference, &drawn, 1).expect("equal sizes");
    assert!(
        result.is_identical(),
        "within 1 level of the CPU conversion: {result:?}"
    );
    assert_eq!(
        (stats.imported_frames, stats.texture_bytes),
        (list.commands.len(), 0),
        "nothing through RAM"
    );
    assert_eq!(
        downloads.load(Ordering::SeqCst),
        list.commands.len(),
        "downloaded only for the CPU reference"
    );
}

#[test]
fn an_rgba_texture_is_copied_on_the_gpu_and_textures_that_do_not_fit_are_downloaded() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let device = native_device(gpu);
    let downloads = Arc::new(AtomicUsize::new(0));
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
        &device,
        VideoFrame::rgba(size.0, size.1, rgba).expect("RGBA"),
        &downloads,
    );
    let wrong = Decoded {
        planes: WgpuPlanes::new(&device, Vec::new()),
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
    let before = downloads.load(Ordering::SeqCst);
    let (drawn, reference, stats) = drawn_and_reference(gpu, &list, &assets, (60, 20));
    let result = compare(&reference, &drawn, 1).expect("equal sizes");
    assert!(result.is_identical(), "{result:?}");
    assert_eq!(
        stats.imported_frames, 1,
        "the RGBA texture; the empty planes do not fit an NV12 frame"
    );
    assert_eq!(
        downloads.load(Ordering::SeqCst) - before,
        2,
        "both frames once, shared by the GPU and the reference"
    );
}

/// What a decoder still holds after a window got a new device, and what it made for another window.
#[test]
fn textures_of_another_device_are_downloaded() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let other = Gpu::headless().expect("a second device");
    let downloads = Arc::new(AtomicUsize::new(0));
    let (commands, assets) = strided::every_format_as(|format, matrix, seed| {
        decoded(
            &native_device(&other),
            strided::strided(format, strided::TILE, matrix, seed),
            &downloads,
        )
    });
    let list = DisplayList::from_iter(commands);
    let (drawn, reference, stats) = drawn_and_reference(gpu, &list, &assets, (160, 80));
    let result = compare(&reference, &drawn, 1).expect("equal sizes");
    assert!(result.is_identical(), "{result:?}");
    assert_eq!(stats.imported_frames, 0);
}

#[test]
fn turned_frames_of_decoder_textures_are_shown_as_the_cpu_shows_them() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let device = native_device(gpu);
    let downloads = Arc::new(AtomicUsize::new(0));
    let (commands, assets) = strided::every_orientation_as(|format, seed| {
        decoded(
            &device,
            strided::strided(format, (13, 7), ColorMatrix::Bt709Limited, seed),
            &downloads,
        )
    });
    let list = DisplayList::from_iter(commands);
    let (drawn, reference, stats) = drawn_and_reference(gpu, &list, &assets, (132, 84));
    let result = compare(&reference, &drawn, 1).expect("equal sizes");
    assert!(result.is_identical(), "{result:?}");
    assert_eq!(
        stats.imported_frames,
        list.commands.len() - 7,
        "every turned RGBA texture (7 of 8 orientations) is taken from RAM, the rest sampled where they are"
    );
}

#[test]
fn decoder_textures_drawn_shrunk_are_sampled_from_the_level_the_cpu_samples() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let device = native_device(gpu);
    let downloads = Arc::new(AtomicUsize::new(0));
    let (commands, assets) = strided::every_level_as(|format, size, seed| {
        decoded(
            &device,
            strided::strided(format, size, ColorMatrix::Bt709Full, seed),
            &downloads,
        )
    });
    let list = DisplayList::from_iter(commands);
    let (drawn, reference, stats) = drawn_and_reference(gpu, &list, &assets, (210, 126));
    let result = compare(&reference, &drawn, 2).expect("equal sizes");
    assert!(result.is_identical(), "{result:?}");
    assert_eq!(stats.imported_frames, list.commands.len());
}

/// A decoder's frame in a DMA-BUF; a file stands in for it, which Vulkan drivers refuse, so on a driver without
/// DMA-BUF import (lavapipe) this shows the frames are downloaded instead.
struct FileSurface {
    _file: std::fs::File,
    dma_buf: DmaBuf,
    in_memory: VideoFrame,
    downloads: Arc<AtomicUsize>,
}

impl GpuSurface for FileSurface {
    fn dma_buf(&self) -> Option<&DmaBuf> {
        Some(&self.dma_buf)
    }

    fn download(&self) -> Option<VideoFrame> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        Some(self.in_memory.clone())
    }
}

fn in_a_file(format: PixelFormat, matrix: ColorMatrix, seed: u32, downloads: &Arc<AtomicUsize>) -> VideoFrame {
    use std::io::Write;

    let (bytes, layout) = strided::strided_planes(format, strided::TILE, seed);
    let path = std::env::temp_dir().join(format!("zelazo-wgpu-dmabuf-{}-{seed}", std::process::id()));
    let mut file = std::fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .expect("a file standing in for a DMA-BUF");
    file.write_all(&bytes).expect("the planes written");
    std::fs::remove_file(&path).expect("the name removed, the open file stays");
    surface_frame(file, (format, matrix), bytes, &layout, downloads)
}

#[cfg(target_os = "linux")]
fn in_a_udmabuf(
    format: PixelFormat,
    matrix: ColorMatrix,
    seed: u32,
    downloads: &Arc<AtomicUsize>,
) -> Option<VideoFrame> {
    let (bytes, layout) = strided::strided_planes(format, strided::TILE, seed);
    let file = udmabuf::holding(&bytes)?;
    Some(surface_frame(file, (format, matrix), bytes, &layout, downloads))
}

#[cfg(unix)]
fn raw_fd(file: &std::fs::File) -> i32 {
    use std::os::fd::AsRawFd;

    file.as_raw_fd()
}

#[cfg(not(unix))]
fn raw_fd(_file: &std::fs::File) -> i32 {
    -1
}

fn surface_frame(
    file: std::fs::File,
    (format, matrix): (PixelFormat, ColorMatrix),
    bytes: Vec<u8>,
    layout: &[zelazo_video::PlaneLayout],
    downloads: &Arc<AtomicUsize>,
) -> VideoFrame {
    let planes = layout
        .iter()
        .map(|plane| DmaBufPlane {
            fd: raw_fd(&file),
            offset: u32::try_from(plane.offset).expect("a small offset"),
            pitch: u32::try_from(plane.stride).expect("a small stride"),
        })
        .collect();
    let shared: Arc<dyn FrameBuffer> = Arc::new(bytes);
    let in_memory = VideoFrame::from_planes(format, strided::TILE, shared, layout).expect("the planes in RAM");
    let surface = FileSurface {
        _file: file,
        dma_buf: DmaBuf {
            modifier: DRM_FORMAT_MOD_LINEAR,
            planes,
        },
        in_memory,
        downloads: Arc::clone(downloads),
    };
    VideoFrame::from_surface(format, strided::TILE, Arc::new(surface))
        .expect("a surface frame")
        .with_matrix(matrix)
}

#[test]
fn dma_buf_frames_are_imported_where_vulkan_can_and_downloaded_where_it_cannot() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let imports = gpu.render_device().imports_dma_buf;
    assert!(!imports || cfg!(target_os = "linux"));
    let downloads = Arc::new(AtomicUsize::new(0));
    let (commands, assets) =
        strided::every_format_as(|format, matrix, seed| in_a_file(format, matrix, seed, &downloads));
    let list = DisplayList::from_iter(commands);
    let (drawn, reference, stats) = drawn_and_reference(gpu, &list, &assets, (160, 80));
    let result = compare(&reference, &drawn, 1).expect("equal sizes");
    assert!(result.is_identical(), "{result:?}");
    if !imports {
        assert_eq!(stats.imported_frames, 0);
        assert_eq!(
            downloads.load(Ordering::SeqCst),
            list.commands.len(),
            "each frame downloaded once, for the window and the CPU reference"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn frames_in_a_real_dma_buf_are_imported_by_a_hardware_vulkan_driver() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    if !gpu.render_device().imports_dma_buf {
        return;
    }
    let downloads = Arc::new(AtomicUsize::new(0));
    let probe = in_a_udmabuf(PixelFormat::Nv12, ColorMatrix::Bt709Limited, 0, &downloads);
    if probe.is_none() {
        return;
    }
    let (commands, assets) = strided::every_format_as(|format, matrix, seed| {
        in_a_udmabuf(format, matrix, seed, &downloads).expect("a udmabuf as the first one")
    });
    let list = DisplayList::from_iter(commands);
    let (drawn, reference, stats) = drawn_and_reference(gpu, &list, &assets, (160, 80));
    let result = compare(&reference, &drawn, 1).expect("equal sizes");
    assert!(result.is_identical(), "{result:?}");
    assert_eq!(stats.imported_frames, list.commands.len(), "nothing through RAM");
}
