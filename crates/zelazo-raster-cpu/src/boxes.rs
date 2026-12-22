//! The boxes of the display list on the CPU: fills, borders and shadows of rounded rectangles.

use std::sync::Arc;

use vello_cpu::peniko::Fill;
use zelazo_layout::Rect;
use zelazo_scene::Radii;
use zelazo_theme::Color as ThemeColor;

use crate::{
    paths::{corner_pie, ring_corners, rounded_corners, srgb},
    renderer::Surface,
    shadow::{render_shadow, tint},
};

// A box of whole pixels with one whole radius is drawn as rectangles and four corners: a big rounded pane as one
// path cost a frame of the grid view a fifth of its time in strips (mykrut, callgrind).
pub(crate) fn fill(surface: &mut Surface<'_>, rect: Rect, radii: Radii, color: ThemeColor) {
    if radii.is_square() {
        if !rect.is_empty() {
            surface.canvas.fill_rect(rect, srgb(color));
        }
        return;
    }
    if let Some(radius) = whole_corner_radius(rect, radii, 0.0) {
        let Rect { x, y, width, height } = rect;
        let bands = [
            Rect::new(x, y + radius, width, height - 2.0 * radius),
            Rect::new(x + radius, y, width - 2.0 * radius, radius),
            Rect::new(x + radius, rect.bottom() - radius, width - 2.0 * radius, radius),
        ];
        for band in bands.into_iter().filter(|band| !band.is_empty()) {
            surface.canvas.fill_rect(band, srgb(color));
        }
        for (center, from) in corner_centres(rect, radius) {
            surface
                .canvas
                .fill_path(&corner_pie(center, radius, from), srgb(color), Fill::NonZero);
        }
        return;
    }
    if let Some(path) = rounded_corners(rect, radii) {
        surface.canvas.fill_path(&path, srgb(color), Fill::NonZero);
    }
}

pub(crate) fn stroke(surface: &mut Surface<'_>, (rect, radii, width): (Rect, Radii, f32), color: ThemeColor) {
    if radii.is_square()
        && let Some(sides) = whole_pixel_sides(rect, width)
    {
        for side in sides {
            surface.canvas.fill_rect(side, srgb(color));
        }
        return;
    }
    if let Some(radius) = whole_corner_radius(rect, radii, width)
        && width.fract() == 0.0
        && width > 0.0
    {
        let Rect {
            x,
            y,
            width: across,
            height,
        } = rect;
        let sides = [
            Rect::new(x + radius, y, across - 2.0 * radius, width),
            Rect::new(x + radius, rect.bottom() - width, across - 2.0 * radius, width),
            Rect::new(x, y + radius, width, height - 2.0 * radius),
            Rect::new(rect.right() - width, y + radius, width, height - 2.0 * radius),
        ];
        for side in sides.into_iter().filter(|side| !side.is_empty()) {
            surface.canvas.fill_rect(side, srgb(color));
        }
        for (center, from) in corner_centres(rect, radius) {
            let mut ring = corner_pie(center, radius, from);
            if radius > width {
                ring.extend(corner_pie(center, radius - width, from));
            }
            surface.canvas.fill_path(&ring, srgb(color), Fill::EvenOdd);
        }
        return;
    }
    if let Some(path) = ring_corners(rect, radii, width) {
        surface.canvas.fill_path(&path, srgb(color), Fill::EvenOdd);
    }
}

pub(crate) fn draw_shadow(surface: &mut Surface<'_>, rect: Rect, radii: Radii, shadow: &zelazo_theme::Shadow) {
    let Some(bitmap) = render_shadow(rect, radii, shadow) else {
        return;
    };
    if let Some(pixmap) = tint(&bitmap, shadow.color) {
        surface.canvas.draw_pixels(&Arc::new(pixmap), (bitmap.x, bitmap.y));
    }
}

/// The four sides of a square border as rectangles that do not overlap: top and bottom whole, left and right between.
/// Only on whole pixels, where no pixel is covered by two of them and they give exactly the pixels of the ring.
fn whole_pixel_sides(rect: Rect, width: f32) -> Option<[Rect; 4]> {
    let whole = |value: f32| value.fract() == 0.0;
    let inner_height = rect.height - 2.0 * width;
    if !(whole(rect.x) && whole(rect.y) && whole(rect.width) && whole(rect.height) && whole(width))
        || width <= 0.0
        || rect.width <= 2.0 * width
        || inner_height <= 0.0
    {
        return None;
    }
    Some([
        Rect::new(rect.x, rect.y, rect.width, width),
        Rect::new(rect.x, rect.bottom() - width, rect.width, width),
        Rect::new(rect.x, rect.y + width, width, inner_height),
        Rect::new(rect.right() - width, rect.y + width, width, inner_height),
    ])
}

/// The radius of all four corners when the box and it are whole pixels (cut at half the shorter side as
/// `rounded_corners` does) and it is at least `at_least`, so the pieces of the box meet on pixel edges.
fn whole_corner_radius(rect: Rect, radii: Radii, at_least: f32) -> Option<f32> {
    let whole = |value: f32| value.fract() == 0.0;
    let radius = radii.uniform()?.min(rect.width / 2.0).min(rect.height / 2.0);
    (whole(rect.x)
        && whole(rect.y)
        && whole(rect.width)
        && whole(rect.height)
        && whole(radius)
        && radius > 0.0
        && radius >= at_least)
        .then_some(radius)
}

/// The centre of each corner's circle with the angle its quarter starts at, clockwise from the top left.
fn corner_centres(rect: Rect, radius: f32) -> [((f32, f32), f64); 4] {
    let quarter = std::f64::consts::FRAC_PI_2;
    let (left, top) = (rect.x + radius, rect.y + radius);
    let (right, bottom) = (rect.right() - radius, rect.bottom() - radius);
    [
        ((left, top), 2.0 * quarter),
        ((right, top), -quarter),
        ((right, bottom), 0.0),
        ((left, bottom), quarter),
    ]
}

#[cfg(test)]
mod tests {
    use vello_cpu::{Level, Pixmap};

    use super::*;
    use crate::canvas::Canvas;

    const SIZE: u16 = 120;

    fn drawn(draw: impl FnOnce(&mut Surface<'_>)) -> Pixmap {
        let mut pixmap = Pixmap::new(SIZE, SIZE);
        let mut canvas = Canvas::new(Level::new());
        canvas.begin_surface((u32::from(SIZE), u32::from(SIZE)));
        draw(&mut Surface {
            pixmap: &mut pixmap,
            canvas: &mut canvas,
            region: None,
        });
        canvas.flush(&mut pixmap);
        pixmap
    }

    fn largest_difference(a: &Pixmap, b: &Pixmap) -> u8 {
        let bytes =
            |pixmap: &Pixmap| -> Vec<u8> { pixmap.data().iter().flat_map(|pixel| pixel.to_u8_array()).collect() };
        bytes(a)
            .iter()
            .zip(bytes(b))
            .map(|(x, y)| x.abs_diff(y))
            .max()
            .unwrap_or(0)
    }

    const COLOR: ThemeColor = ThemeColor::rgba(40, 120, 200, 230);

    #[test]
    fn boxes_in_pieces_match_the_one_path() {
        let cases = [
            (Rect::new(10.0, 12.0, 90.0, 70.0), 4.0, 1.0),
            (Rect::new(3.0, 5.0, 100.0, 8.0), 9999.0, 1.0),
            (Rect::new(20.0, 20.0, 16.0, 16.0), 8.0, 2.0),
            (Rect::new(7.0, 9.0, 60.0, 40.0), 12.0, 3.0),
            (Rect::new(7.0, 9.0, 60.0, 40.0), 2.0, 2.0),
        ];
        for (rect, radius, width) in cases {
            let radii = Radii::all(radius);
            assert!(
                whole_corner_radius(rect, radii, width).is_some(),
                "{rect:?} takes the pieces"
            );
            let pieces = drawn(|surface| fill(surface, rect, radii, COLOR));
            let path = drawn(|surface| {
                surface
                    .canvas
                    .fill_path(&rounded_corners(rect, radii).unwrap(), srgb(COLOR), Fill::NonZero);
            });
            assert!(largest_difference(&pieces, &path) <= 1, "fill {rect:?} radius {radius}");
            let pieces = drawn(|surface| stroke(surface, (rect, radii, width), COLOR));
            let path = drawn(|surface| {
                surface
                    .canvas
                    .fill_path(&ring_corners(rect, radii, width).unwrap(), srgb(COLOR), Fill::EvenOdd);
            });
            assert!(
                largest_difference(&pieces, &path) <= 1,
                "stroke {rect:?} radius {radius} width {width}"
            );
        }
    }

    #[test]
    fn square_boxes_as_rectangles_match_the_one_path() {
        let rect = Rect::new(10.0, 12.0, 90.0, 70.0);
        let rects = drawn(|surface| stroke(surface, (rect, Radii::ZERO, 2.0), COLOR));
        let path = drawn(|surface| {
            surface.canvas.fill_path(
                &ring_corners(rect, Radii::ZERO, 2.0).unwrap(),
                srgb(COLOR),
                Fill::EvenOdd,
            );
        });
        assert_eq!(largest_difference(&rects, &path), 0);
        let rects = drawn(|surface| fill(surface, rect, Radii::ZERO, COLOR));
        let path = drawn(|surface| {
            surface
                .canvas
                .fill_path(&rounded_corners(rect, Radii::ZERO).unwrap(), srgb(COLOR), Fill::NonZero);
        });
        assert_eq!(largest_difference(&rects, &path), 0);
    }
}
