use std::{collections::HashMap, sync::Arc};

use zelazo_video::VideoFrame;

/// 8-bit RGBA with straight (not premultiplied) alpha, row by row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgba8Image {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Rgba8Image {
    pub fn is_consistent(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.data.len() as u64 == u64::from(self.width) * u64::from(self.height) * 4
    }
}

/// Where the renderer gets pixels for image, video and canvas commands.
pub trait Assets {
    fn image(&self, source: &str) -> Option<Arc<Rgba8Image>>;

    /// The current frame of a video stream, in whichever pixel format it came.
    fn video_frame(&self, _source: &str) -> Option<Arc<VideoFrame>> {
        None
    }

    /// The stream is announced and its first frame has not come yet: the video is drawn as nothing, with no
    /// placeholder and no diagnostic.
    fn video_waiting(&self, _source: &str) -> bool {
        false
    }

    fn canvas(&self, _source: &str) -> Option<Arc<Rgba8Image>> {
        None
    }

    /// The image named `source` is white and only there to be tinted (an SVG icon as a mask).
    fn is_mask(&self, _source: &str) -> bool {
        false
    }

    /// The source to draw an image named `source` with on a display of `factor` pixels per unit of layout, when
    /// these assets make pictures at any size (an SVG icon drawn sharp at 1.5 instead of a stretched bitmap); `None`
    /// keeps `source`.
    fn scaled_source(&self, _source: &str, _factor: f32) -> Option<String> {
        None
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoAssets;

impl Assets for NoAssets {
    fn image(&self, _source: &str) -> Option<Arc<Rgba8Image>> {
        None
    }
}

/// Fixed in-memory assets, for tests and examples; every source resolves for images, video frames and canvases alike.
#[derive(Clone, Debug, Default)]
pub struct MemoryAssets {
    images: HashMap<String, Arc<Rgba8Image>>,
    videos: HashMap<String, Arc<VideoFrame>>,
}

impl MemoryAssets {
    pub fn with(mut self, source: &str, image: Rgba8Image) -> Self {
        if let Ok(frame) = VideoFrame::rgba(image.width, image.height, image.data.clone()) {
            self.videos.insert(source.to_owned(), Arc::new(frame));
        }
        self.images.insert(source.to_owned(), Arc::new(image));
        self
    }

    /// A video frame in any pixel format, for this source as a video only.
    pub fn with_video(mut self, source: &str, frame: VideoFrame) -> Self {
        self.videos.insert(source.to_owned(), Arc::new(frame));
        self
    }
}

impl Assets for MemoryAssets {
    fn image(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        self.images.get(source).cloned()
    }

    fn video_frame(&self, source: &str) -> Option<Arc<VideoFrame>> {
        self.videos.get(source).cloned()
    }

    fn canvas(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        self.image(source)
    }
}
