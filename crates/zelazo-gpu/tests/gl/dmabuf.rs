//! Frames in a decoder's DMA-BUF, imported through EGL. The planes are in a real DMA-BUF made by udmabuf where
//! `/dev/udmabuf` opens, which every driver imports; otherwise a file stands in, which only llvmpipe maps (a hardware
//! driver refuses it and the frames are downloaded).

use std::{
    io::Write,
    os::fd::AsRawFd,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use zelazo_gpu::gl::DmaBufImporter;
use zelazo_layout::Rect;
use zelazo_scene::{DisplayList, Op};
use zelazo_video::{
    ColorMatrix, DRM_FORMAT_MOD_LINEAR, DmaBuf, DmaBufPlane, FrameBuffer, GpuSurface, PixelFormat, VideoFrame,
};

use super::{fixture::benches, strided};

struct FileSurface {
    _file: std::fs::File,
    dma_buf: DmaBuf,
    frame: VideoFrame,
    downloads: Arc<AtomicUsize>,
}

impl GpuSurface for FileSurface {
    fn dma_buf(&self) -> Option<&DmaBuf> {
        Some(&self.dma_buf)
    }

    fn download(&self) -> Option<VideoFrame> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        Some(self.frame.clone())
    }
}

/// The frames are in real DMA-BUFs, which every driver with an importer imports.
fn real_dma_bufs() -> bool {
    super::udmabuf::holding(&[0]).is_some()
}

fn surface_frame(format: PixelFormat, matrix: ColorMatrix, seed: u32, downloads: &Arc<AtomicUsize>) -> VideoFrame {
    surface_frame_at(format, strided::TILE, (matrix, seed), downloads)
}

fn surface_frame_at(
    format: PixelFormat,
    size: (u32, u32),
    (matrix, seed): (ColorMatrix, u32),
    downloads: &Arc<AtomicUsize>,
) -> VideoFrame {
    let (bytes, layout) = strided::strided_planes(format, size, seed);
    static FILES: AtomicUsize = AtomicUsize::new(0);
    let file = FILES.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("zelazo-dmabuf-{}-{file}", std::process::id()));
    let file = super::udmabuf::holding(&bytes).unwrap_or_else(|| {
        let mut file = std::fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .expect("a file standing in for a DMA-BUF");
        file.write_all(&bytes).expect("the planes written");
        std::fs::remove_file(&path).expect("the name removed, the open file stays");
        file
    });
    let planes = layout
        .iter()
        .map(|plane| DmaBufPlane {
            fd: file.as_raw_fd(),
            offset: u32::try_from(plane.offset).expect("a small offset"),
            pitch: u32::try_from(plane.stride).expect("a small stride"),
        })
        .collect();
    let shared: Arc<dyn FrameBuffer> = Arc::new(bytes);
    let in_memory = VideoFrame::from_planes(format, size, shared, &layout).expect("the planes in RAM");
    let surface = FileSurface {
        _file: file,
        dma_buf: DmaBuf {
            modifier: DRM_FORMAT_MOD_LINEAR,
            planes,
        },
        frame: in_memory,
        downloads: Arc::clone(downloads),
    };
    VideoFrame::from_surface(format, size, Arc::new(surface))
        .expect("a surface frame")
        .with_matrix(matrix)
}

#[test]
fn frames_in_a_dma_buf_are_imported_and_converted_as_the_cpu_converts_their_download() {
    let downloads = Arc::new(AtomicUsize::new(0));
    let (commands, assets) =
        strided::every_format_as(|format, matrix, seed| surface_frame(format, matrix, seed, &downloads));
    let list = DisplayList::from_iter(commands);
    let frames = list.commands.len();
    for mut bench in benches() {
        let importer = bench.context.dma_buf_importer();
        bench.renderer.set_dma_buf_importer(importer);
        let level = bench.level();
        let software = bench.context.describe().contains("llvmpipe");
        let imports = bench.renderer.imports_dma_buf();
        assert!(
            !software || importer.is_some(),
            "Mesa's EGL imports DMA-BUFs: {level:?}"
        );
        assert_eq!(imports, importer.is_some(), "{level:?}");
        let (drawn, stats) = bench.draw(&list, &assets);
        let reference = bench.reference(&list, &assets);
        let result = zelazo_raster_cpu::compare(&reference, &drawn, 1).expect("equal sizes");
        assert!(result.is_identical(), "{level:?}: {result:?}");
        if imports && (software || real_dma_bufs()) {
            assert_eq!(
                (stats.imported_frames, stats.texture_bytes),
                (frames, 0),
                "{level:?}: nothing through RAM"
            );
        }
    }
    assert!(
        downloads.load(Ordering::SeqCst) <= frames,
        "each frame downloaded at most once, for the reference"
    );
}

#[test]
fn frames_in_a_dma_buf_drawn_shrunk_are_sampled_from_the_level_the_cpu_samples() {
    let downloads = Arc::new(AtomicUsize::new(0));
    let (commands, assets) = strided::every_level_as(|format, size, seed| {
        surface_frame_at(format, size, (ColorMatrix::Bt709Limited, seed), &downloads)
    });
    let list = DisplayList::from_iter(commands);
    for mut bench in benches() {
        let importer = bench.context.dma_buf_importer();
        bench.renderer.set_dma_buf_importer(importer);
        let level = bench.level();
        let (drawn, stats) = bench.draw(&list, &assets);
        let reference = bench.reference(&list, &assets);
        let result = zelazo_raster_cpu::compare(&reference, &drawn, 2).expect("equal sizes");
        assert!(result.is_identical(), "{level:?}: {result:?}");
        if importer.is_some() && (bench.context.describe().contains("llvmpipe") || real_dma_bufs()) {
            assert_eq!(stats.imported_frames, list.commands.len(), "{level:?}");
        }
    }
}

#[test]
fn frames_imported_whole_are_converted_by_the_driver_close_to_the_cpu() {
    let downloads = Arc::new(AtomicUsize::new(0));
    let (commands, assets) = strided::every_format_at((36, 10), |format, matrix, seed| {
        surface_frame_at(format, (36, 10), (matrix, seed), &downloads)
    });
    // Each frame drawn once more at half its size, from its level: the mean of the driver's pixels.
    let halves: Vec<_> = commands
        .iter()
        .map(|command| {
            let mut half = command.clone();
            if let Op::Video { rect, .. } = &mut half.op {
                *rect = Rect::new(rect.x, rect.y + 80.0, 18.0, 5.0);
            }
            half
        })
        .collect();
    let list = DisplayList::from_iter(commands.into_iter().chain(halves));
    for mut bench in benches() {
        let importer = bench.context.dma_buf_importer().map(DmaBufImporter::whole_first);
        bench.renderer.set_dma_buf_importer(importer);
        let level = bench.level();
        let (drawn, stats) = bench.draw(&list, &assets);
        let reference = bench.reference(&list, &assets);
        let result = zelazo_raster_cpu::compare(&reference, &drawn, 2).expect("equal sizes");
        assert!(result.is_identical(), "{level:?}: {result:?}");
        if bench.context.describe().contains("llvmpipe") || (importer.is_some() && real_dma_bufs()) {
            assert_eq!(
                stats.imported_frames,
                list.commands.len(),
                "{level:?}: whole, or by planes where not"
            );
        }
    }
}

#[test]
fn an_rgba_dma_buf_is_imported_as_one_plane_of_four_bytes() {
    let downloads = Arc::new(AtomicUsize::new(0));
    let frame = surface_frame(PixelFormat::Rgba8, ColorMatrix::Bt709Limited, 7, &downloads);
    let op = zelazo_scene::Op::Video {
        rect: zelazo_layout::Rect::new(3.0, 4.0, strided::TILE.0 as f32, strided::TILE.1 as f32),
        source: "rgba".to_owned(),
        fit: zelazo_ir::MediaFit::Fill,
        tint: zelazo_theme::Color::white(),
        sampling: zelazo_ir::Sampling::Linear,
    };
    let list = DisplayList::from_iter(vec![zelazo_scene::Command::new(
        zelazo_ir::NodeKey::new("rgba"),
        zelazo_scene::Part::Fill,
        None,
        op,
    )]);
    let assets = zelazo_scene::MemoryAssets::default().with_video("rgba", frame);
    for mut bench in benches() {
        let importer = bench.context.dma_buf_importer();
        bench.renderer.set_dma_buf_importer(importer);
        let level = bench.level();
        let (drawn, stats) = bench.draw(&list, &assets);
        let reference = bench.reference(&list, &assets);
        let result = zelazo_raster_cpu::compare(&reference, &drawn, 1).expect("equal sizes");
        assert!(result.is_identical(), "{level:?}: {result:?}");
        if bench.context.describe().contains("llvmpipe") || (importer.is_some() && real_dma_bufs()) {
            assert_eq!((stats.imported_frames, stats.texture_bytes), (1, 0), "{level:?}");
        }
    }
}
