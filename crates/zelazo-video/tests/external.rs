//! Frames handed over by an external decoder: its pooled buffers and its GPU surfaces.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use zelazo_video::{
    ColorMatrix, DRM_FORMAT_MOD_LINEAR, DmaBuf, DmaBufPlane, GpuSurface, PixelFormat, PlaneLayout, Pool, RenderDevice,
    VideoError, VideoFrame, Videos,
};

fn nv12_4x2() -> Vec<u8> {
    [16, 60, 120, 235, 30, 90, 150, 200, 90, 240, 200, 60].to_vec()
}

#[test]
fn a_pooled_buffer_is_shown_without_a_copy_and_returns_to_the_pool_with_the_last_frame() {
    let pool: Pool<Vec<u8>> = Pool::default();
    let buffer = pool.take(|bytes| bytes.len() == 12, nv12_4x2);
    let address = buffer.get().unwrap().as_ptr();
    let layout = [
        PlaneLayout { offset: 0, stride: 4 },
        PlaneLayout { offset: 8, stride: 4 },
    ];
    let frame = VideoFrame::from_planes(PixelFormat::Nv12, (4, 2), Arc::new(buffer), &layout).unwrap();
    assert_eq!(
        frame.plane(0).unwrap().data().as_ptr(),
        address,
        "the decoder's own bytes"
    );
    let videos = Videos::new();
    videos.source("camera").push(frame.clone());
    let shown = videos.latest("camera").unwrap();
    drop(frame);
    assert_eq!(shown.rgba8(), VideoFrame::nv12(4, 2, nv12_4x2()).unwrap().rgba8());
    assert_eq!(pool.free(), 0, "still shown");
    drop(shown);
    videos.remove("camera");
    assert_eq!(pool.free(), 1, "back once nothing holds it");
    let again = pool.take(|bytes| bytes.len() == 12, Vec::new);
    assert_eq!(again.get().unwrap().as_ptr(), address, "taken again, not made");
    drop(again);
    let other = pool.take(|bytes| bytes.len() == 6, || vec![0; 6]);
    assert_eq!(
        (pool.made(), pool.taken(), pool.free()),
        (2, 3, 0),
        "a buffer of another size is dropped"
    );
    drop(other);
}

/// A surface whose download counts how often it ran, and which says when it is dropped.
struct Surface {
    dma_buf: Option<DmaBuf>,
    downloads: Arc<AtomicUsize>,
    dropped: Arc<AtomicUsize>,
    size: (u32, u32),
}

impl GpuSurface for Surface {
    fn dma_buf(&self) -> Option<&DmaBuf> {
        self.dma_buf.as_ref()
    }

    fn download(&self) -> Option<VideoFrame> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        VideoFrame::new(PixelFormat::Nv12, self.size.0, self.size.1, nv12_4x2()).ok()
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.dropped.fetch_add(1, Ordering::SeqCst);
    }
}

fn surface(size: (u32, u32), planes: usize) -> (Arc<dyn GpuSurface>, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let (downloads, dropped) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let plane = DmaBufPlane {
        fd: -1,
        offset: 0,
        pitch: 4,
    };
    let surface = Surface {
        dma_buf: Some(DmaBuf {
            modifier: DRM_FORMAT_MOD_LINEAR,
            planes: vec![plane; planes],
        }),
        downloads: Arc::clone(&downloads),
        dropped: Arc::clone(&dropped),
        size,
    };
    (Arc::new(surface), downloads, dropped)
}

#[test]
fn a_surface_frame_is_downloaded_once_for_whoever_needs_pixels_and_released_with_its_last_clone() {
    let (shared, downloads, dropped) = surface((4, 2), 2);
    let frame = VideoFrame::from_surface(PixelFormat::Nv12, (4, 2), shared)
        .unwrap()
        .with_matrix(ColorMatrix::Bt709Limited);
    assert!(frame.buffer().is_none() && frame.surface().is_some());
    assert_eq!(downloads.load(Ordering::SeqCst), 0, "nothing asked for pixels yet");
    let expected = VideoFrame::nv12(4, 2, nv12_4x2())
        .unwrap()
        .with_matrix(ColorMatrix::Bt709Limited);
    assert_eq!(frame.rgba8(), expected.rgba8());
    assert_eq!(frame.plane(1).unwrap().data(), expected.plane(1).unwrap().data());
    assert_eq!(downloads.load(Ordering::SeqCst), 1);
    let copy = frame.clone();
    assert_eq!(copy, frame, "the same surface");
    drop(frame);
    assert_eq!(dropped.load(Ordering::SeqCst), 0);
    drop(copy);
    assert_eq!(dropped.load(Ordering::SeqCst), 1);
}

#[test]
fn a_surface_with_the_wrong_planes_is_refused_and_a_download_that_does_not_fit_is_blank() {
    let (three, ..) = surface((4, 2), 3);
    assert_eq!(
        VideoFrame::from_surface(PixelFormat::Nv12, (4, 2), three).unwrap_err(),
        VideoError::PlaneCount {
            format: PixelFormat::Nv12,
            expected: 2,
            actual: 3,
        }
    );
    let (other, ..) = surface((2, 4), 2);
    let frame = VideoFrame::from_surface(PixelFormat::Nv12, (4, 2), other).unwrap();
    assert!(frame.plane(0).is_none());
    assert_eq!(frame.rgba8(), [0; 4 * 2 * 4]);
}

#[test]
fn the_render_device_is_unknown_until_a_window_sets_it() {
    let videos = Videos::new();
    assert_eq!(videos.render_device(), None);
    let device = RenderDevice {
        description: "OpenGL ES 3.2 on llvmpipe".to_owned(),
        drm_render_node: Some("/dev/dri/renderD128".into()),
        imports_dma_buf: true,
        native: None,
    };
    assert_eq!(
        videos.wait_render_device(Duration::from_millis(10)),
        None,
        "nobody told it"
    );
    let window_side = videos.clone();
    let told = device.clone();
    let window = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        window_side.set_render_device(Some(told));
    });
    let decoder_side = videos.source("camera");
    assert_eq!(
        decoder_side.wait_render_device(Duration::from_secs(5)),
        Some(device.clone())
    );
    window.join().unwrap();
    assert_eq!(videos.render_device(), Some(device));
}
