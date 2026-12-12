//! What `stats` tells of the video streams: how many frames came and were never shown, and where the shown frame
//! lies, so an agent can see whether a decoder's frames reach the screen without a copy.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use zelazo_video::{ColorMatrix, Orientation, PixelFormat, ProducerReport, RenderDevice, Showing, VideoFrame, Videos};

/// Where the pixels of a frame are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameMemory {
    /// Planes in RAM (`VideoFrame::from_planes`, `VideoFrame::new`).
    Ram,
    /// A decoder's surface exported as a DMA-BUF, which OpenGL imports.
    DmaBuf,
    /// A decoder's surface as textures of the renderer's own device (`zelazo_gpu::WgpuPlanes`, `gl::GlPlanes`).
    RendererTextures,
    /// A decoder's surface every renderer downloads.
    DownloadOnly,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShownFrame {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub matrix: ColorMatrix,
    /// How the stored picture of `width` by `height` is turned to be shown.
    #[serde(default, skip_serializing_if = "upright")]
    pub orientation: Orientation,
    pub memory: FrameMemory,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde hands `skip_serializing_if` a reference"
)]
fn upright(orientation: &Orientation) -> bool {
    orientation.is_upright()
}

impl ShownFrame {
    fn of(frame: &VideoFrame) -> Self {
        let memory = match frame.surface() {
            None => FrameMemory::Ram,
            Some(surface) if surface.dma_buf().is_some() => FrameMemory::DmaBuf,
            Some(surface) if surface.native().is_some() => FrameMemory::RendererTextures,
            Some(_) => FrameMemory::DownloadOnly,
        };
        Self {
            width: frame.width(),
            height: frame.height(),
            format: frame.format(),
            matrix: frame.matrix(),
            orientation: frame.orientation(),
            memory,
        }
    }
}

/// What a stream's producer said of its work (`FrameSource::report`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProducerStats {
    pub name: String,
    pub received: u64,
    pub made: u64,
    pub skipped: u64,
    pub failed: u64,
    pub frame_time_us: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl ProducerStats {
    fn of(report: ProducerReport) -> Self {
        Self {
            name: report.name,
            received: report.received,
            made: report.made,
            skipped: report.skipped,
            failed: report.failed,
            frame_time_us: u64::try_from(report.frame_time.as_micros()).unwrap_or(u64::MAX),
            last_error: report.last_error,
        }
    }
}

/// One stream: frames published, those a newer one replaced before the window took them, those presented, the current
/// one (`None` while a stream waits for its first), where the last frame drawn shows it, as its decoder is told, and
/// what the producer reported.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoStreamStats {
    pub published: u64,
    pub replaced_unseen: u64,
    pub last_sequence: u64,
    /// Frames a window put on screen (in tests: frames rendered).
    pub presented: u64,
    pub frame: Option<ShownFrame>,
    pub showing: Showing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer: Option<ProducerStats>,
}

/// What the window draws video with, as decoders are told (`Videos::render_device`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoDevice {
    pub description: String,
    pub drm_render_node: Option<String>,
    pub imports_dma_buf: bool,
    /// The renderer hands decoders its own device to make textures on (wgpu).
    pub renderer_textures: bool,
}

impl VideoDevice {
    fn of(device: &RenderDevice) -> Self {
        Self {
            description: device.description.clone(),
            drm_render_node: device.drm_render_node.as_ref().map(|node| node.display().to_string()),
            imports_dma_buf: device.imports_dma_buf,
            renderer_textures: device.native.is_some(),
        }
    }
}

pub(crate) fn streams(videos: &Videos) -> BTreeMap<String, VideoStreamStats> {
    videos
        .stats()
        .into_iter()
        .map(|(source, stats)| {
            let frame = videos.latest(&source).map(|frame| ShownFrame::of(&frame));
            let stream = VideoStreamStats {
                published: stats.published,
                replaced_unseen: stats.replaced_unseen,
                last_sequence: stats.last_sequence,
                presented: stats.presented,
                frame,
                showing: videos.showing(&source),
                producer: videos.producer(&source).map(ProducerStats::of),
            };
            (source, stream)
        })
        .collect()
}

pub(crate) fn device(videos: &Videos) -> Option<VideoDevice> {
    videos.render_device().as_ref().map(VideoDevice::of)
}
