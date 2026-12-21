use std::path::{Path, PathBuf};

use vello_cpu::Pixmap;

use crate::pixel::{demultiply, new_pixmap, pixmap_from_bytes, premultiply};

/// Largest side of a surface; keeps a typo like 1e9 from asking for terabytes.
pub const MAX_SIDE: u32 = 16_384;

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("a {width}x{height} surface cannot be created, each side must be 1 to {MAX_SIDE} pixels")]
    InvalidSize { width: u32, height: u32 },
    #[error("the region {x},{y} {width}x{height} lies outside the {frame_width}x{frame_height} frame")]
    OutOfBounds {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        frame_width: u32,
        frame_height: u32,
    },
    #[error("the PNG data cannot be used: {0}")]
    Png(String),
    #[error("the image file cannot be decoded: {0}")]
    Decode(String),
    #[error("cannot write {path}: {reason}")]
    Write { path: PathBuf, reason: String },
    #[error("cannot compare a {left_width}x{left_height} frame with a {right_width}x{right_height} one")]
    SizeMismatch {
        left_width: u32,
        left_height: u32,
        right_width: u32,
        right_height: u32,
    },
    #[error("the frames cannot be compared: {0}")]
    Compare(String),
}

/// Pixels of one rendered window: 8-bit RGBA, alpha premultiplied, row by row from the top-left.
#[derive(Clone, Debug)]
pub struct Frame {
    pixmap: Pixmap,
}

impl PartialEq for Frame {
    fn eq(&self, other: &Self) -> bool {
        self.width() == other.width() && self.height() == other.height() && self.data() == other.data()
    }
}

impl Frame {
    pub fn new(width: u32, height: u32) -> Result<Self, RenderError> {
        let invalid = RenderError::InvalidSize { width, height };
        if width > MAX_SIDE || height > MAX_SIDE {
            return Err(invalid);
        }
        new_pixmap(width, height).map(|pixmap| Self { pixmap }).ok_or(invalid)
    }

    /// A frame from tightly packed premultiplied RGBA rows, such as pixels read back from a GPU target.
    pub fn from_rgba(width: u32, height: u32, data: impl AsRef<[u8]>) -> Result<Self, RenderError> {
        let invalid = RenderError::InvalidSize { width, height };
        if width > MAX_SIDE || height > MAX_SIDE {
            return Err(invalid);
        }
        pixmap_from_bytes(width, height, data.as_ref())
            .map(|pixmap| Self { pixmap })
            .ok_or(invalid)
    }

    pub fn width(&self) -> u32 {
        u32::from(self.pixmap.width())
    }

    pub fn height(&self) -> u32 {
        u32::from(self.pixmap.height())
    }

    pub fn data(&self) -> &[u8] {
        self.pixmap.data_as_u8_slice()
    }

    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width() || y >= self.height() {
            return None;
        }
        let at = (y as usize * self.width() as usize + x as usize) * 4;
        self.data()
            .get(at..at + 4)
            .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
    }

    pub(crate) fn pixmap(&self) -> &Pixmap {
        &self.pixmap
    }

    pub(crate) fn pixmap_mut(&mut self) -> &mut Pixmap {
        &mut self.pixmap
    }

    pub fn to_png(&self) -> Result<Vec<u8>, RenderError> {
        let data = self
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| demultiply(*pixel))
            .collect();
        imagia::Image::from_u8(self.width(), self.height(), imagia::ColorType::Rgba, data)
            .and_then(|image| image.encode(imagia::Encode::Png))
            .map_err(|error| RenderError::Png(error.to_string()))
    }

    pub fn from_png(bytes: &[u8]) -> Result<Self, RenderError> {
        let png_error = |reason: String| RenderError::Png(reason);
        let image = imagia::Decode::new(bytes)
            .format(imagia::Format::Png)
            .run()
            .map_err(|error| png_error(error.to_string()))?;
        let (width, height) = (image.width(), image.height());
        let mut data = image.into_rgba8();
        for pixel in data.as_chunks_mut::<4>().0 {
            *pixel = premultiply(*pixel);
        }
        let pixmap =
            pixmap_from_bytes(width, height, &data).ok_or_else(|| png_error("inconsistent pixel data".to_owned()))?;
        Ok(Self { pixmap })
    }

    /// The part of the frame inside the rectangle; a rectangle that sticks out is cut to the frame, one entirely outside is an error.
    pub fn crop(&self, x: u32, y: u32, width: u32, height: u32) -> Result<Self, RenderError> {
        let outside = || RenderError::OutOfBounds {
            x,
            y,
            width,
            height,
            frame_width: self.width(),
            frame_height: self.height(),
        };
        let right = x.saturating_add(width).min(self.width());
        let bottom = y.saturating_add(height).min(self.height());
        let (visible_width, visible_height) = (
            right.checked_sub(x).filter(|w| *w > 0).ok_or_else(outside)?,
            bottom.checked_sub(y).filter(|h| *h > 0).ok_or_else(outside)?,
        );
        let (x, y) = (x as usize, y as usize);
        let (visible_width, visible_height) = (visible_width as usize, visible_height as usize);
        let stride = self.width() as usize * 4;
        let mut data = Vec::with_capacity(visible_width * visible_height * 4);
        for row in y..y + visible_height {
            let start = row * stride + x * 4;
            data.extend_from_slice(self.data().get(start..start + visible_width * 4).ok_or_else(outside)?);
        }
        pixmap_from_bytes(visible_width as u32, visible_height as u32, &data)
            .map(|pixmap| Self { pixmap })
            .ok_or_else(outside)
    }

    pub fn save_png(&self, path: &Path) -> Result<(), RenderError> {
        let write_error = |reason: String| RenderError::Write {
            path: path.to_path_buf(),
            reason,
        };
        if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|error| write_error(error.to_string()))?;
        }
        std::fs::write(path, self.to_png()?).map_err(|error| write_error(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_outside_the_supported_range_are_typed_errors() {
        for (width, height) in [(0, 10), (10, 0), (MAX_SIDE + 1, 10), (u32::MAX, u32::MAX)] {
            assert!(
                matches!(Frame::new(width, height), Err(RenderError::InvalidSize { .. })),
                "{width}x{height}"
            );
        }
        Frame::new(1, 1).unwrap();
    }

    #[test]
    fn new_frames_are_transparent_black_and_png_round_trips_opaque_pixels() {
        let mut frame = Frame::new(2, 2).unwrap();
        assert_eq!(frame.pixel(0, 0), Some([0, 0, 0, 0]));
        crate::pixel::fill_pixmap(frame.pixmap_mut(), [10, 20, 30, 255]);
        let decoded = Frame::from_png(&frame.to_png().unwrap()).unwrap();
        assert_eq!(decoded, frame);
        assert_eq!(decoded.pixel(1, 1), Some([10, 20, 30, 255]));
        assert_eq!(decoded.pixel(2, 0), None);
    }

    #[test]
    fn crop_copies_a_region_and_cuts_one_that_sticks_out() {
        let mut frame = Frame::new(4, 3).unwrap();
        crate::pixel::fill_pixmap(frame.pixmap_mut(), [1, 2, 3, 255]);
        let part = frame.crop(1, 1, 2, 2).unwrap();
        assert_eq!(
            (part.width(), part.height(), part.pixel(0, 0)),
            (2, 2, Some([1, 2, 3, 255]))
        );
        let cut = frame.crop(3, 2, 10, 10).unwrap();
        assert_eq!((cut.width(), cut.height()), (1, 1));
        assert!(matches!(frame.crop(4, 0, 1, 1), Err(RenderError::OutOfBounds { .. })));
        assert!(matches!(frame.crop(0, 0, 0, 2), Err(RenderError::OutOfBounds { .. })));
    }

    #[test]
    fn raw_pixels_become_a_frame_when_their_number_fits_the_size() {
        let frame = Frame::from_rgba(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255]).unwrap();
        assert_eq!(frame.pixel(1, 0), Some([4, 5, 6, 255]));
        assert!(matches!(
            Frame::from_rgba(2, 2, vec![0; 8]),
            Err(RenderError::InvalidSize { .. })
        ));
    }

    #[test]
    fn garbage_png_is_an_error() {
        assert!(matches!(Frame::from_png(b"not a png"), Err(RenderError::Png(_))));
    }
}
