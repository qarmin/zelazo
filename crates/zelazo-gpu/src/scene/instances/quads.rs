use zelazo_layout::Rect;
use zelazo_scene::{Command, Radii};
use zelazo_theme::Color;

use super::{Instance, KIND_FILL, UNCLIPPED, clip_array, premultiplied, rect_array, whole_pixels};

pub(crate) fn boxed(command: &Command, shape: Rect, color: Color, params: [f32; 4]) -> Instance {
    Instance {
        bounds: rect_array(whole_pixels(command.op.extent())),
        shape: rect_array(shape),
        clip: clip_array(command.clip),
        color: premultiplied(color),
        params,
        radii: [0.0; 4],
        clip_radii: command.clip_radii.array(),
    }
}

/// The round corners of a command's clip that a clip inside it (the box of a text) shares: rounded where its
/// corners lie on the command's, square elsewhere.
pub(super) fn clip_corners(inner: Rect, command: &Command) -> [f32; 4] {
    let Some(clip) = command.clip.filter(|_| !command.clip_radii.is_square()) else {
        return [0.0; 4];
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    let (left, top, right, bottom) = (
        near(inner.x, clip.x),
        near(inner.y, clip.y),
        near(inner.right(), clip.right()),
        near(inner.bottom(), clip.bottom()),
    );
    let [top_left, top_right, bottom_right, bottom_left] = command.clip_radii.array();
    let on = |at: bool, radius: f32| if at { radius } else { 0.0 };
    [
        on(left && top, top_left),
        on(right && top, top_right),
        on(right && bottom, bottom_right),
        on(left && bottom, bottom_left),
    ]
}

pub(super) fn rounded(command: &Command, shape: Rect, (color, radii): (Color, Radii), params: [f32; 4]) -> Instance {
    Instance {
        radii: radii.array(),
        ..boxed(command, shape, color, params)
    }
}

/// The quad that puts the background back where a part of the frame is painted again.
/// The background of a repainted region, written without blending: the channels as `draw` clears the target to them.
pub(crate) fn background_quad(window: Rect, color: Color) -> Instance {
    let channel = |value: u8| f32::from(value) / 255.0;
    Instance {
        bounds: rect_array(window),
        shape: rect_array(window),
        clip: UNCLIPPED,
        color: [channel(color.r), channel(color.g), channel(color.b), channel(color.a)],
        params: [0.0, 0.0, KIND_FILL, 0.0],
        radii: [0.0; 4],
        clip_radii: [0.0; 4],
    }
}
