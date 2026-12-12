use std::collections::HashMap;
use std::sync::Arc;

use zelazo_ir::Sampling;
use zelazo_video::{MAX_VIDEO_LEVEL, VideoFrame};

use crate::assets::Rgba8Image;

/// Passes a picture's levels are kept after its last use.
const KEEP_PASSES: u64 = 8;
const MAX_LEVEL: u32 = 16;

/// Which level of `size` a picture drawn at `drawn` pixels is sampled from: each level halves the one before, and
/// a picture shrunk by at least two in both directions takes the level that still has at least as many pixels as
/// are drawn. The smaller of the two ratios decides, so a picture squeezed along one side only is never blurred.
pub fn image_level(size: (u32, u32), drawn: (f32, f32)) -> u32 {
    let ratio = (size.0 as f32 / drawn.0).min(size.1 as f32 / drawn.1);
    if !ratio.is_finite() || ratio < 2.0 {
        return 0;
    }
    (ratio.log2().floor() as u32).min(MAX_LEVEL)
}

/// Which level of `frame` a video drawn at `drawn` pixels with linear sampling is sampled from, chosen as for an image
/// (`VideoFrame::level_rgba8` on the CPU, the YUV pass on the GPU); 0 for frames without levels.
pub fn video_level(frame: &VideoFrame, drawn: (f32, f32)) -> u32 {
    if !frame.has_levels() {
        return 0;
    }
    image_level(frame.displayed_size(), drawn).min(MAX_VIDEO_LEVEL)
}

/// `image` halved in both directions (an odd side rounds up and repeats its last pixel): every pixel the mean of
/// the four below it, colors weighted by their alpha as premultiplied pixels average.
pub fn halved(image: &Rgba8Image) -> Rgba8Image {
    if !image.is_consistent() {
        return image.clone();
    }
    let (width, height) = (image.width.div_ceil(2), image.height.div_ceil(2));
    let pixel = |x: u32, y: u32| {
        let at = (y.min(image.height - 1) * image.width + x.min(image.width - 1)) as usize * 4;
        image
            .data
            .get(at..at + 4)
            .and_then(|pixel| <[u8; 4]>::try_from(pixel).ok())
            .unwrap_or_default()
    };
    let mut data = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let mut sums = [0_u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let [r, g, b, a] = pixel(x * 2 + dx, y * 2 + dy).map(u32::from);
                for (sum, channel) in sums.iter_mut().zip([r * a, g * a, b * a, a]) {
                    *sum += channel;
                }
            }
            let [r, g, b, alpha] = sums;
            for sum in [r, g, b] {
                data.push((sum + alpha / 2).checked_div(alpha).unwrap_or(0) as u8);
            }
            data.push(((alpha + 2) / 4) as u8);
        }
    }
    Rgba8Image { width, height, data }
}

struct Kept {
    base: Arc<Rgba8Image>,
    /// Level 1 first.
    levels: Vec<Arc<Rgba8Image>>,
    used: u64,
}

/// The halved levels of pictures drawn shrunk, built once per picture and kept while it is drawn: the same `Arc`
/// each frame, so a GPU texture made from one is not sent again.
#[derive(Default)]
pub struct ImageLevels {
    kept: HashMap<String, Kept>,
    pass: u64,
}

impl ImageLevels {
    /// Forgets the levels of pictures not drawn in the last passes.
    pub fn next_pass(&mut self) {
        self.pass += 1;
        let oldest = self.pass.saturating_sub(KEEP_PASSES);
        self.kept.retain(|_, kept| kept.used >= oldest);
    }

    /// The pixels `image` of `source` is drawn from at `drawn` pixels with `sampling`: a nearest texel is taken
    /// from the picture itself, a bilinear sample from the level [`image_level`] picks.
    pub fn drawn(
        &mut self,
        source: &str,
        image: Arc<Rgba8Image>,
        drawn: (f32, f32),
        sampling: Sampling,
    ) -> Arc<Rgba8Image> {
        match sampling {
            Sampling::Linear => {
                let level = image_level((image.width, image.height), drawn);
                self.level(source, &image, level)
            }
            Sampling::Nearest => image,
        }
    }

    /// `level` of `base`, the pixels of `source` now; a 1x1 picture is its own last level.
    pub fn level(&mut self, source: &str, base: &Arc<Rgba8Image>, level: u32) -> Arc<Rgba8Image> {
        if level == 0 || !base.is_consistent() {
            return Arc::clone(base);
        }
        let pass = self.pass;
        let kept = match self.kept.get_mut(source) {
            Some(kept) if Arc::ptr_eq(&kept.base, base) => kept,
            _ => {
                let fresh = Kept {
                    base: Arc::clone(base),
                    levels: Vec::new(),
                    used: pass,
                };
                self.kept.entry(source.to_owned()).insert_entry(fresh).into_mut()
            }
        };
        kept.used = pass;
        while (kept.levels.len() as u32) < level {
            let last = kept.levels.last().unwrap_or(&kept.base);
            if (last.width, last.height) == (1, 1) {
                break;
            }
            let next = Arc::new(halved(last));
            kept.levels.push(next);
        }
        let found = kept.levels.get(level as usize - 1).or(kept.levels.last());
        Arc::clone(found.unwrap_or(&kept.base))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_shrunk_by_two_or_more_in_both_directions_takes_a_level() {
        assert_eq!(image_level((100, 100), (100.0, 100.0)), 0);
        assert_eq!(image_level((100, 100), (51.0, 51.0)), 0);
        assert_eq!(image_level((100, 100), (50.0, 50.0)), 1);
        assert_eq!(image_level((400, 400), (99.0, 99.0)), 2);
        assert_eq!(image_level((400, 100), (50.0, 100.0)), 0);
        assert_eq!(image_level((100, 100), (0.0, 10.0)), 3);
        assert_eq!(image_level((100, 100), (0.0, 0.0)), 0);
    }

    #[test]
    fn halving_averages_premultiplied_and_repeats_an_odd_edge() {
        let image = Rgba8Image {
            width: 3,
            height: 1,
            data: vec![255, 0, 0, 255, 0, 255, 0, 0, 0, 0, 255, 255],
        };
        let half = halved(&image);
        assert_eq!((half.width, half.height), (2, 1));
        assert_eq!(half.data, vec![255, 0, 0, 128, 0, 0, 255, 255]);
    }

    #[test]
    fn levels_are_kept_until_the_picture_changes() {
        let base = Arc::new(Rgba8Image {
            width: 4,
            height: 2,
            data: vec![200; 32],
        });
        let mut levels = ImageLevels::default();
        let first = levels.level("a", &base, 1);
        assert_eq!((first.width, first.height), (2, 1));
        assert!(Arc::ptr_eq(&first, &levels.level("a", &base, 1)));
        let last = levels.level("a", &base, 9);
        assert_eq!((last.width, last.height), (1, 1));
        assert!(Arc::ptr_eq(&first, &levels.level("a", &base, 1)));
        assert!(Arc::ptr_eq(&base, &levels.level("a", &base, 0)));
        let replaced = Arc::new((*base).clone());
        assert!(!Arc::ptr_eq(&first, &levels.level("a", &replaced, 1)));
    }
}
