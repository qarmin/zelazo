//! The boxes of the display list on the CPU: fills, borders and shadows of rounded rectangles.

use std::sync::Arc;

use vello_cpu::peniko::Fill;
use zelazo_layout::Rect;
use zelazo_scene::Radii;
use zelazo_theme::Color as ThemeColor;

use crate::{
    paths::{ring_corners, rounded_corners, srgb},
    renderer::Surface,
    shadow::{render_shadow, tint},
};

pub(crate) fn fill(surface: &mut Surface<'_>, rect: Rect, radii: Radii, color: ThemeColor) {
    if let Some(path) = rounded_corners(rect, radii) {
        surface.canvas.fill_path(&path, srgb(color), Fill::NonZero);
    }
}

pub(crate) fn stroke(surface: &mut Surface<'_>, (rect, radii, width): (Rect, Radii, f32), color: ThemeColor) {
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
