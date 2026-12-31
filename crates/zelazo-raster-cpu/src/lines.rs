//! Lines drawn from the coverage of their capsules (`zelazo_scene::Capsule`), the model the GPU draws them with:
//! where capsules meet, a pixel takes the larger of their coverages, as the distance to the nearest of them gives.

use std::sync::Arc;

use zelazo_ir::LineCap;
use zelazo_scene::{Capsule, capsule_reach, line_capsules, polyline_bounds};
use zelazo_theme::Color;

use crate::{
    canvas::tiles_around,
    pixel::{new_pixmap, premultiply},
    renderer::Surface,
};

/// The coverage of a capsule's pixel as a level.
fn store(coverage: f32) -> u8 {
    (coverage.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

pub(crate) fn draw_line(
    surface: &mut Surface<'_>,
    line @ (points, _, _): (&[[f32; 2]], &[u32], bool),
    stroke: (f32, LineCap, Option<[f32; 2]>),
    color: Color,
) {
    let width = stroke.0;
    if !(width > 0.0 && width.is_finite()) {
        return;
    }
    let (clip, extent) = (surface.canvas.clip().rect(), surface.extent());
    let Some(area) = polyline_bounds(points, width)
        .intersect(extent)
        .and_then(|area| clip.map_or(Some(area), |clip| clip.intersect(area)))
        .and_then(|area| {
            surface
                .region
                .map_or(Some(area), |region| tiles_around(region).intersect(area))
        })
    else {
        return;
    };
    let (left, top) = (area.x.floor() as i32, area.y.floor() as i32);
    let (right, bottom) = (area.right().ceil() as i32, area.bottom().ceil() as i32);
    let row = (right - left) as usize;
    let mut alpha = vec![0_u8; row * (bottom - top) as usize];
    let reach = capsule_reach(width);
    // A cut end covers pixels up to half a pixel past its point, a little farther than `reach` from it.
    let search = reach + 0.5;
    line_capsules(line, stroke, |capsule| {
        let (low, high) = (capsule.from[1].min(capsule.to[1]), capsule.from[1].max(capsule.to[1]));
        let first_row = floor(low - search - 0.5).max(top);
        let end_row = (ceil(high + search - 0.5) + 1).min(bottom);
        for y in first_row..end_row {
            let centre = y as f32 + 0.5;
            let Some((from, to)) = columns(&capsule, centre, search) else {
                continue;
            };
            let first = floor(from - search - 0.5).max(left);
            let end = (ceil(to + search - 0.5) + 1).min(right);
            let start = (y - top) as usize * row;
            for x in first..end {
                // A pixel some capsule already covers fully keeps that whatever this one gives.
                if let Some(cell) = alpha.get_mut(start + (x - left) as usize)
                    && *cell != u8::MAX
                {
                    *cell = (*cell).max(store(capsule.coverage(width, [x as f32 + 0.5, centre])));
                }
            }
        }
    });
    let Some(mut pixmap) = new_pixmap(row as u32, (bottom - top) as u32) else {
        return;
    };
    let paint = [color.r, color.g, color.b, color.a];
    for (pixel, coverage) in pixmap
        .data_as_u8_slice_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(&alpha)
    {
        let level = crate::pixel::premultiply_channel(*coverage, paint[3]);
        *pixel = premultiply([paint[0], paint[1], paint[2], level]);
        pixel[3] = level;
    }
    pixmap.recompute_may_have_transparency();
    surface.canvas.draw_pixels(&Arc::new(pixmap), (left, top));
}

/// `value.floor() as i32` without the call to `floorf` that baseline `x86_64`, which has no rounding instruction,
/// makes for every row of every capsule.
fn floor(value: f32) -> i32 {
    let toward_zero = value as i32;
    if (toward_zero as f32) > value {
        toward_zero.saturating_sub(1)
    } else {
        toward_zero
    }
}

/// `value.ceil() as i32`, as [`floor`].
fn ceil(value: f32) -> i32 {
    let toward_zero = value as i32;
    if (toward_zero as f32) < value {
        toward_zero.saturating_add(1)
    } else {
        toward_zero
    }
}

/// The horizontal extent of the part of the capsule's middle line within `search` of the row whose centre is `y`.
fn columns(capsule: &Capsule, y: f32, search: f32) -> Option<(f32, f32)> {
    let ([ax, ay], [bx, by]) = (capsule.from, capsule.to);
    let rise = by - ay;
    let (start, end) = if rise == 0.0 {
        if (ay - y).abs() > search {
            return None;
        }
        (0.0, 1.0)
    } else {
        let (a, b) = ((y - search - ay) / rise, (y + search - ay) / rise);
        (a.min(b).max(0.0), a.max(b).min(1.0))
    };
    if start > end {
        return None;
    }
    let (x0, x1) = (ax + (bx - ax) * start, ax + (bx - ax) * end);
    Some((x0.min(x1), x0.max(x1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor_and_ceil_without_the_library_are_the_library_s() {
        let mut seed = 0x5eed_1234_u32;
        let specials = [
            0.0,
            -0.0,
            0.5,
            -0.5,
            1.0,
            -1.0,
            2.5,
            -2.5,
            1e-7,
            -1e-7,
            8_388_607.5,
            -8_388_607.5,
            3e9,
            -3e9,
        ];
        let randoms = (0..100_000).map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f32::from_bits(seed % 0x5000_0000) * if seed.is_multiple_of(2) { 1.0 } else { -1.0 }
        });
        for value in specials.into_iter().chain(randoms) {
            assert_eq!(floor(value), value.floor() as i32, "{value}");
            assert_eq!(ceil(value), value.ceil() as i32, "{value}");
        }
    }
}
