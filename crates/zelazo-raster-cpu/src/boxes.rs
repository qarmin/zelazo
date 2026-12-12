//! The boxes of the display list on the CPU: fills, borders and shadows of rounded rectangles.

use tiny_skia::{FillRule, PixmapPaint, Transform};
use zelazo_layout::Rect;
use zelazo_scene::Radii;
use zelazo_theme::{Color as ThemeColor, TextCoverage};

use crate::clip::around;
use crate::coverage::{CoverageCache, RingKey, ShapeKey};
use crate::renderer::{Surface, skia_color, solid};
use crate::shadow::{render_shadow, tint};
use crate::shapes::{ring_corners, rounded_corners};

/// The largest box, in pixels, whose border is kept as coverage.
const LARGEST_KEPT_RING: f32 = 65_536.0;

pub(crate) fn fill(
    surface: &mut Surface<'_>,
    shapes: &mut CoverageCache<ShapeKey>,
    rect: Rect,
    radii: Radii,
    color: ThemeColor,
) {
    if let Some(path) = rounded_corners(rect, radii) {
        surface
            .clip
            .fill(surface.pixmap, &path, (rect, radii), skia_color(color), shapes);
    }
}

/// A border drawn where it was drawn before (a card whose content changed) is blended from its kept coverage, the
/// same pixels as scanning its path again.
pub(crate) fn stroke(
    surface: &mut Surface<'_>,
    rings: &mut CoverageCache<RingKey>,
    (rect, radii, width): (Rect, Radii, f32),
    color: ThemeColor,
) {
    let Some(path) = ring_corners(rect, radii, width) else {
        return;
    };
    let [top_left, top_right, bottom_right, bottom_left] = radii.array();
    let key = [
        rect.x,
        rect.y,
        rect.width,
        rect.height,
        top_left,
        top_right,
        bottom_right,
        bottom_left,
        width,
    ]
    .map(f32::to_bits);
    let within = surface.clip.reach();
    let mask = surface.clip.mask_for(rect);
    // The coverage of a ring is its whole box, mostly empty inside: a large one is cheaper to scan again, unless a
    // clip cuts it (a repaint of a region), when only the clip's part of the coverage is blended.
    let small = rect.width * rect.height <= LARGEST_KEPT_RING;
    if (small || mask.is_some()) && rings.comes_again(key) {
        let coverage = (skia_color(color), TextCoverage::Linear);
        let (pixmap_width, pixmap_height) = (surface.pixmap.width() as i32, surface.pixmap.height() as i32);
        let reach = within.unwrap_or([0, 0, pixmap_width, pixmap_height]);
        for part in around(reach, empty_inside(rect, radii, width)).into_iter().flatten() {
            rings.fill_within(surface.pixmap, (key, &path), (0.0, 0.0), coverage, mask, Some(part));
        }
    } else {
        surface
            .pixmap
            .fill_path(&path, &solid(color), FillRule::EvenOdd, Transform::identity(), mask);
    }
}

/// Whole pixels inside the ring's hole, between its inner corners, where the ring covers nothing; a pixel of margin
/// keeps anti-aliasing out.
fn empty_inside(rect: Rect, radii: Radii, width: f32) -> Rect {
    let inner_radius = radii.array().into_iter().fold(0.0_f32, f32::max) - width;
    let (inset_x, inset_y) = (width + 1.0, width + inner_radius.max(0.0) + 1.0);
    let left = (rect.x + inset_x).ceil();
    let top = (rect.y + inset_y).ceil();
    let right = (rect.right() - inset_x).floor();
    let bottom = (rect.bottom() - inset_y).floor();
    if right > left && bottom > top {
        Rect::new(left, top, right - left, bottom - top)
    } else {
        Rect::default()
    }
}

pub(crate) fn draw_shadow(surface: &mut Surface<'_>, rect: Rect, radii: Radii, shadow: &zelazo_theme::Shadow) {
    let Some(bitmap) = render_shadow(rect, radii, shadow) else {
        return;
    };
    if let Some(pixmap) = tint(&bitmap, skia_color(shadow.color)) {
        surface.pixmap.draw_pixmap(
            bitmap.x,
            bitmap.y,
            pixmap.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            surface.clip.mask_around(Rect::new(
                bitmap.x as f32,
                bitmap.y as f32,
                bitmap.width as f32,
                bitmap.height as f32,
            )),
        );
    }
}

#[cfg(test)]
mod tests {
    use tiny_skia::Pixmap;

    use super::*;
    use crate::clip::Clip;

    #[test]
    fn a_border_drawn_again_gives_the_pixels_of_scanning_its_path() {
        let (width, height) = (160, 120);
        let mut rings = vec![
            (Rect::new(10.0, 12.0, 90.0, 32.0), 6.0, 1.0),
            (Rect::new(10.5, 12.25, 90.3, 32.6), 6.0, 1.5),
            (Rect::new(20.0, 20.0, 40.0, 40.0), 20.0, 2.0),
            (Rect::new(4.0, 4.0, 150.0, 110.0), 0.0, 1.0),
            (Rect::new(-6.0, 90.0, 60.0, 50.0), 8.0, 3.0),
        ];
        let mut seed = 0x2468_ace1_u32;
        let mut next = move |limit: f32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32 * limit
        };
        for _ in 0..40 {
            let rect = Rect::new(next(80.0) - 8.0, next(60.0) - 8.0, 4.0 + next(90.0), 4.0 + next(70.0));
            rings.push((rect, next(16.0), 0.5 + next(4.0)));
        }
        let colors = [ThemeColor::rgba(28, 31, 38, 255), ThemeColor::rgba(200, 120, 40, 140)];
        let clips = [
            None,
            Some(Rect::new(2.0, 2.0, 156.0, 116.0)),
            Some(Rect::new(30.5, 20.25, 80.0, 60.5)),
        ];
        let mut cache = CoverageCache::<RingKey>::even_odd();
        // The first border scans its path, the second measures its coverage, the later ones blend it.
        for round in 0..3 {
            for clip_rect in clips {
                for &(rect, radius, line) in &rings {
                    for color in colors {
                        let path = ring_corners(rect, Radii::all(radius), line).expect("a ring");
                        let mut expected = Pixmap::new(width, height).expect("a pixmap");
                        expected.fill(tiny_skia::Color::from_rgba8(90, 200, 10, 255));
                        let mut drawn = expected.clone();
                        let mut clip = Clip::default();
                        clip.set(clip_rect, width, height);
                        let mask = clip.mask_for(rect).cloned();
                        expected.fill_path(
                            &path,
                            &solid(color),
                            FillRule::EvenOdd,
                            Transform::identity(),
                            mask.as_ref(),
                        );
                        let mut surface = Surface {
                            pixmap: &mut drawn,
                            clip,
                            region: None,
                        };
                        stroke(&mut surface, &mut cache, (rect, Radii::all(radius), line), color);
                        assert!(
                            expected.data() == drawn.data(),
                            "round {round}, clip {clip_rect:?}, {rect:?} r {radius} w {line} {color:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_large_border_cut_by_a_clip_gives_the_pixels_of_scanning_its_path() {
        let (width, height) = (420, 300);
        let rect = Rect::new(3.5, 4.25, 400.0, 280.0);
        let mut cache = CoverageCache::<RingKey>::even_odd();
        for clip_rect in [Rect::new(0.0, 10.0, 420.0, 40.5), Rect::new(390.25, 0.0, 30.0, 300.0)] {
            for round in 0..3 {
                let path = ring_corners(rect, Radii::all(8.0), 1.5).expect("a ring");
                let mut expected = Pixmap::new(width, height).expect("a pixmap");
                expected.fill(tiny_skia::Color::from_rgba8(90, 200, 10, 255));
                let mut drawn = expected.clone();
                let mut clip = Clip::default();
                clip.set(Some(clip_rect), width, height);
                let mask = clip.mask_for(rect).cloned();
                let color = ThemeColor::rgba(200, 120, 40, 140);
                expected.fill_path(
                    &path,
                    &solid(color),
                    FillRule::EvenOdd,
                    Transform::identity(),
                    mask.as_ref(),
                );
                let mut surface = Surface {
                    pixmap: &mut drawn,
                    clip,
                    region: None,
                };
                stroke(&mut surface, &mut cache, (rect, Radii::all(8.0), 1.5), color);
                assert!(expected.data() == drawn.data(), "round {round}, clip {clip_rect:?}");
            }
        }
    }
}
