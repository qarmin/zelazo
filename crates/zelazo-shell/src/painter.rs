use std::sync::Arc;

use web_time::Instant;
use winit::window::Window;
use zelazo_gpu::{GpuError, SceneFrameStats};
use zelazo_raster_cpu::Frame as Picture;

use crate::frame::Frame;
#[cfg(feature = "glow")]
use crate::glow::GlowPainter;
#[cfg(feature = "cpu")]
use crate::soft::SoftPainter;
#[cfg(feature = "wgpu")]
use crate::wgpu_painter::GpuPainter;

/// More damaged regions than this are merged into this many (`zelazo_gpu::merged_regions`): each costs a pass over
/// the draw calls of the frame.
#[cfg(any(feature = "wgpu", feature = "glow"))]
pub(crate) const MAX_SCISSORED_REGIONS: usize = 16;

/// Everything that puts pixels into the window. It lives on the render thread, or on the window thread when
/// there is none.
pub(crate) enum Painter {
    #[cfg(feature = "wgpu")]
    Gpu(Box<GpuPainter>),
    /// The display list drawn with OpenGL, for devices whose driver wgpu cannot use.
    #[cfg(feature = "glow")]
    Glow(Box<GlowPainter>),
    /// The CPU renderer's frame straight into the window's buffer, no graphics API in between.
    #[cfg(feature = "cpu")]
    Soft(Box<SoftPainter>),
    /// A browser hands out the adapter and the device through promises: until they come, frames are not shown.
    #[cfg(all(target_family = "wasm", feature = "wgpu"))]
    Pending,
}

impl Painter {
    pub fn resize(&mut self, width: u32, height: u32) {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Gpu(painter) => painter.resize(width, height),
            #[cfg(feature = "glow")]
            Self::Glow(painter) => painter.resize(width, height),
            #[cfg(feature = "cpu")]
            Self::Soft(painter) => painter.resize(width, height),
            #[cfg(all(target_family = "wasm", feature = "wgpu"))]
            Self::Pending => {}
        }
    }

    /// Lets go of the window's surface and keeps the rest; false when this painter cannot, and has to be dropped.
    #[cfg_attr(
        not(feature = "wgpu"),
        expect(clippy::needless_pass_by_ref_mut, reason = "only the wgpu painter changes")
    )]
    pub fn suspend(&mut self) -> bool {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Gpu(painter) => {
                painter.suspend();
                true
            }
            #[cfg(any(feature = "glow", feature = "cpu", target_family = "wasm"))]
            _ => false,
        }
    }

    #[cfg_attr(
        not(feature = "wgpu"),
        expect(
            clippy::needless_pass_by_ref_mut,
            clippy::unnecessary_wraps,
            reason = "only the wgpu painter changes, and can fail"
        )
    )]
    pub fn resume(&mut self, window: &Arc<Window>) -> Result<(), GpuError> {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Gpu(painter) => painter.resume(window),
            #[cfg(any(feature = "glow", feature = "cpu", target_family = "wasm"))]
            _ => {
                let _ = window;
                Ok(())
            }
        }
    }

    pub fn show(&mut self, frame: Frame) -> Result<Report, GpuError> {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Gpu(painter) => painter.show(frame),
            #[cfg(feature = "glow")]
            Self::Glow(painter) => painter.show(frame),
            #[cfg(feature = "cpu")]
            Self::Soft(painter) => painter.show(frame),
            #[cfg(all(target_family = "wasm", feature = "wgpu"))]
            Self::Pending => Ok(Report::lost(frame.content.into_pixels(), false)),
        }
    }

    /// Breaks the painter for `ZELAZO_FAIL_FRAME`: wgpu loses its device and finds out as it would of a real loss.
    #[cfg_attr(
        not(any(feature = "glow", feature = "cpu", target_family = "wasm")),
        expect(clippy::unnecessary_wraps, reason = "the other painters fail at once")
    )]
    pub fn fail(&self) -> Result<(), GpuError> {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Gpu(painter) => {
                painter.lose_device();
                Ok(())
            }
            #[cfg(any(feature = "glow", feature = "cpu", target_family = "wasm"))]
            _ => Err(GpuError::Surface(format!(
                "{} asked for it",
                crate::fallback::FAIL_VARIABLE
            ))),
        }
    }

    /// The frame the window holds, as its renderer drew it; the debug overlay is not part of it.
    #[cfg_attr(
        not(any(feature = "wgpu", feature = "glow")),
        expect(
            clippy::needless_pass_by_ref_mut,
            reason = "reading a GPU frame back takes the painter"
        )
    )]
    pub fn capture(&mut self) -> Result<Picture, String> {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Gpu(painter) => picture(painter.frame.read_pixels(&painter.gpu.device, &painter.gpu.queue)),
            #[cfg(feature = "glow")]
            Self::Glow(painter) => picture(painter.read_pixels()),
            #[cfg(feature = "cpu")]
            Self::Soft(_) => Err(
                "this window shows the reference frame itself, without a graphics card in between: there is nothing else to read"
                    .to_owned(),
            ),
            #[cfg(all(target_family = "wasm", feature = "wgpu"))]
            Self::Pending => Err("the browser has not given the page a graphics device yet".to_owned()),
        }
    }
}

#[cfg(any(feature = "wgpu", feature = "glow"))]
type Pixels = ((u32, u32), Vec<u8>);

#[cfg(any(feature = "wgpu", feature = "glow"))]
fn picture(read: Result<Option<Pixels>, GpuError>) -> Result<Picture, String> {
    let ((width, height), rgba) = read
        .map_err(|error| error.to_string())?
        .ok_or("the window has not drawn a frame yet")?;
    Picture::from_rgba(width, height, rgba).map_err(|error| error.to_string())
}

/// The numbers of a frame that reached the screen.
pub(crate) struct Shown {
    pub bytes: u64,
    pub regions: u64,
    pub scene: Option<SceneFrameStats>,
    /// From the start of building the frame to the last command for the GPU, and from there to the present.
    pub paint_us: u64,
    pub present_us: u64,
    /// What the GPU spent on the newest frame whose time came back, a frame or more before this one.
    pub gpu_us: Option<u64>,
}

/// What became of a frame.
#[derive(Default)]
pub(crate) struct Report {
    pub shown: Option<Shown>,
    /// The window does not show the frame, so the next one must be presented even when nothing changes.
    pub lost: bool,
    /// The surface was configured again and is ready for another try right away.
    pub retry: bool,
    /// The pixel buffer of a CPU frame, to be filled again.
    pub pixels: Option<Vec<u8>>,
}

impl Report {
    pub(crate) fn lost(pixels: Option<Vec<u8>>, retry: bool) -> Self {
        Self {
            shown: None,
            lost: true,
            retry,
            pixels,
        }
    }
}

pub(crate) fn micros(from: Instant, to: Instant) -> u64 {
    u64::try_from((to - from).as_micros()).unwrap_or(u64::MAX)
}
