use zelazo_ir::GradientShape;
use zelazo_layout::Rect;
use zelazo_scene::{Command, Radii};
use zelazo_theme::Color;

use super::{Instance, KIND_GRADIENT, rounded};

/// Steps of a gradient's angle: sixteenths of a degree, so the angle fits next to an alpha in one exact float.
const ANGLE_STEPS: f32 = 16.0;
/// The angle step past every real angle that marks a radial gradient; past it, a conic one's start angle.
const RADIAL: f32 = 360.0 * ANGLE_STEPS;
const CONIC: f32 = RADIAL + 1.0;

/// One quad per pair of neighbouring stops, each drawing only its stretch of the line, so the stretches meet without
/// seams at any angle. The colors go unpremultiplied, as the reference interpolates them: the first as the color,
/// the second packed into whole numbers a float holds exactly (alpha with the angle in params.y, RGB in params.w),
/// the stretch and the count of stretches in the kind (params.z).
pub(super) fn gradient(
    command: &Command,
    rect: Rect,
    radii: Radii,
    stops: &[Color],
    (angle, shape): (f32, GradientShape),
    out: &mut Vec<Instance>,
) {
    let straight = |value: u8| f32::from(value) / 255.0;
    let steps = (angle.rem_euclid(360.0) * ANGLE_STEPS).round() % RADIAL;
    let angle = match shape {
        GradientShape::Linear => steps,
        GradientShape::Radial => RADIAL,
        GradientShape::Conic => CONIC + steps,
    };
    let stretches = stops.len().saturating_sub(1).clamp(1, 255);
    let pairs = stops.windows(2).take(stretches);
    let pairs: Vec<(Color, Color)> = match stops {
        [only] => vec![(*only, *only)],
        _ => pairs.filter_map(|pair| Some((*pair.first()?, *pair.last()?))).collect(),
    };
    for (index, (from, to)) in pairs.into_iter().enumerate() {
        let rgb = (u32::from(to.r) << 16) | (u32::from(to.g) << 8) | u32::from(to.b);
        let alpha_and_angle = f32::from(to.a) + 256.0 * angle;
        let kind = KIND_GRADIENT + (index * 256 + stretches) as f32;
        out.push(Instance {
            color: [straight(from.r), straight(from.g), straight(from.b), straight(from.a)],
            ..rounded(command, rect, (from, radii), [0.0, alpha_and_angle, kind, rgb as f32])
        });
    }
}
