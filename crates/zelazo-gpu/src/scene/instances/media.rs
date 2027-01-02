//! The quads of images, video frames and canvases.

use zelazo_ir::{MediaFit, NineSlice, Sampling};
use zelazo_layout::Rect;
use zelazo_scene::{Command, Op, image_level, image_level_size};
use zelazo_theme::Color;

use super::{Built, Instance, KIND_FILL, PLACEHOLDER, Place, Resources, boxed, rect_array};
use crate::scene::pixels::MediaKind;

/// What the command shows and how; `None` for one that is no media.
fn shown(op: &Op) -> Option<(MediaKind, Rect, &str, Color, MediaFit, Sampling)> {
    match op {
        Op::Image {
            rect,
            source,
            fit,
            tint,
            sampling,
        } => Some((MediaKind::Image, *rect, source, *tint, *fit, *sampling)),
        Op::Video {
            rect,
            source,
            fit,
            tint,
            sampling,
        } => Some((MediaKind::Video, *rect, source, *tint, *fit, *sampling)),
        Op::Canvas { rect, source, tint } => Some((
            MediaKind::Canvas,
            *rect,
            source,
            *tint,
            MediaFit::Fill,
            Sampling::Linear,
        )),
        _ => None,
    }
}

pub(super) fn media(command: &Command, resources: &mut impl Resources, built: &mut Built, out: &mut Vec<Instance>) {
    let Some((kind, rect, source, tint, fit, sampling)) = shown(&command.op) else {
        return;
    };
    built.volatile = true;
    let boxed_size = (rect.width, rect.height);
    // An image's size does not depend on the level, so the level can follow the placed picture like the CPU's.
    let drawn = match resources.media_size(kind, source, boxed_size) {
        Some(size) if kind == MediaKind::Image => fit.drawn(rect_array(rect), size),
        _ => boxed_size,
    };
    built.texture = resources.media(kind, source, sampling, drawn);
    if built.texture.is_none() {
        if kind == MediaKind::Video && resources.video_waiting(source) {
            return;
        }
        built.missing_media = true;
        out.push(boxed(command, rect, PLACEHOLDER, [0.0, 0.0, KIND_FILL, 0.0]));
        return;
    }
    let size = resources.media_size(kind, source, boxed_size);
    let params = match (sampling, resources.shared_place(), size) {
        (Sampling::Nearest, None, Some(texels)) => Place::nearest_params(texels),
        (_, place, _) => Place::params(place),
    };
    if let (MediaFit::Sliced(slice), MediaKind::Image, Some(size)) = (fit, kind, size) {
        let texels = match sampling {
            Sampling::Linear => image_level_size(size, image_level(size, drawn)),
            Sampling::Nearest => size,
        };
        sliced(command, rect, (slice, texels, sampling), (tint, params), out);
        return;
    }
    // The quad stays within the box (its bounds), the picture placed by `fit` may stick out of it.
    let shape = size.map_or(rect, |size| {
        let [x, y, width, height] = fit.place(rect_array(rect), size);
        Rect::new(x, y, width, height)
    });
    out.push(boxed(command, shape, tint, params));
}

/// A quad for each part of a picture cut along its borders.
fn sliced(
    command: &Command,
    rect: Rect,
    (slice, texels, sampling): (NineSlice, (u32, u32), Sampling),
    (tint, params): (Color, [f32; 4]),
    out: &mut Vec<Instance>,
) {
    for piece in slice.pieces(rect_array(rect), texels, sampling == Sampling::Linear) {
        let [x, y, width, height] = piece.picture;
        out.push(Instance {
            bounds: piece.area,
            ..boxed(command, Rect::new(x, y, width, height), tint, params)
        });
    }
}
