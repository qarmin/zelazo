//! Regions of a frame in whole pixels, and what uploading them cost.

/// A rectangle of whole pixels inside a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl PixelRect {
    /// The pixels that a rectangle in window coordinates touches, cut to the frame; `None` when it touches none.
    pub fn covering(x: f32, y: f32, width: f32, height: f32, frame: (u32, u32)) -> Option<Self> {
        let edge = |value: f32, limit: u32| {
            if value.is_nan() {
                0
            } else {
                // Float to integer casts saturate, so a huge or negative edge lands on the frame border.
                (value as u32).min(limit)
            }
        };
        let (left, top) = (edge(x.floor(), frame.0), edge(y.floor(), frame.1));
        let (right, bottom) = (edge((x + width).ceil(), frame.0), edge((y + height).ceil(), frame.1));
        (right > left && bottom > top).then(|| Self {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        })
    }

    /// The region one pixel larger on every side, cut to the frame. For repainting what the GPU drew: glyph
    /// bitmaps are placed on whole pixels and may reach a pixel beyond the box their text was laid out in.
    #[must_use]
    pub fn grown(self, frame: (u32, u32)) -> Self {
        let (x, y) = (self.x.saturating_sub(1), self.y.saturating_sub(1));
        Self {
            x,
            y,
            width: (self.x + self.width + 1).min(frame.0).saturating_sub(x),
            height: (self.y + self.height + 1).min(frame.1).saturating_sub(y),
        }
    }
}

/// What one upload cost: these are the numbers for `stats` and the overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UploadStats {
    pub regions: usize,
    pub bytes: usize,
    /// The texture was created again because the frame size changed.
    pub reallocated: bool,
}

/// `regions` merged until at most `most` are left, each time the two whose bounding box covers the fewest pixels
/// neither of them did (as Slint's partial renderer chooses), so a scattered change is still painted in pieces.
pub fn merged_regions(mut regions: Vec<PixelRect>, most: usize) -> Vec<PixelRect> {
    while regions.len() > most.max(1) {
        let mut best: Option<(i64, usize, usize)> = None;
        for (first, a) in regions.iter().enumerate() {
            for (offset, b) in regions.iter().skip(first + 1).enumerate() {
                let waste = area(&union(a, b)) - area(a) - area(b);
                if best.is_none_or(|(least, _, _)| waste < least) {
                    best = Some((waste, first, first + 1 + offset));
                }
            }
        }
        let Some((_, first, second)) = best else {
            break;
        };
        let taken = regions.swap_remove(second);
        if let Some(kept) = regions.get_mut(first) {
            *kept = union(kept, &taken);
        }
    }
    regions
}

fn area(rect: &PixelRect) -> i64 {
    i64::from(rect.width) * i64::from(rect.height)
}

fn union(a: &PixelRect, b: &PixelRect) -> PixelRect {
    let (left, top) = (a.x.min(b.x), a.y.min(b.y));
    let right = (a.x + a.width).max(b.x + b.width);
    let bottom = (a.y + a.height).max(b.y + b.height);
    PixelRect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    }
}

#[cfg(test)]
mod tests {
    use super::{PixelRect, merged_regions};

    fn rect(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
        PixelRect { x, y, width, height }
    }

    #[test]
    fn the_regions_that_waste_least_together_merge_first() {
        let regions = vec![
            rect(0, 0, 10, 10),
            rect(500, 500, 10, 10),
            rect(12, 0, 10, 10),
            rect(0, 300, 10, 10),
        ];
        assert_eq!(
            merged_regions(regions.clone(), 3),
            [rect(0, 0, 22, 10), rect(500, 500, 10, 10), rect(0, 300, 10, 10)]
        );
        assert_eq!(merged_regions(regions.clone(), 4), regions);
        assert_eq!(merged_regions(regions, 1), [rect(0, 0, 510, 510)]);
    }
}
