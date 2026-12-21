//! How a frame's picture is turned to be shown, so a camera mounted on its side or a front camera's mirror image is
//! shown upright without a decoder turning its pixels: the renderers read each shown pixel from where it lies.

use imagia::ops::{Orientation as ExifOrientation, orient_u8};
use serde::{Deserialize, Serialize};

const RGBA_CHANNELS: usize = 4;

/// Clockwise, in quarter turns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rotation {
    #[default]
    Upright,
    Clockwise90,
    Clockwise180,
    Clockwise270,
}

/// The picture as stored is mirrored left to right first (when `mirrored`), then turned by `rotation`; every EXIF
/// orientation is one of these eight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Orientation {
    pub rotation: Rotation,
    pub mirrored: bool,
}

/// Where a shown pixel `(x, y)` is in the stored picture: `(m[0] * x + m[1] * y + t[0], m[2] * x + m[3] * y + t[1])`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceMap {
    pub m: [i32; 4],
    pub t: [i32; 2],
}

impl SourceMap {
    pub const fn source(self, (x, y): (i32, i32)) -> (i32, i32) {
        let [a, b, c, d] = self.m;
        (a * x + b * y + self.t[0], c * x + d * y + self.t[1])
    }
}

impl Orientation {
    pub const UPRIGHT: Self = Self {
        rotation: Rotation::Upright,
        mirrored: false,
    };

    pub const fn turned(rotation: Rotation) -> Self {
        Self {
            rotation,
            mirrored: false,
        }
    }

    #[must_use]
    pub const fn mirrored(self) -> Self {
        Self {
            mirrored: !self.mirrored,
            ..self
        }
    }

    pub const fn is_upright(self) -> bool {
        matches!(self.rotation, Rotation::Upright) && !self.mirrored
    }

    /// The size a stored picture of `(width, height)` is shown at.
    pub const fn displayed(self, (width, height): (u32, u32)) -> (u32, u32) {
        match self.rotation {
            Rotation::Upright | Rotation::Clockwise180 => (width, height),
            Rotation::Clockwise90 | Rotation::Clockwise270 => (height, width),
        }
    }

    /// Where each shown pixel of a stored picture of `(width, height)` comes from.
    pub fn source_map(self, (width, height): (u32, u32)) -> SourceMap {
        let (w, h) = (
            i32::try_from(width).unwrap_or(i32::MAX) - 1,
            i32::try_from(height).unwrap_or(i32::MAX) - 1,
        );
        let ([a, b, c, d], [tx, ty]) = match self.rotation {
            Rotation::Upright => ([1, 0, 0, 1], [0, 0]),
            Rotation::Clockwise90 => ([0, 1, -1, 0], [0, h]),
            Rotation::Clockwise180 => ([-1, 0, 0, -1], [w, h]),
            Rotation::Clockwise270 => ([0, -1, 1, 0], [w, 0]),
        };
        if self.mirrored {
            SourceMap {
                m: [-a, -b, c, d],
                t: [w - tx, ty],
            }
        } else {
            SourceMap {
                m: [a, b, c, d],
                t: [tx, ty],
            }
        }
    }

    /// The same orientation in EXIF terms: mirrored left to right, then turned clockwise.
    pub const fn exif(self) -> ExifOrientation {
        match (self.rotation, self.mirrored) {
            (Rotation::Upright, false) => ExifOrientation::Normal,
            (Rotation::Clockwise90, false) => ExifOrientation::Rotate90,
            (Rotation::Clockwise180, false) => ExifOrientation::Rotate180,
            (Rotation::Clockwise270, false) => ExifOrientation::Rotate270,
            (Rotation::Upright, true) => ExifOrientation::FlipHorizontal,
            (Rotation::Clockwise90, true) => ExifOrientation::Transverse,
            (Rotation::Clockwise180, true) => ExifOrientation::FlipVertical,
            (Rotation::Clockwise270, true) => ExifOrientation::Transpose,
        }
    }

    /// `rgba` (stored, `size`) as it is shown; all transparent black when `rgba` is not `size` RGBA.
    pub fn apply(self, rgba: &[u8], (width, height): (u32, u32)) -> Vec<u8> {
        orient_u8(width, height, RGBA_CHANNELS, rgba, self.exif())
            .map_or_else(|_| vec![0; rgba.len()], |(.., shown)| shown)
    }
}
