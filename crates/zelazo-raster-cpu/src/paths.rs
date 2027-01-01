use vello_cpu::{
    color::{AlphaColor, Srgb},
    kurbo::{BezPath, Point},
    peniko::{Extend, Gradient, InterpolationAlphaSpace},
};
use zelazo_ir::GradientShape;
use zelazo_layout::Rect;
use zelazo_scene::Radii;
use zelazo_theme::Color as ThemeColor;

/// Largest distance, in pixels, an arc of a corner may stray from the circle. `vello_cpu` flattens curves to within
/// 0.25 pixels (`EXTERNAL_DEPS.md` `vello_cpu`), which leaves corners 50 levels off the circle, so corners are drawn as lines.
const CORNER_SAGITTA: f64 = 0.02;
const MIN_CORNER_SEGMENTS: usize = 3;
const MAX_CORNER_SEGMENTS: usize = 64;

pub(crate) fn srgb(color: ThemeColor) -> AlphaColor<Srgb> {
    AlphaColor::from_rgba8(color.r, color.g, color.b, color.a)
}

fn point(x: f32, y: f32) -> (f64, f64) {
    (f64::from(x), f64::from(y))
}

/// The quarter circle of `radius` around `(cx, cy)` from the angle `from` (radians, a quarter turn clockwise on
/// the y-down page) as lines whose vertices lie a little outside the circle, so the polygon has the circle's area.
fn arc_to(path: &mut BezPath, (cx, cy): (f64, f64), radius: f64, from: f64) {
    let steps = ((std::f64::consts::FRAC_PI_2 / (2.0 * (1.0 - CORNER_SAGITTA / radius).clamp(-1.0, 1.0).acos())).ceil()
        as usize)
        .clamp(MIN_CORNER_SEGMENTS, MAX_CORNER_SEGMENTS);
    let step = std::f64::consts::FRAC_PI_2 / steps as f64;
    let reach = 2.0 * radius / (1.0 + (step / 2.0).cos());
    for index in 0..=steps {
        let angle = from + step * index as f64;
        let (sin, cos) = angle.sin_cos();
        let (x, y) = (cx + cos * reach, cy + sin * reach);
        if index == 0 || index == steps {
            path.line_to((cx + cos * radius, cy + sin * radius));
        } else {
            path.line_to((x, y));
        }
    }
}

/// The quarter disc of `radius` around `center` starting at the angle `from`, with the arc `rounded_corners` draws.
pub(crate) fn corner_pie((cx, cy): (f32, f32), radius: f32, from: f64) -> BezPath {
    let center = point(cx, cy);
    let mut path = BezPath::new();
    path.move_to(center);
    arc_to(&mut path, center, f64::from(radius), from);
    path.close_path();
    path
}

/// A rectangle with each corner rounded by its radius, none beyond half the shorter side.
pub(crate) fn rounded_corners(rect: Rect, radii: Radii) -> Option<BezPath> {
    if rect.is_empty() {
        return None;
    }
    let most = (rect.width / 2.0).min(rect.height / 2.0);
    let [tl, tr, br, bl] = radii.array().map(|radius| f64::from(radius.min(most)));
    let (x0, y0, x1, y1) = (
        f64::from(rect.x),
        f64::from(rect.y),
        f64::from(rect.right()),
        f64::from(rect.bottom()),
    );
    let quarter = std::f64::consts::FRAC_PI_2;
    let mut path = BezPath::new();
    path.move_to((x0 + tl, y0));
    path.line_to((x1 - tr, y0));
    if tr > 0.0 {
        arc_to(&mut path, (x1 - tr, y0 + tr), tr, -quarter);
    }
    path.line_to((x1, y1 - br));
    if br > 0.0 {
        arc_to(&mut path, (x1 - br, y1 - br), br, 0.0);
    }
    path.line_to((x0 + bl, y1));
    if bl > 0.0 {
        arc_to(&mut path, (x0 + bl, y1 - bl), bl, quarter);
    }
    path.line_to((x0, y0 + tl));
    if tl > 0.0 {
        arc_to(&mut path, (x0 + tl, y0 + tl), tl, 2.0 * quarter);
    }
    path.close_path();
    Some(path)
}

/// A border of `width` inside `rect`: the outline minus the outline shrunk by `width`, to be filled with the even-odd rule.
pub(crate) fn ring_corners(rect: Rect, radii: Radii, width: f32) -> Option<BezPath> {
    let mut outer = rounded_corners(rect, radii)?;
    let inner = Rect::new(
        rect.x + width,
        rect.y + width,
        rect.width - 2.0 * width,
        rect.height - 2.0 * width,
    );
    if let Some(hole) = rounded_corners(inner, radii.map(|radius| (radius - width).max(0.0))) {
        outer.extend(hole);
    }
    Some(outer)
}

/// The outline through `points`; `None` for fewer than two points.
pub(crate) fn polyline_path(points: &[[f32; 2]], closed: bool) -> Option<BezPath> {
    let (first, rest) = points.split_first()?;
    if rest.is_empty() {
        return None;
    }
    let mut path = BezPath::new();
    path.move_to(point(first[0], first[1]));
    for [x, y] in rest {
        path.line_to(point(*x, *y));
    }
    if closed {
        path.close_path();
    }
    Some(path)
}

/// Along `angle` degrees clockwise from left to right, across the whole box: the line through the centre ends where
/// the box's farthest corners project onto it. Radial: from the centre out to the corners. Conic: around the centre
/// clockwise from `angle`. The colors are interpolated unpremultiplied, as the GPU does.
pub(crate) fn gradient(rect: Rect, stops: &[ThemeColor], (angle, shape): (f32, GradientShape)) -> Gradient {
    let (cx, cy) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    let last = stops.len().saturating_sub(1).max(1) as f32;
    let colors: Vec<(f32, AlphaColor<Srgb>)> = stops
        .iter()
        .enumerate()
        .map(|(index, color)| (index as f32 / last, srgb(*color)))
        .collect();
    let center = Point::new(f64::from(cx), f64::from(cy));
    let gradient = match shape {
        GradientShape::Radial => Gradient::new_radial(center, rect.width.hypot(rect.height) / 2.0),
        GradientShape::Conic => {
            let start = angle.to_radians();
            Gradient::new_sweep(center, start, start + std::f32::consts::TAU).with_extend(Extend::Repeat)
        }
        GradientShape::Linear => {
            let (sin, cos) = angle.to_radians().sin_cos();
            let reach = f32::midpoint(rect.width * cos.abs(), rect.height * sin.abs());
            Gradient::new_linear(
                point(cx - cos * reach, cy - sin * reach),
                point(cx + cos * reach, cy + sin * reach),
            )
        }
    };
    let mut gradient = gradient.with_stops(colors.as_slice());
    gradient.interpolation_alpha_space = InterpolationAlphaSpace::Unpremultiplied;
    gradient
}
