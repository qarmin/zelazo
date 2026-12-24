//! Large boxes in parts. Every pixel of a quad runs the program of its kind, and most pixels of a large box need none
//! of it: inside a border there is nothing, inside a fill or a shadow one color. So a large box is drawn as the ring
//! along its edges, by the program of its kind, and what lies within: left out for a border, else a plain quad
//! (`gl/kinds.rs` has a program of a few instructions for those). The pixels stay the same.

use zelazo_layout::Rect;

use super::{Instance, KIND_FILL, KIND_SHADOW, KIND_STROKE, rect_array};

/// The pixels within the ring from which on a box is drawn in parts: below, the quads and the change of the program
/// cost more than the pixels.
const WORTH_PARTING: f32 = 10_000.0;

/// How far from its edges, in standard deviations, a blurred box is as dark as it gets.
const BLUR_REACH: f32 = 3.0;

/// What `shadow_coverage` of the shaders gives further inside than the blur reaches: the sum of its eight samples.
const SHADOW_INSIDE: f32 = 0.997_87;

/// The whole pixels of `quad` that lie far enough from the edges of its shape to be one color, or nothing.
fn within(quad: &Instance) -> Option<Rect> {
    let [_, size, kind, _] = quad.params;
    let radius = quad.radii.into_iter().fold(0.0, f32::max);
    let (across, down) = if kind == KIND_FILL && radius > 0.0 {
        (0.0, radius)
    } else if kind == KIND_STROKE {
        (size, radius.max(size))
    } else if kind == KIND_SHADOW {
        (BLUR_REACH * size, BLUR_REACH * size + radius)
    } else {
        return None;
    };
    let [x, y, width, height] = quad.shape;
    let (left, top) = ((x + across).ceil(), (y + down).ceil());
    let (right, bottom) = ((x + width - across).floor(), (y + height - down).floor());
    let inner = Rect::new(left, top, right - left, bottom - top);
    // Edges that are not numbers fail here.
    let pixels = inner.width * inner.height;
    (inner.width > 0.0 && inner.height > 0.0 && pixels.is_finite() && pixels >= WORTH_PARTING).then_some(inner)
}

/// Adds `quad`, a box of `KIND_FILL`, `KIND_STROKE` or `KIND_SHADOW`, whole or in parts.
pub(super) fn push_box(quad: Instance, out: &mut Vec<Instance>) {
    let Some(inner) = within(&quad) else {
        out.push(quad);
        return;
    };
    let [_, _, kind, _] = quad.params;
    if kind != KIND_STROKE {
        let share = if kind == KIND_SHADOW && quad.params[1] > 0.0 {
            SHADOW_INSIDE
        } else {
            1.0
        };
        out.push(Instance {
            bounds: rect_array(inner),
            shape: rect_array(inner),
            color: quad.color.map(|channel| channel * share),
            params: [0.0, 0.0, KIND_FILL, 0.0],
            radii: [0.0; 4],
            ..quad
        });
    }
    let [x, y, width, height] = quad.bounds;
    let (right, bottom) = (x + width, y + height);
    let ring = [
        [x, y, width, inner.y - y],
        [x, inner.y, inner.x - x, inner.height],
        [inner.right(), inner.y, right - inner.right(), inner.height],
        [x, inner.bottom(), width, bottom - inner.bottom()],
    ];
    out.extend(
        ring.into_iter()
            .filter(|[_, _, width, height]| *width > 0.0 && *height > 0.0)
            .map(|bounds| Instance { bounds, ..quad }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::instances::UNCLIPPED;

    fn quad(shape: [f32; 4], radius: f32, params: [f32; 4]) -> Instance {
        let [x, y, width, height] = shape;
        let reach = if params[2] == KIND_SHADOW { 3.0 * params[1] } else { 0.0 };
        let (left, top) = ((x - reach).floor(), (y - reach).floor());
        let (right, bottom) = ((x + width + reach).ceil(), (y + height + reach).ceil());
        Instance {
            bounds: [left, top, right - left, bottom - top],
            shape,
            clip: UNCLIPPED,
            color: [0.5, 0.25, 0.0, 0.5],
            params,
            radii: [radius; 4],
            clip_radii: [0.0; 4],
        }
    }

    fn parts(quad: Instance) -> Vec<Instance> {
        let mut out = Vec::new();
        push_box(quad, &mut out);
        out
    }

    const FILL: [f32; 4] = [0.0, 0.0, KIND_FILL, 0.0];
    const STROKE: [f32; 4] = [0.0, 2.0, KIND_STROKE, 0.0];
    const SHADOW: [f32; 4] = [0.0, 4.0, KIND_SHADOW, 0.0];

    #[test]
    fn every_pixel_of_a_large_box_is_in_one_of_its_parts_or_within_its_border() {
        for shape in [[10.0, 20.0, 300.0, 200.0], [10.3, 20.7, 300.5, 200.1]] {
            for params in [FILL, STROKE, SHADOW] {
                let whole = quad(shape, 6.0, params);
                let parts = parts(whole);
                assert!(parts.len() > 1, "{params:?}");
                let [x, y, width, height] = whole.bounds;
                for row in 0..height as u32 {
                    for column in 0..width as u32 {
                        let at = (x + column as f32 + 0.5, y + row as f32 + 0.5);
                        let holding = |[x, y, width, height]: [f32; 4]| {
                            at.0 > x && at.0 < x + width && at.1 > y && at.1 < y + height
                        };
                        let holders = parts.iter().filter(|part| holding(part.bounds)).count();
                        let [left, top, wide, high] = whole.shape;
                        let border = [left + 2.0, top + 6.0, wide - 4.0, high - 12.0];
                        let empty = params == STROKE && holding(border);
                        assert!(holders == 1 || (empty && holders == 0), "{params:?} {at:?}: {holders}");
                    }
                }
            }
        }
    }

    #[test]
    fn what_lies_within_is_a_plain_quad_of_the_same_color() {
        let inner = parts(quad([10.0, 20.0, 300.0, 200.0], 6.0, FILL))[0];
        assert_eq!(
            (inner.bounds, inner.shape),
            ([10.0, 26.0, 300.0, 188.0], [10.0, 26.0, 300.0, 188.0])
        );
        assert_eq!((inner.color, inner.radii), ([0.5, 0.25, 0.0, 0.5], [0.0; 4]));
        let dark = parts(quad([10.0, 20.0, 300.0, 200.0], 6.0, SHADOW))[0];
        assert_eq!((dark.bounds, dark.params), ([22.0, 38.0, 276.0, 164.0], FILL));
        assert_eq!(dark.color[3], 0.5 * SHADOW_INSIDE);
    }

    #[test]
    fn small_and_odd_boxes_and_boxes_without_corners_stay_whole() {
        let odd = [f32::NAN, f32::INFINITY, -300.0];
        let large = [0.0, 0.0, 300.0, 200.0];
        let mut whole = vec![quad([0.0, 0.0, 120.0, 32.0], 6.0, FILL), quad(large, 0.0, FILL)];
        whole.extend(odd.map(|width| quad([0.0, 0.0, width, 200.0], 6.0, STROKE)));
        whole.extend(odd.map(|x| quad([x, 0.0, 10.0, 200.0], 6.0, FILL)));
        whole.push(quad(large, 150.0, FILL));
        whole.push(quad(large, 0.0, [0.0, 150.0, KIND_STROKE, 0.0]));
        whole.push(quad(large, f32::NAN, [0.0, f32::NAN, KIND_SHADOW, 0.0]));
        for quad in whole {
            assert_eq!(parts(quad).len(), 1, "{quad:?}");
        }
    }

    #[test]
    fn a_shadow_is_as_dark_inside_as_the_shader_samples_it() {
        let sum: f32 = (0..8)
            .map(|sample| {
                let at = -BLUR_REACH + (sample as f32 + 0.5) * BLUR_REACH / 4.0;
                (-0.5 * at * at).exp() / 2.506_628_3 * BLUR_REACH / 4.0
            })
            .sum();
        assert!((sum - SHADOW_INSIDE).abs() < 1.0e-4, "{sum}");
    }
}
