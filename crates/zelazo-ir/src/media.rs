//! How a picture is put into its box.

use serde::{Deserialize, Serialize};

use crate::nine_slice::NineSlice;

/// How a picture of one shape goes into a box of another (CSS `object-fit`, Qt `Image.fillMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaFit {
    /// Stretched over the whole box.
    #[default]
    Fill,
    /// As large as the box allows, whole, centred; the rest of the box is left as it is (`PreserveAspectFit`).
    Contain,
    /// As small as covers the whole box, centred; what sticks out is cut off (`PreserveAspectCrop`).
    Cover,
    /// An image only: its corners keep their size, its edges and middle fill the rest of the box. A video is drawn as
    /// with `Fill`.
    Sliced(NineSlice),
}

impl MediaFit {
    /// Where a picture `width` by `height` is drawn for a box `rect` (`[x, y, width, height]`).
    pub fn place(self, rect: [f32; 4], (width, height): (u32, u32)) -> [f32; 4] {
        let [x, y, w, h] = rect;
        if width == 0 || height == 0 {
            return rect;
        }
        let (across, down) = (w / width as f32, h / height as f32);
        let scale = match self {
            Self::Fill | Self::Sliced(_) => return rect,
            Self::Contain => across.min(down),
            Self::Cover => across.max(down),
        };
        let (drawn_w, drawn_h) = (width as f32 * scale, height as f32 * scale);
        [x + (w - drawn_w) / 2.0, y + (h - drawn_h) / 2.0, drawn_w, drawn_h]
    }

    /// Width and height of a picture `size` pixels large in the box `rect`, the whole of it at the scale its pixels are
    /// seen at: of a sliced one at the scale of its corners.
    pub fn drawn(self, rect: [f32; 4], size: (u32, u32)) -> (f32, f32) {
        let [_, _, width, height] = self.place(rect, size);
        match self {
            Self::Sliced(slice) => slice.drawn(width, height),
            Self::Fill | Self::Contain | Self::Cover => (width, height),
        }
    }

    /// The same for a box `factor` times as large.
    #[must_use]
    pub fn scaled(self, factor: f32) -> Self {
        match self {
            Self::Sliced(slice) => Self::Sliced(slice.scaled(factor)),
            Self::Fill | Self::Contain | Self::Cover => self,
        }
    }

    /// Everything that tells two apart, for a digest.
    pub fn bits(self) -> [u64; 3] {
        match self {
            Self::Fill => [0; 3],
            Self::Contain => [1, 0, 0],
            Self::Cover => [2, 0, 0],
            Self::Sliced(slice) => {
                let [borders, size] = slice.bits();
                [3, borders, size]
            }
        }
    }
}

/// How a picture scaled to another size than its own is sampled (CSS `image-rendering`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sampling {
    /// Blended between the nearest pixels: smooth.
    #[default]
    Linear,
    /// The nearest pixel: pixel art and icons stay sharp blocks (`pixelated`).
    Nearest,
}

impl Sampling {
    pub fn bits(self) -> u8 {
        match self {
            Self::Linear => 0,
            Self::Nearest => 1,
        }
    }

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands over a reference"
    )]
    pub fn is_linear(&self) -> bool {
        *self == Self::Linear
    }
}
