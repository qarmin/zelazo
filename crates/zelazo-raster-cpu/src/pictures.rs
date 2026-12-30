//! Glyphs drawn in color, as emoji are: the picture a font has of a glyph as premultiplied pixels. Every renderer draws
//! these pixels as they are on whole pixels, so an emoji looks the same on all of them.

mod layers;
mod resample;

use zelazo_text::{FontFace, GlyphPicture, LARGEST_PICTURE, picture_box, picture_of};

use crate::{
    decode::Encoding,
    pixel::{new_pixmap, premultiply},
};

/// Clear pixels around the picture, which `Canvas::draw_glyph_pixels` spreads over the rest of a tile.
const MARGIN: i32 = 1;

/// The picture of a glyph at one size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphImage {
    pub width: u32,
    pub height: u32,
    /// Where its top left corner is from the glyph's origin.
    pub left: i32,
    pub top: i32,
    /// Premultiplied RGBA, row by row.
    pub pixels: Vec<u8>,
    /// Some of it has the color of the text.
    pub inked: bool,
}

/// The whole pixel a picture is placed from when its glyph's origin is at `position`.
pub fn picture_origin(position: f32) -> f32 {
    (position + 0.5).floor()
}

/// The picture `face` has of `glyph` at `size` pixels per em, the parts of it in the text's color painted with `ink`.
/// `None` for a glyph without a picture, for one that shows nothing or cannot be read, and for one larger than
/// `LARGEST_PICTURE`.
pub fn glyph_image(face: &FontFace, glyph: u32, size: f32, ink: [u8; 3]) -> Option<GlyphImage> {
    let place = picture_box(face, glyph, size)??;
    let font = face.font()?;
    let [left, top, right, bottom] = place;
    if !place.iter().all(|edge| edge.is_finite()) || (right - left).max(bottom - top) > LARGEST_PICTURE {
        return None;
    }
    let corner = (left.floor() as i32 - MARGIN, top.floor() as i32 - MARGIN);
    let end = (right.ceil() as i32 + MARGIN, bottom.ceil() as i32 + MARGIN);
    let (width, height) = (
        u32::try_from(end.0 - corner.0).ok()?,
        u32::try_from(end.1 - corner.1).ok()?,
    );
    let (pixels, inked) = match picture_of(&font, glyph, size)? {
        GlyphPicture::Bitmap(bitmap) => {
            let source = bitmap_pixels(&bitmap.glyph)?;
            let within = [
                left - corner.0 as f32,
                top - corner.1 as f32,
                right - left,
                bottom - top,
            ];
            (resample::resampled(&source, within, (width, height)), false)
        }
        GlyphPicture::Layers(layers) => {
            let mut target = new_pixmap(width, height)?;
            let inked = layers::paint((face, &font), &layers, (size, corner, ink), &mut target);
            (target.data_as_u8_slice().to_vec(), inked)
        }
    };
    Some(GlyphImage {
        width,
        height,
        left: corner.0,
        top: corner.1,
        pixels,
        inked,
    })
}

/// Premultiplied RGBA pixels of a bitmap in a font.
struct Bitmap {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
}

fn bitmap_pixels(glyph: &skrifa::bitmap::BitmapGlyph<'_>) -> Option<Bitmap> {
    let bitmap = match glyph.data {
        skrifa::bitmap::BitmapData::Png(bytes) => {
            let image = Encoding::Png.decode(bytes).ok()?;
            Bitmap {
                width: image.width as usize,
                height: image.height as usize,
                pixels: image
                    .data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|pixel| premultiply(*pixel))
                    .collect(),
            }
        }
        skrifa::bitmap::BitmapData::Bgra(bytes) => Bitmap {
            width: glyph.width as usize,
            height: glyph.height as usize,
            pixels: bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&[b, g, r, a]| [r, g, b, a])
                .collect(),
        },
        skrifa::bitmap::BitmapData::Mask(_) => return None,
    };
    (bitmap.width > 0 && bitmap.pixels.len() >= bitmap.width * bitmap.height).then_some(bitmap)
}
