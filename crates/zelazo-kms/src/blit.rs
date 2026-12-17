//! Copying the RGBA frame of the application into a scanout buffer: another pixel layout, maybe turned.

use std::ops::Range;

use crate::rotation::Rotation;

const RGBA_BYTES: usize = 4;
const CHANNEL_BITS: u32 = 8;
/// Square blocks keep the writes of a turned copy within a few cache lines of the panel's rows.
const BLOCK: usize = 32;

/// A 32-bit pixel of the scanout buffer: where each 8-bit channel sits in the little-endian word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelFormat {
    pub red_shift: u32,
    pub green_shift: u32,
    pub blue_shift: u32,
    /// Bits always set: an alpha channel the display reads is made opaque.
    pub opaque: u32,
}

impl PixelFormat {
    /// DRM's `XRGB8888`.
    pub const XRGB: Self = Self {
        red_shift: 16,
        green_shift: 8,
        blue_shift: 0,
        opaque: 0,
    };

    fn pack(self, rgba: [u8; RGBA_BYTES]) -> [u8; RGBA_BYTES] {
        let [red, green, blue, _] = rgba;
        (u32::from(red) << self.red_shift
            | u32::from(green) << self.green_shift
            | u32::from(blue) << self.blue_shift
            | self.opaque)
            .to_le_bytes()
    }

    /// An alpha channel of `length` bits at `offset`, set to opaque.
    pub fn opaque_alpha(offset: u32, length: u32) -> u32 {
        if length == 0 || offset + length > u32::BITS {
            return 0;
        }
        (u32::MAX >> (u32::BITS - length.min(CHANNEL_BITS))) << offset
    }
}

/// The scanout buffer: `pitch` bytes a row of `size` panel pixels in `format`.
pub struct Target<'a> {
    pub pixels: &'a mut [u8],
    pub pitch: usize,
    pub size: (usize, usize),
    pub format: PixelFormat,
}

/// Copies rows `rows` of an RGBA frame of `app` size into `target`, turned by `rotation`.
pub fn copy(target: &mut Target<'_>, rgba: &[u8], app: (usize, usize), rows: Range<usize>, rotation: Rotation) {
    let (width, height) = app;
    let rows = rows.start.min(height)..rows.end.min(height);
    if rotation == Rotation::None {
        copy_rows(target, rgba, width, rows);
        return;
    }
    for top in rows.clone().step_by(BLOCK) {
        let bottom = (top + BLOCK).min(rows.end);
        for left in (0..width).step_by(BLOCK) {
            let right = (left + BLOCK).min(width);
            for y in top..bottom {
                for x in left..right {
                    let (px, py) = rotation.to_panel(app, x, y);
                    let from = (y * width + x) * RGBA_BYTES;
                    let to = py * target.pitch + px * RGBA_BYTES;
                    if let (Some(source), Some(pixel)) = (
                        rgba.get(from..from + RGBA_BYTES),
                        target.pixels.get_mut(to..to + RGBA_BYTES),
                    ) && let Ok(source) = <[u8; RGBA_BYTES]>::try_from(source)
                    {
                        pixel.copy_from_slice(&target.format.pack(source));
                    }
                }
            }
        }
    }
}

fn copy_rows(target: &mut Target<'_>, rgba: &[u8], width: usize, rows: Range<usize>) {
    let format = target.format;
    let width = width.min(target.size.0);
    for row in rows {
        let (Some(from), Some(to)) = (
            rgba.get(row * width * RGBA_BYTES..(row + 1) * width * RGBA_BYTES),
            target
                .pixels
                .get_mut(row * target.pitch..row * target.pitch + width * RGBA_BYTES),
        ) else {
            continue;
        };
        for (pixel, source) in to
            .as_chunks_mut::<RGBA_BYTES>()
            .0
            .iter_mut()
            .zip(from.as_chunks::<RGBA_BYTES>().0)
        {
            *pixel = format.pack(*source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 3x2 frame whose pixel (x, y) has red x and green y.
    fn frame() -> Vec<u8> {
        (0..2_u8)
            .flat_map(|y| (0..3_u8).flat_map(move |x| [x, y, 9, 255]))
            .collect()
    }

    fn read(pixels: &[u8], pitch: usize, x: usize, y: usize) -> u32 {
        let at = y * pitch + x * RGBA_BYTES;
        u32::from_le_bytes(pixels[at..at + RGBA_BYTES].try_into().unwrap())
    }

    #[test]
    fn a_turned_copy_puts_each_pixel_where_the_rotation_says_in_the_panels_format() {
        let pitch = 2 * RGBA_BYTES + 8;
        let mut pixels = vec![0_u8; pitch * 3];
        let format = PixelFormat {
            opaque: PixelFormat::opaque_alpha(24, 8),
            ..PixelFormat::XRGB
        };
        let mut target = Target {
            pixels: &mut pixels,
            pitch,
            size: (2, 3),
            format,
        };
        copy(&mut target, &frame(), (3, 2), 0..2, Rotation::Rotate270);
        for y in 0..2 {
            for x in 0..3 {
                let (px, py) = Rotation::Rotate270.to_panel((3, 2), x, y);
                let expected = 0xff00_0000 | (x as u32) << 16 | (y as u32) << 8 | 9;
                assert_eq!(read(&pixels, pitch, px, py), expected, "({x}, {y})");
            }
        }
    }

    #[test]
    fn an_upright_copy_writes_only_the_damaged_rows() {
        let pitch = 3 * RGBA_BYTES;
        let mut pixels = vec![0_u8; pitch * 2];
        let mut target = Target {
            pixels: &mut pixels,
            pitch,
            size: (3, 2),
            format: PixelFormat::XRGB,
        };
        copy(&mut target, &frame(), (3, 2), 1..2, Rotation::None);
        assert_eq!(read(&pixels, pitch, 2, 0), 0);
        assert_eq!(read(&pixels, pitch, 2, 1), 2 << 16 | 1 << 8 | 9);
    }
}
