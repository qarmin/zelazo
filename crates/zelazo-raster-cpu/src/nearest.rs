use tiny_skia::{FilterQuality, Paint, Pixmap, PixmapRef, Transform};
use zelazo_layout::Rect;

use crate::media::replacing;
use crate::renderer::Surface;

/// `pixmap` stretched over `placed` and cut to `shown`, every pixel the texel under its centre. A centre exactly on
/// the edge between two texels takes the later one, as the GPU renderer's shader does; tiny-skia's own nearest
/// sampling goes either way there with float rounding (a 16 texel image 37 pixels tall puts a centre on an edge).
pub(crate) fn fill_nearest(
    surface: &mut Surface<'_>,
    (shown, placed): (Rect, [f32; 4]),
    pixmap: PixmapRef<'_>,
    opaque: bool,
) {
    let centred = |edge: f32| (edge - 0.5).ceil().max(0.0) as u32;
    let left = centred(shown.x);
    let top = centred(shown.y);
    let right = centred(shown.right()).min(surface.pixmap.width());
    let bottom = centred(shown.bottom()).min(surface.pixmap.height());
    if left >= right || top >= bottom {
        return;
    }
    let [x, y, width, height] = placed;
    let columns: Vec<usize> = (left..right)
        .map(|column| texel_under(column, x, width, pixmap.width()))
        .collect();
    let Some(mut picked) = Pixmap::new(right - left, bottom - top) else {
        return;
    };
    let row_length = pixmap.width() as usize;
    for (row, out) in (top..bottom).zip(picked.pixels_mut().chunks_exact_mut(columns.len())) {
        let index = texel_under(row, y, height, pixmap.height());
        let Some(texels) = pixmap.pixels().chunks_exact(row_length).nth(index) else {
            continue;
        };
        for (pixel, texel) in out
            .iter_mut()
            .zip(columns.iter().filter_map(|&column| texels.get(column)))
        {
            *pixel = *texel;
        }
    }
    place_picked(surface, shown, (left, top), &picked, opaque);
}

/// `picked`, one pixel for every pixel of the surface from `corner` on, drawn there as cut by the clip of `shown`.
pub(crate) fn place_picked(surface: &mut Surface<'_>, shown: Rect, corner: (u32, u32), picked: &Pixmap, opaque: bool) {
    let (left, top) = (corner.0 as f32, corner.1 as f32);
    let Some(area) = tiny_skia::Rect::from_xywh(left, top, picked.width() as f32, picked.height() as f32) else {
        return;
    };
    let mask = surface.clip.mask_for(shown);
    let paint = Paint {
        shader: tiny_skia::Pattern::new(
            picked.as_ref(),
            tiny_skia::SpreadMode::Pad,
            FilterQuality::Nearest,
            1.0,
            Transform::from_translate(left, top),
        ),
        blend_mode: replacing(opaque, mask),
        anti_alias: false,
        ..Paint::default()
    };
    surface.pixmap.fill_rect(area, &paint, Transform::identity(), mask);
}

/// The texel of `texels` stretched from `origin` over `size` under the centre of pixel `pixel`. In f64 the
/// quotient of f32 inputs is exact enough that a centre on an edge gives the whole number itself.
fn texel_under(pixel: u32, origin: f32, size: f32, texels: u32) -> usize {
    let along = (f64::from(pixel) + 0.5 - f64::from(origin)) * f64::from(texels) / f64::from(size);
    along.floor().clamp(0.0, f64::from(texels - 1)) as usize
}

#[cfg(test)]
mod tests {
    use super::texel_under;

    #[test]
    fn a_centre_on_a_texel_edge_takes_the_later_texel() {
        // 12 texels over 37 pixels from 20: the centre of pixel 38 is 18.5 in, 6 texels exactly.
        assert_eq!(texel_under(38, 20.0, 37.0, 12), 6);
        assert_eq!(texel_under(37, 20.0, 37.0, 12), 5);
        // At 150% every third pixel centre is on an edge.
        let picked: Vec<usize> = (0..6).map(|pixel| texel_under(pixel, 0.0, 6.0, 4)).collect();
        assert_eq!(picked, [0, 1, 1, 2, 3, 3]);
        assert_eq!(texel_under(0, 5.0, 6.0, 4), 0);
        assert_eq!(texel_under(20, 5.0, 6.0, 4), 3);
    }
}
