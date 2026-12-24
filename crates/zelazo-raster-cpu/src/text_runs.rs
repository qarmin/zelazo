//! A text drawn from glyph pictures is composed once into one picture and drawn as one image: a list repainted by a
//! scroll then costs the rasteriser one command per label instead of one per glyph (each with its own strips and
//! tile commands). Source-over is associative, so the picture shows the same as its glyphs drawn one by one, but
//! for the rounding of a pixel two glyphs both cover (at most one level).

use std::sync::Arc;

use rustc_hash::FxHashMap;
use vello_cpu::Pixmap;

use crate::pixel::new_pixmap;

/// Passes an unused picture survives, and the bytes above which all are dropped.
const KEEP_PASSES: u64 = 64;
const MAX_BYTES: usize = 32 << 20;
/// Pixels of the largest text picture; a bigger text (a paragraph) is drawn glyph by glyph.
pub(crate) const MAX_PIXELS: usize = 2048 * 64;

/// Pixels by which hinting may make the picture of a text smaller than its unhinted ink on each axis.
const HINTED: f32 = 2.0;

/// Whether the picture of a text with that much ink is surely past `MAX_PIXELS`, told without placing its glyphs.
pub(crate) fn too_big(ink_width: f32, ink_height: f32) -> bool {
    (ink_width - HINTED).max(0.0) * (ink_height - HINTED).max(0.0) > MAX_PIXELS as f32
}

pub(crate) struct RunPicture {
    pub(crate) pixmap: Arc<Pixmap>,
    /// Offset of the picture from the whole pixel at or left of and above the text's origin.
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) glyphs: usize,
    used: u64,
}

/// One glyph picture at its whole pixel offset from the text's origin.
pub(crate) struct Placed {
    pub(crate) pixmap: Arc<Pixmap>,
    pub(crate) left: i32,
    pub(crate) top: i32,
}

#[derive(Default)]
pub(crate) struct TextRuns {
    /// `None` remembers a text that is drawn glyph by glyph.
    kept: FxHashMap<u64, Option<RunPicture>>,
    bytes: usize,
    pass: u64,
}

impl TextRuns {
    pub(crate) fn next_pass(&mut self) {
        self.pass += 1;
        if self.pass.is_multiple_of(KEEP_PASSES) {
            let oldest = self.pass - KEEP_PASSES;
            self.kept
                .retain(|_, run| run.as_ref().is_none_or(|run| run.used >= oldest));
            self.bytes = self.kept.values().flatten().map(|run| bytes(&run.pixmap)).sum();
        }
    }

    /// `Some(None)` for a text known to be drawn glyph by glyph, `None` for one not seen.
    pub(crate) fn get(&mut self, key: u64) -> Option<Option<&RunPicture>> {
        let pass = self.pass;
        let run = self.kept.get_mut(&key)?;
        Some(run.as_mut().map(|run| {
            run.used = pass;
            &*run
        }))
    }

    pub(crate) fn insert(&mut self, key: u64, glyphs: Option<Vec<Placed>>) -> Option<&RunPicture> {
        if self.bytes > MAX_BYTES {
            self.kept.clear();
            self.bytes = 0;
        }
        let run = glyphs.and_then(|glyphs| compose(&glyphs, self.pass));
        self.bytes += run.as_ref().map_or(0, |run| bytes(&run.pixmap));
        self.kept.entry(key).insert_entry(run).into_mut().as_ref()
    }
}

fn bytes(pixmap: &Pixmap) -> usize {
    pixmap.data_as_u8_slice().len()
}

/// The glyphs drawn over each other in their order; `None` when there are none or the picture would be too big.
fn compose(glyphs: &[Placed], pass: u64) -> Option<RunPicture> {
    let left = glyphs.iter().map(|g| g.left).min()?;
    let top = glyphs.iter().map(|g| g.top).min()?;
    let right = glyphs.iter().map(|g| g.left + i32::from(g.pixmap.width())).max()?;
    let bottom = glyphs.iter().map(|g| g.top + i32::from(g.pixmap.height())).max()?;
    let (width, height) = (usize::try_from(right - left).ok()?, usize::try_from(bottom - top).ok()?);
    if width * height > MAX_PIXELS {
        return None;
    }
    let mut pixmap = new_pixmap(width as u32, height as u32)?;
    let target = pixmap.data_as_u8_slice_mut();
    for glyph in glyphs {
        let glyph_width = usize::from(glyph.pixmap.width());
        let (x, y) = ((glyph.left - left) as usize, (glyph.top - top) as usize);
        let rows = glyph.pixmap.data_as_u8_slice().chunks_exact(glyph_width * 4);
        for (row, source) in rows.enumerate() {
            let start = ((y + row) * width + x) * 4;
            let Some(into) = target.get_mut(start..start + source.len()) else {
                continue;
            };
            over(into, source);
        }
    }
    pixmap.recompute_may_have_transparency();
    Some(RunPicture {
        pixmap: Arc::new(pixmap),
        left,
        top,
        glyphs: glyphs.len(),
        used: pass,
    })
}

/// Premultiplied source-over of a row, with the rasteriser's rounding (`(v + 255) >> 8` for a division by 255).
fn over(into: &mut [u8], source: &[u8]) {
    for (dst, src) in into.as_chunks_mut::<4>().0.iter_mut().zip(source.as_chunks::<4>().0) {
        let keep = 255 - u16::from(src[3]);
        if keep == 255 {
            continue;
        }
        for (d, s) in dst.iter_mut().zip(src) {
            *d = (u16::from(*s) + ((u16::from(*d) * keep + 255) >> 8)).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u16, height: u16, color: [u8; 4]) -> Arc<Pixmap> {
        let mut pixmap = Pixmap::new(width, height);
        for pixel in pixmap.data_as_u8_slice_mut().as_chunks_mut::<4>().0 {
            *pixel = color;
        }
        Arc::new(pixmap)
    }

    #[test]
    fn glyphs_side_by_side_keep_their_pixels_and_an_overlap_blends() {
        let glyphs = [
            Placed {
                pixmap: picture(2, 1, [0, 0, 128, 128]),
                left: -1,
                top: 3,
            },
            Placed {
                pixmap: picture(2, 1, [100, 0, 0, 255]),
                left: 0,
                top: 3,
            },
        ];
        let run = compose(&glyphs, 0).unwrap();
        assert_eq!(
            (run.left, run.top, run.pixmap.width(), run.pixmap.height()),
            (-1, 3, 3, 1)
        );
        let pixels = run.pixmap.data_as_u8_slice();
        assert_eq!(&pixels[..4], [0, 0, 128, 128]);
        assert_eq!(&pixels[4..], [100, 0, 0, 255, 100, 0, 0, 255]);
    }

    #[test]
    fn a_text_too_big_for_one_picture_is_left_to_its_glyphs() {
        let glyphs = [
            Placed {
                pixmap: picture(1, 1, [0, 0, 0, 255]),
                left: 0,
                top: 0,
            },
            Placed {
                pixmap: picture(1, 1, [0, 0, 0, 255]),
                left: MAX_PIXELS as i32,
                top: 0,
            },
        ];
        assert!(compose(&glyphs, 0).is_none());
    }
}
