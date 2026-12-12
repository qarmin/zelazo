use tiny_skia::{
    Color, GradientStop, LinearGradient, Paint, Path, PathBuilder, Point, RadialGradient, SpreadMode, SweepGradient,
    Transform,
};
use zelazo_ir::GradientShape;
use zelazo_layout::Rect;
use zelazo_scene::Radii;

/// Cubic Bezier control distance that makes a quarter circle: 4/3 * (sqrt(2) - 1).
const KAPPA: f32 = 0.552_284_8;

/// A rectangle with each corner rounded by its radius, none beyond half the shorter side.
pub fn rounded_corners(rect: Rect, radii: Radii) -> Option<Path> {
    if rect.is_empty() {
        return None;
    }
    let most = (rect.width / 2.0).min(rect.height / 2.0);
    let [tl, tr, br, bl] = radii.array().map(|radius| radius.min(most));
    if [tl, tr, br, bl].iter().all(|&radius| radius <= 0.0) {
        return PathBuilder::from_rect(tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)?).into();
    }
    let (x0, y0, x1, y1) = (rect.x, rect.y, rect.right(), rect.bottom());
    let mut path = PathBuilder::new();
    path.move_to(x0 + tl, y0);
    path.line_to(x1 - tr, y0);
    if tr > 0.0 {
        let k = KAPPA * tr;
        path.cubic_to(x1 - tr + k, y0, x1, y0 + tr - k, x1, y0 + tr);
    }
    path.line_to(x1, y1 - br);
    if br > 0.0 {
        let k = KAPPA * br;
        path.cubic_to(x1, y1 - br + k, x1 - br + k, y1, x1 - br, y1);
    }
    path.line_to(x0 + bl, y1);
    if bl > 0.0 {
        let k = KAPPA * bl;
        path.cubic_to(x0 + bl - k, y1, x0, y1 - bl + k, x0, y1 - bl);
    }
    path.line_to(x0, y0 + tl);
    if tl > 0.0 {
        let k = KAPPA * tl;
        path.cubic_to(x0, y0 + tl - k, x0 + tl - k, y0, x0 + tl, y0);
    }
    path.close();
    path.finish()
}

/// A border of `width` inside `rect`: the outline minus the outline shrunk by `width`, to be filled with the even-odd rule.
/// Strokes of width 1 or less are drawn as hairlines without joins, so a ring is used to get exact corners at any width.
pub fn ring_corners(rect: Rect, radii: Radii, width: f32) -> Option<Path> {
    let outer = rounded_corners(rect, radii)?;
    let inner = Rect::new(
        rect.x + width,
        rect.y + width,
        rect.width - 2.0 * width,
        rect.height - 2.0 * width,
    );
    let Some(hole) = rounded_corners(inner, radii.map(|radius| (radius - width).max(0.0))) else {
        return Some(outer);
    };
    let mut builder = PathBuilder::new();
    builder.push_path(&outer);
    builder.push_path(&hole);
    builder.finish()
}

/// The outline through `points`; `None` for fewer than two points.
pub(crate) fn polyline_path(points: &[[f32; 2]], closed: bool) -> Option<Path> {
    let (first, rest) = points.split_first()?;
    if rest.is_empty() {
        return None;
    }
    let mut builder = PathBuilder::new();
    builder.move_to(first[0], first[1]);
    for [x, y] in rest {
        builder.line_to(*x, *y);
    }
    if closed {
        builder.close();
    }
    builder.finish()
}

/// Along `angle` degrees clockwise from left to right, across the whole box: the line through the centre ends where
/// the box's farthest corners project onto it. Radial: from the centre out to the corners. Conic: around the centre
/// clockwise from `angle`. tiny-skia interpolates the colors unpremultiplied, as the GPU does.
pub fn gradient_paint(rect: Rect, stops: &[Color], (angle, shape): (f32, GradientShape)) -> Option<Paint<'static>> {
    let (cx, cy) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    let last = stops.len().saturating_sub(1).max(1) as f32;
    let stops: Vec<GradientStop> = stops
        .iter()
        .enumerate()
        .map(|(index, color)| GradientStop::new(index as f32 / last, *color))
        .collect();
    let center = Point::from_xy(cx, cy);
    let shader = match shape {
        GradientShape::Radial => {
            let reach = (rect.width * rect.width + rect.height * rect.height).sqrt() / 2.0;
            RadialGradient::new(
                center,
                0.0,
                center,
                reach,
                stops,
                SpreadMode::Pad,
                Transform::identity(),
            )?
        }
        GradientShape::Conic => SweepGradient::new(
            center,
            0.0,
            360.0,
            stops,
            SpreadMode::Pad,
            Transform::from_rotate_at(angle, cx, cy),
        )?,
        GradientShape::Linear => {
            let (sin, cos) = angle.to_radians().sin_cos();
            let reach = f32::midpoint(rect.width * cos.abs(), rect.height * sin.abs());
            LinearGradient::new(
                Point::from_xy(cx - cos * reach, cy - sin * reach),
                Point::from_xy(cx + cos * reach, cy + sin * reach),
                stops,
                SpreadMode::Pad,
                Transform::identity(),
            )?
        }
    };
    Some(Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    })
}
