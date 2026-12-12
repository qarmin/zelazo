use zelazo_ir::{Corner, Corners, Diagnostics, NodePath};
use zelazo_layout::Rect;
use zelazo_theme::Theme;

use crate::Radii;

/// The radius of each corner of `rect`: the box's `radius` but where `corners` says otherwise, fitted to the box.
pub(super) fn radii_of(
    (corners, radius): (Option<&Corners>, f32),
    rect: Rect,
    theme: &Theme,
    (path, found): (&NodePath, &mut Diagnostics),
) -> Radii {
    let Some(corners) = corners else {
        return Radii::all(radius);
    };
    let radii = corners.each().map(|corner| match corner {
        Corner::Radius => radius,
        Corner::Square => 0.0,
        Corner::Token(token) => theme.radius(token).unwrap_or_else(|problem| {
            found.push(problem.at(path));
            0.0
        }),
    });
    Radii::new(radii).fitted(rect)
}

/// The middle of a border `inset` in from the edge of `rect`, clockwise from the end of its top left corner, with
/// its rounded corners as arcs.
pub(super) fn rounded_outline(rect: Rect, radii: Radii, inset: f32) -> Vec<[f32; 2]> {
    let (left, top) = (rect.x + inset, rect.y + inset);
    let (right, bottom) = (rect.x + rect.width - inset, rect.y + rect.height - inset);
    let most = ((right - left).min(bottom - top) / 2.0).max(0.0);
    let round = |radius: f32| {
        if radius > 0.0 {
            (radius - inset).clamp(0.0, most)
        } else {
            0.0
        }
    };
    let corner = |center: [f32; 2], radius: f32, start: f32| {
        if radius > 0.0 {
            zelazo_ir::arc_points(center, radius, start, 90.0)
        } else {
            vec![center]
        }
    };
    let [top_left, top_right, bottom_right, bottom_left] = radii.array().map(round);
    [
        corner([right - top_right, top + top_right], top_right, 270.0),
        corner([right - bottom_right, bottom - bottom_right], bottom_right, 0.0),
        corner([left + bottom_left, bottom - bottom_left], bottom_left, 90.0),
        corner([left + top_left, top + top_left], top_left, 180.0),
    ]
    .concat()
}

/// The closed `outline` of `rounded_outline`, which starts at the right end of its top edge and ends at the left end,
/// as an open line that leaves out `[start, length]` of the top edge, measured from `left`.
pub(super) fn open_at_top(outline: Vec<[f32; 2]>, left: f32, [start, length]: [f32; 2]) -> Vec<[f32; 2]> {
    let (Some(&[right_end, top]), Some(&[left_end, _])) = (outline.first(), outline.last()) else {
        return outline;
    };
    let from = (left + start).clamp(left_end, right_end);
    let to = (left + start + length.max(0.0)).clamp(from, right_end);
    let mut open = Vec::with_capacity(outline.len() + 2);
    if to < right_end {
        open.push([to, top]);
    }
    open.extend(outline);
    if from > left_end {
        open.push([from, top]);
    }
    open
}

/// The middle of a border `inset` in from the edge of `rect` along the sides `first..=last` (clockwise, as
/// [`zelazo_ir::Side::index`]) only: a square corner at an open end reaches the edge of the box, a rounded one is drawn
/// halfway.
pub(super) fn along_sides(rect: Rect, radii: Radii, inset: f32, [first, last]: [usize; 2]) -> Vec<[f32; 2]> {
    let (left, top) = (rect.x + inset, rect.y + inset);
    let (right, bottom) = (rect.x + rect.width - inset, rect.y + rect.height - inset);
    let most = ((right - left).min(bottom - top) / 2.0).max(0.0);
    let round = |radius: f32| {
        if radius > 0.0 {
            (radius - inset).clamp(0.0, most)
        } else {
            0.0
        }
    };
    let [top_left, top_right, bottom_right, bottom_left] = radii.array().map(round);
    // Corner `i` ends side `i` and starts the next one; its arc starts at `270 + 90 * i` degrees.
    let corners = |corner: usize| match corner % 4 {
        0 => ([right - top_right, top + top_right], top_right),
        1 => ([right - bottom_right, bottom - bottom_right], bottom_right),
        2 => ([left + bottom_left, bottom - bottom_left], bottom_left),
        _ => ([left + top_left, top + top_left], top_left),
    };
    let along = |side: usize| match side % 4 {
        0 => [1.0, 0.0],
        1 => [0.0, 1.0],
        2 => [-1.0, 0.0],
        _ => [0.0, -1.0],
    };
    let arc = |corner: usize, from: f32, sweep: f32| {
        let (center, radius) = corners(corner);
        if radius > 0.0 {
            zelazo_ir::arc_points(center, radius, 270.0 + 90.0 * corner as f32 + from, sweep)
        } else {
            vec![center]
        }
    };
    let reach = |corner: usize, side: usize, sign: f32| {
        let (center, radius) = corners(corner);
        if radius > 0.0 {
            arc(corner, if sign > 0.0 { 0.0 } else { 45.0 }, 45.0)
        } else {
            let [x, y] = along(side);
            vec![[center[0] + sign * inset * x, center[1] + sign * inset * y]]
        }
    };
    let count = (last + 4 - first) % 4 + 1;
    let mut points = reach((first + 3) % 4, first, -1.0);
    for step in 0..count {
        let side = (first + step) % 4;
        if step + 1 < count {
            points.extend(arc(side, 0.0, 90.0));
        } else {
            points.extend(reach(side, side, 1.0));
        }
    }
    points
}
