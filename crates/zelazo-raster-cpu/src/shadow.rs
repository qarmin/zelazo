mod blur;

use std::{cell::RefCell, ops::Range};

use vello_cpu::Pixmap;
use zelazo_layout::Rect;
use zelazo_scene::{Radii, shadow_reach};
use zelazo_theme::{Color, Shadow};

use self::blur::{box_blur, box_width};
use crate::{canvas::TILE, coverage::CoverageRaster, paths::rounded_corners, pixel::pixmap_from_bytes};

thread_local! {
    static RASTER: RefCell<CoverageRaster> = RefCell::new(CoverageRaster::new());
}

/// Largest shadow in pixels; a larger one is almost certainly a wrong number.
const MAX_AREA: u64 = 16 * 1024 * 1024;

/// The pixels of a shadow along one axis. Between its corners every one is the same, so only one of those is kept and
/// stands for the `left_out` after it too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    /// Where the shadow begins, in window pixels.
    start: i32,
    length: usize,
    /// The one that repeats.
    middle: usize,
    left_out: usize,
}

impl Span {
    /// `near` and `far` pixels at the ends hold a corner and what the blur mixes into it. Whole tiles are left out, so the
    /// far edge of the shape falls on the same place of a tile as in the whole shadow.
    fn new(start: i32, length: usize, near: usize, far: usize) -> Self {
        let same = length.saturating_sub(near + far);
        Self {
            start,
            length,
            middle: near,
            left_out: same.saturating_sub(1) / TILE as usize * TILE as usize,
        }
    }

    fn kept(self) -> usize {
        self.length - self.left_out
    }

    /// Which kept pixel stands for the one at `index`.
    fn source(self, index: usize) -> usize {
        if index <= self.middle {
            index
        } else {
            index.saturating_sub(self.left_out).max(self.middle)
        }
    }

    /// The pixels of the tiles between two edges in the window and of one more at each end, from the start of the shadow: the
    /// tiles along the edge of a picture are rounded in another way than those inside it.
    fn within(self, from: f32, to: f32) -> Range<usize> {
        let index = |tile: i32| (tile * TILE - self.start).clamp(0, self.length as i32) as usize;
        index((from as i32).div_euclid(TILE) - 1)..index((to.ceil() as i32 + TILE - 1).div_euclid(TILE) + 1)
    }
}

/// A shadow's coverage as 8-bit alpha, positioned in window pixels.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ShadowBitmap {
    across: Span,
    down: Span,
    alpha: Vec<u8>,
}

/// Coverage of `rect` (its corners rounded by `radii`) moved by the shadow offset, grown by the spread and
/// blurred. The blur is three integer box passes per axis, which approximates a Gaussian and gives the same bytes
/// everywhere.
pub(crate) fn render_shadow(rect: Rect, radii: Radii, shadow: &Shadow) -> Option<ShadowBitmap> {
    render_with(rect, radii, shadow, Span::new)
}

/// `span` takes the start, the length and the pixels to keep at both ends.
fn render_with(
    rect: Rect,
    radii: Radii,
    shadow: &Shadow,
    span: impl Fn(i32, usize, usize, usize) -> Span,
) -> Option<ShadowBitmap> {
    let reach = shadow_reach(shadow);
    let left = (rect.x + shadow.x - reach).floor();
    let top = (rect.y + shadow.y - reach).floor();
    let width = (rect.right() + shadow.x + reach).ceil() - left;
    let height = (rect.bottom() + shadow.y + reach).ceil() - top;
    if width < 1.0 || height < 1.0 || (width as u64) * (height as u64) > MAX_AREA {
        return None;
    }
    let spread = shadow.spread;
    let mut shape = Rect::new(
        rect.x + shadow.x - spread - left,
        rect.y + shadow.y - spread - top,
        rect.width + 2.0 * spread,
        rect.height + 2.0 * spread,
    );
    let radii = radii.grown(spread);
    let blur = (shadow.blur > 0.0).then(|| box_width(shadow.blur));
    let corner = radii
        .array()
        .into_iter()
        .fold(0.0, f32::max)
        .min(shape.width.min(shape.height));
    let mixed = corner + 3.0 * blur.map_or(0.0, |width| (width / 2) as f32) + 1.0;
    let ends =
        |from: f32, to: f32, length: f32| ((from + mixed).ceil() as usize, (length - to + mixed).ceil() as usize);
    let (near, far) = ends(shape.x, shape.right(), width);
    let across = span(left as i32, width as usize, near, far);
    let (near, far) = ends(shape.y, shape.bottom(), height);
    let down = span(top as i32, height as usize, near, far);
    shape.width -= across.left_out as f32;
    shape.height -= down.left_out as f32;
    let mut alpha = coverage(across.kept() as u32, down.kept() as u32, shape, radii)?;
    if let Some(box_width) = blur {
        box_blur(&mut alpha, across.kept(), down.kept(), box_width);
    }
    Some(ShadowBitmap { across, down, alpha })
}

impl ShadowBitmap {
    /// The pixels of the shadow in `area` (all of them without one) in its color, ready to be drawn as an image with the
    /// top left corner at the point; `None` when there are none.
    pub(crate) fn tinted(&self, color: Color, area: Option<Rect>) -> Option<(Pixmap, (i32, i32))> {
        let (columns, rows) = match area {
            Some(area) => (
                self.across.within(area.x, area.right()),
                self.down.within(area.y, area.bottom()),
            ),
            None => (0..self.across.length, 0..self.down.length),
        };
        let at = (
            self.across.start + columns.start as i32,
            self.down.start + rows.start as i32,
        );
        let size = (columns.len() as u32, rows.len() as u32);
        if columns.is_empty() || rows.is_empty() {
            return None;
        }
        let pixels = tints(color);
        let mut data: Vec<u8> = Vec::with_capacity(columns.len() * rows.len() * 4);
        let mut last: Option<usize> = None;
        for row in rows {
            let source = self.down.source(row);
            if last == Some(source) {
                data.extend_from_within(data.len() - columns.len() * 4..);
                continue;
            }
            last = Some(source);
            let kept = self.alpha.chunks_exact(self.across.kept()).nth(source)?;
            data.extend(columns.clone().flat_map(|column| {
                let coverage = kept.get(self.across.source(column)).copied().unwrap_or_default();
                pixels.get(usize::from(coverage)).copied().unwrap_or_default()
            }));
        }
        Some((pixmap_from_bytes(size.0, size.1, &data)?, at))
    }
}

/// The premultiplied color at every coverage.
fn tints(color: Color) -> [[u8; 4]; 256] {
    let channel = |value: u8, alpha: u32| ((u32::from(value) * alpha + 127) / 255).min(alpha) as u8;
    std::array::from_fn(|coverage| {
        let alpha = (coverage as u32 * u32::from(color.a) + 127) / 255;
        [
            channel(color.r, alpha),
            channel(color.g, alpha),
            channel(color.b, alpha),
            alpha as u8,
        ]
    })
}

fn coverage(width: u32, height: u32, shape: Rect, radii: Radii) -> Option<Vec<u8>> {
    let Some(path) = rounded_corners(shape, radii) else {
        return Some(vec![0; width as usize * height as usize]);
    };
    RASTER.with(|raster| raster.borrow_mut().render_path((width, height), &path))
}

#[cfg(test)]
mod tests {
    use zelazo_theme::Color as ThemeColor;

    use super::*;

    fn shadow(blur: f32, spread: f32) -> Shadow {
        Shadow {
            x: 0.0,
            y: 0.0,
            blur,
            spread,
            color: ThemeColor::rgba(0, 0, 0, 200),
        }
    }

    fn at(bitmap: &ShadowBitmap, x: i32, y: i32) -> u8 {
        let index = |span: Span, at: i32| {
            usize::try_from(at - span.start)
                .ok()
                .filter(|&index| index < span.length)
        };
        let (Some(column), Some(row)) = (index(bitmap.across, x), index(bitmap.down, y)) else {
            return 0;
        };
        let kept = bitmap.down.source(row) * bitmap.across.kept() + bitmap.across.source(column);
        bitmap.alpha.get(kept).copied().unwrap_or(0)
    }

    #[test]
    fn without_blur_the_shadow_is_the_hard_shape() {
        let bitmap = render_shadow(Rect::new(10.0, 10.0, 20.0, 20.0), Radii::ZERO, &shadow(0.0, 0.0)).unwrap();
        assert_eq!((at(&bitmap, 10, 10), at(&bitmap, 29, 29)), (255, 255));
        assert_eq!((at(&bitmap, 9, 15), at(&bitmap, 30, 15)), (0, 0));
    }

    #[test]
    fn blur_fades_smoothly_symmetrically_and_stays_inside_the_reach() {
        let bitmap = render_shadow(Rect::new(40.0, 40.0, 40.0, 40.0), Radii::ZERO, &shadow(8.0, 0.0)).unwrap();
        let row: Vec<u8> = (30..90).map(|x| at(&bitmap, x, 60)).collect();
        assert!(
            row.windows(2).take(25).all(|pair| pair[1] >= pair[0]),
            "rising towards the box: {row:?}"
        );
        let mirrored: Vec<u8> = row.iter().rev().copied().collect();
        assert_eq!(
            row, mirrored,
            "pixels 30..90 mirror around the box centre between 59 and 60"
        );
        assert_eq!(at(&bitmap, 60, 60), 255);
        let edge = at(&bitmap, 40, 60);
        assert!((100..=160).contains(&edge), "half way at the edge: {edge}");
        assert_eq!(bitmap.alpha.first().copied(), Some(0));
        assert!(bitmap.across.start <= 40 - 8 && bitmap.across.length >= 40 + 16);
    }

    #[test]
    fn a_blurred_shadow_of_a_tiny_box_never_gets_brighter_than_its_source() {
        let bitmap = render_shadow(Rect::new(20.0, 20.0, 2.0, 2.0), Radii::ZERO, &shadow(10.0, 0.0)).unwrap();
        assert!(bitmap.alpha.iter().all(|&v| v < 40), "{:?}", bitmap.alpha.iter().max());
        assert!(bitmap.alpha.iter().any(|&v| v > 0));
    }

    #[test]
    fn spread_and_offset_move_the_edges() {
        let mut spread = shadow(0.0, 4.0);
        spread.x = 3.0;
        let bitmap = render_shadow(Rect::new(20.0, 20.0, 10.0, 10.0), Radii::ZERO, &spread).unwrap();
        assert_eq!(
            (at(&bitmap, 19, 25), at(&bitmap, 18, 25)),
            (255, 0),
            "left edge: 20 + 3 - 4 = 19"
        );
        assert_eq!(
            (at(&bitmap, 36, 25), at(&bitmap, 37, 25)),
            (255, 0),
            "right edge: 30 + 3 + 4 = 37"
        );
    }

    #[test]
    fn absurd_sizes_are_refused() {
        assert!(render_shadow(Rect::new(0.0, 0.0, 1.0e6, 1.0e6), Radii::ZERO, &shadow(0.0, 0.0)).is_none());
    }

    #[test]
    fn tinting_scales_the_color_by_coverage_and_alpha() {
        let bitmap = ShadowBitmap {
            across: Span::new(3, 2, 1, 1),
            down: Span::new(5, 1, 1, 0),
            alpha: vec![255, 0],
        };
        let (pixmap, at) = bitmap.tinted(Color::rgba(255, 0, 0, 200), None).unwrap();
        assert_eq!(pixmap.data_as_u8_slice(), &[200, 0, 0, 200, 0, 0, 0, 0]);
        assert_eq!(at, (3, 5));
    }

    /// Every pixel for itself.
    fn whole(start: i32, length: usize, _: usize, _: usize) -> Span {
        Span::new(start, length, length, 0)
    }

    #[test]
    fn the_sides_left_out_give_the_pixels_of_the_whole_shadow() {
        let ink = Color::rgba(90, 40, 200, 170);
        let uneven = Radii {
            top_left: 0.0,
            top_right: 30.0,
            bottom_right: 5.5,
            bottom_left: 12.0,
        };
        for (width, height) in [(300.0, 200.0), (260.25, 31.5), (18.0, 400.75), (90.0, 90.0)] {
            for radii in [Radii::ZERO, Radii::all(12.0), Radii::all(999.0), uneven] {
                for (blur, spread) in [(0.0, 0.0), (3.0, 1.0), (24.0, 0.0), (10.0, -4.0)] {
                    let (rect, shadow) = (Rect::new(33.0, 21.5, width, height), shadow(blur, spread));
                    let short = render_shadow(rect, radii, &shadow).unwrap();
                    let all = render_with(rect, radii, &shadow, whole).unwrap();
                    let case = format!("{width} x {height}, {radii:?}, blur {blur}, spread {spread}");
                    for area in [None, Some(Rect::new(41.0, 30.0, 70.0, 95.0))] {
                        let (short, all) = (short.tinted(ink, area), all.tinted(ink, area));
                        let bytes = |drawn: &Option<(Pixmap, (i32, i32))>| {
                            drawn
                                .as_ref()
                                .map(|(pixmap, at)| (pixmap.data_as_u8_slice().to_vec(), *at))
                        };
                        assert!(bytes(&short) == bytes(&all), "{case}, {area:?}");
                    }
                }
            }
        }
        let popup = render_shadow(Rect::new(0.0, 0.0, 500.0, 400.0), Radii::all(12.0), &shadow(24.0, 0.0)).unwrap();
        assert!(popup.alpha.len() < 210 * 210, "{}", popup.alpha.len());
    }
}
