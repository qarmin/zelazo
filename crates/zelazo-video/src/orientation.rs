//! How a frame's picture is turned to be shown, so a camera mounted on its side or a front camera's mirror image is
//! shown upright without a decoder turning its pixels: the renderers read each shown pixel from where it lies.

use serde::{Deserialize, Serialize};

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

    /// `rgba` (stored, `size`) as it is shown.
    pub fn apply(self, rgba: &[u8], size: (u32, u32)) -> Vec<u8> {
        let (shown_width, shown_height) = self.displayed(size);
        let map = self.source_map(size);
        let mut out = vec![0_u8; rgba.len()];
        let pixels = (0..shown_height as i32).flat_map(|y| (0..shown_width as i32).map(move |x| (x, y)));
        for (pixel, at) in out.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
            let (x, y) = map.source(at);
            let from = (y as usize * size.0 as usize + x as usize) * 4;
            if let Some(source) = rgba.get(from..from + 4).and_then(|bytes| bytes.try_into().ok()) {
                *pixel = source;
            }
        }
        out
    }
}
