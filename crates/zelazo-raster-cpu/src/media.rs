use std::{ops::Range, sync::Arc};

use vello_cpu::{Pixmap, kurbo::Affine, peniko::ImageQuality};
use zelazo_ir::{MediaFit, NineSlice, Sampling};
use zelazo_layout::Rect;
use zelazo_scene::{Command, Op, Radii, Rgba8Image};
use zelazo_theme::Color as ThemeColor;
use zelazo_video::{PixelFormat, VideoFrame};

use crate::{
    boxes::fill,
    canvas::{Edges, tiles_around},
    missing::missing_asset,
    pixel::new_pixmap,
    recent::{Limits, Recent},
    renderer::{Pass, Surface},
};

/// Pixels a nearest-sampled picture is moved back, so that a pixel centre exactly on the edge between two texels takes
/// the later one in f32 as it does in the GPU's and the old exact arithmetic.
const TIE_NUDGE: f64 = 1.0 / 1024.0;

/// Premultiplied images, a few report pages of a 1024x1280 window.
const LIMITS: Limits = Limits {
    passes: Some(8),
    bytes: 64 << 20,
};

/// Straight-alpha RGBA of an image, a canvas or a video frame converted from YUV.
pub(crate) struct Pixels<'a> {
    width: u32,
    height: u32,
    data: &'a [u8],
    opaque: bool,
}

impl<'a> Pixels<'a> {
    pub(crate) fn of_image(image: &'a Rgba8Image) -> Self {
        Self {
            width: image.width,
            height: image.height,
            data: &image.data,
            opaque: false,
        }
    }

    /// Level `level` of `frame`, its pixels `level_rgba8` gave.
    pub(crate) fn of_video_level(frame: &VideoFrame, level: u32, data: &'a [u8]) -> Self {
        let (width, height) = frame.orientation().displayed(frame.level_size(level));
        Self {
            width,
            height,
            data,
            opaque: true,
        }
    }

    pub(crate) fn of_video(frame: &'a VideoFrame) -> Self {
        let (width, height) = frame.displayed_size();
        Self {
            width,
            height,
            data: frame.rgba8(),
            opaque: frame.format() != PixelFormat::Rgba8,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct PictureKey {
    /// Where the pixels live and how many, so an image replaced under the same name is converted again. The entry
    /// holds the image, so no other image can be allocated at this address while it is kept.
    data: (usize, usize),
    size: (u32, u32),
    tint: [u8; 4],
}

/// A premultiplied pixmap and the image it was made of.
struct Kept {
    pixmap: Arc<Pixmap>,
    _image: Arc<Rgba8Image>,
}

/// The premultiplied pixmaps of images (not of video frames, whose buffers change under one address), made once and
/// kept while they are drawn: converting a page of a million pixels for every frame of a swipe is not free.
pub(crate) struct Pictures(Recent<PictureKey, Kept>);

impl Default for Pictures {
    fn default() -> Self {
        Self(Recent::new(LIMITS))
    }
}

impl Pictures {
    pub(crate) fn next_pass(&mut self) {
        self.0.next_pass();
    }

    pub(crate) fn get(&mut self, image: &Arc<Rgba8Image>, tint: ThemeColor) -> Option<Arc<Pixmap>> {
        let key = PictureKey {
            data: (image.data.as_ptr() as usize, image.data.len()),
            size: (image.width, image.height),
            tint: [tint.r, tint.g, tint.b, tint.a],
        };
        if let Some(kept) = self.0.get(&key) {
            return Some(Arc::clone(&kept.pixmap));
        }
        let pixmap = Arc::new(picture(&Pixels::of_image(image), tint, None)?);
        let kept = Kept {
            pixmap: Arc::clone(&pixmap),
            _image: Arc::clone(image),
        };
        self.0.insert(key, kept, pixmap_bytes(&pixmap));
        Some(pixmap)
    }
}

pub(crate) fn pixmap_bytes(pixmap: &Pixmap) -> usize {
    pixmap.data_as_u8_slice().len()
}

/// `tint` multiplies every pixel of the image, as the GPU renderer's instance color does.
pub(crate) fn draw_media(
    surface: &mut Surface<'_>,
    (rect, tint, fit, sampling): (Rect, ThemeColor, MediaFit, Sampling),
    image: Option<&Pixels<'_>>,
    command: &Command,
    pass: &mut Pass<'_>,
) {
    let pixmap = image.and_then(|image| {
        let part = shown_part(surface, (rect, fit), (image.width, image.height));
        picture(image, tint, part).map(Arc::new)
    });
    draw_or_missing(surface, (rect, fit, sampling), pixmap.as_ref(), command, pass);
}

/// `pixmap` placed in `rect`, or the missing picture's mark where there is none.
pub(crate) fn draw_or_missing(
    surface: &mut Surface<'_>,
    (rect, fit, sampling): (Rect, MediaFit, Sampling),
    pixmap: Option<&Arc<Pixmap>>,
    command: &Command,
    pass: &mut Pass<'_>,
) {
    let Some(pixmap) = pixmap else {
        pass.found.push(missing_asset(command));
        fill(surface, rect, Radii::ZERO, ThemeColor::rgba(255, 0, 255, 90));
        return;
    };
    match fit {
        MediaFit::Sliced(slice) if matches!(command.op, Op::Image { .. }) => {
            draw_sliced(surface, rect, slice, sampling, pixmap);
        }
        _ => draw_pixmap(surface, (rect, fit), sampling, pixmap),
    }
}

fn draw_sliced(surface: &mut Surface<'_>, rect: Rect, slice: NineSlice, sampling: Sampling, pixmap: &Arc<Pixmap>) {
    let texels = (u32::from(pixmap.width()), u32::from(pixmap.height()));
    let boxed = [rect.x, rect.y, rect.width, rect.height];
    for piece in slice.pieces(boxed, texels, sampling == Sampling::Linear) {
        let [x, y, width, height] = piece.area;
        let area = Rect::new(x, y, width, height);
        draw_placed(surface, (area, MediaFit::Fill), piece.picture, sampling, pixmap);
    }
}

/// `pixmap` placed in `rect` as `fit` says, sampled as `sampling` says.
pub(crate) fn draw_pixmap(
    surface: &mut Surface<'_>,
    (rect, fit): (Rect, MediaFit),
    sampling: Sampling,
    pixmap: &Arc<Pixmap>,
) {
    let size = (u32::from(pixmap.width()), u32::from(pixmap.height()));
    let place = fit.place([rect.x, rect.y, rect.width, rect.height], size);
    draw_placed(surface, (rect, fit), place, sampling, pixmap);
}

/// `pixmap` drawn into `[x, y, width, height]`, the part of it inside `rect` only.
pub(crate) fn draw_placed(
    surface: &mut Surface<'_>,
    (rect, fit): (Rect, MediaFit),
    [x, y, width, height]: [f32; 4],
    sampling: Sampling,
    pixmap: &Arc<Pixmap>,
) {
    let (source_width, source_height) = (f32::from(pixmap.width()), f32::from(pixmap.height()));
    let placed = Rect::new(x, y, width, height);
    let Some(shown) = rect.intersect(placed) else {
        return;
    };
    let whole = [x, y, width, height].into_iter().all(is_whole);
    let unscaled = (width, height) == (source_width, source_height);
    let quality = if sampling == Sampling::Nearest || (whole && unscaled) {
        ImageQuality::Low
    } else {
        ImageQuality::Medium
    };
    let nudge = if quality == ImageQuality::Low { -TIE_NUDGE } else { 0.0 };
    let (surface_width, surface_height) = (f32::from(surface.pixmap.width()), f32::from(surface.pixmap.height()));
    let across = Axis::exact(
        (f64::from(x) + nudge, width),
        source_width,
        (shown.x, shown.right()),
        surface_width,
    );
    let down = Axis::exact(
        (f64::from(y) + nudge, height),
        source_height,
        (shown.y, shown.bottom()),
        surface_height,
    );
    let place = Affine::translate((across.start, down.start)) * Affine::scale_non_uniform(across.scale, down.scale);
    let edges = if sampling == Sampling::Linear && fit == MediaFit::Fill {
        Edges::Rounded
    } else {
        Edges::Centres
    };
    surface.canvas.draw_image_in(pixmap, place, quality, (shown, edges));
}

/// Where a picture lies along one axis of the target.
struct Axis {
    start: f64,
    scale: f64,
}

impl Axis {
    /// The place of `source` texels in `start` and `length`, moved by less than the error `f32` has there anyway, so
    /// that the texel position under every pixel centre is an exact `f32`: `vello_cpu` adds the step from pixel to
    /// pixel in `f32` from where a run starts, and a run starts elsewhere when a region is repainted or something
    /// opaque lies over a part of the picture (`EXTERNAL_DEPS.md` `vello_cpu`).
    fn exact((start, length): (f64, f32), source: f32, shown: (f32, f32), surface: f32) -> Self {
        let step = f64::from(source) / f64::from(length);
        let seen = (f64::from(shown.0.max(0.0)), f64::from(shown.1.min(surface)));
        // The farthest texel in view, with half a texel and the rounding of the step.
        let farthest = ((seen.0 - start) * step).abs().max(((seen.1 - start) * step).abs()) + 2.0;
        let grid = (farthest.log2().ceil() - f64::from(f32::MANTISSA_DIGITS)).exp2();
        let exact_step = (step / grid).round() * grid;
        if exact_step <= 0.0 {
            return Self {
                start,
                scale: step.recip(),
            };
        }
        // The rounding of the step grows with the distance from here, so it is the middle of what is seen.
        let middle = f64::midpoint(seen.0, seen.1).floor() + 0.5;
        let texel = ((middle - start) * step / grid).round() * grid;
        Self {
            start: middle - texel / exact_step,
            scale: exact_step.recip(),
        }
    }
}

fn is_whole(value: f32) -> bool {
    value.fract() == 0.0
}

/// Columns and rows of a picture.
type Part = (Range<usize>, Range<usize>);

/// The pixels of a picture of `size` that show within the region repainted and the clip, with what sampling reads
/// beside them; `None` for all of them.
fn shown_part(surface: &Surface<'_>, (rect, fit): (Rect, MediaFit), size: (u32, u32)) -> Option<Part> {
    /// Pixels of the picture beside those shown: bilinear sampling reads one, rounding may miss by another.
    const BESIDE: f32 = 2.0;
    let seen = match (
        surface.region.map(tiles_around),
        surface.canvas.clip().rect().map(tiles_around),
    ) {
        (Some(region), Some(clip)) => region.intersect(clip).unwrap_or_default(),
        (region, clip) => region.or(clip)?,
    };
    let [x, y, width, height] = fit.place([rect.x, rect.y, rect.width, rect.height], size);
    let along = |(start, length): (f32, f32), count: u32, (from, to): (f32, f32)| {
        let texel = |at: f32| (at - start) * count as f32 / length;
        // A cast takes what is below zero and no number to zero.
        let first = (texel(from) - BESIDE).floor() as usize;
        let end = (texel(to) + BESIDE).ceil() as usize;
        first.min(count as usize)..end.min(count as usize)
    };
    Some((
        along((x, width), size.0, (seen.x, seen.right())),
        along((y, height), size.1, (seen.y, seen.bottom())),
    ))
}

/// The pixels of `image` premultiplied and multiplied by `tint`, only those of `part` when there is one: a caret over a
/// video or a chart does not convert all of it.
fn picture(image: &Pixels<'_>, tint: ThemeColor, part: Option<Part>) -> Option<Pixmap> {
    let (width, height) = (image.width as usize, image.height as usize);
    let mut pixmap = new_pixmap(image.width, image.height)?;
    if image.data.len() != pixmap.data_as_u8_slice().len() {
        return None;
    }
    let (columns, rows) = part.unwrap_or((0..width, 0..height));
    // Opaque pixels without a tint come out of the arithmetic below unchanged.
    let copied = image.opaque && tint == ThemeColor::white();
    let scale = |channel: u8, by: u8| (u32::from(channel) * u32::from(by) + 127) / 255;
    let mut least_alpha = u8::MAX;
    for row in rows {
        let bytes = (row * width + columns.start) * 4..(row * width + columns.end) * 4;
        let (Some(source), Some(target)) = (
            image.data.get(bytes.clone()),
            pixmap.data_as_u8_slice_mut().get_mut(bytes),
        ) else {
            continue;
        };
        if copied {
            target.copy_from_slice(source);
            continue;
        }
        for (target, [r, g, b, a]) in target.as_chunks_mut::<4>().0.iter_mut().zip(source.as_chunks::<4>().0) {
            let alpha = scale(*a, tint.a);
            let channel = |channel: u8, by: u8| ((scale(channel, by) * alpha + 127) / 255) as u8;
            *target = [
                channel(*r, tint.r),
                channel(*g, tint.g),
                channel(*b, tint.b),
                alpha as u8,
            ];
            least_alpha = least_alpha.min(alpha as u8);
        }
    }
    pixmap.set_may_have_transparency(least_alpha < u8::MAX);
    Some(pixmap)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(rgba: [u8; 4]) -> Arc<Rgba8Image> {
        const SIDE: u32 = 18;
        let data = rgba.repeat((SIDE * SIDE) as usize);
        Arc::new(Rgba8Image {
            width: SIDE,
            height: SIDE,
            data,
        })
    }

    #[test]
    fn an_image_allocated_where_a_dropped_one_was_is_not_taken_for_it() {
        let mut pictures = Pictures::default();
        let tint = ThemeColor::white();
        for _ in 0..32 {
            let red = solid([255, 0, 0, 255]);
            pictures.get(&red, tint).unwrap();
            drop(red);
            let green = solid([0, 255, 0, 255]);
            let drawn = pictures.get(&green, tint).unwrap();
            assert_eq!(&drawn.data_as_u8_slice()[..4], &[0, 255, 0, 255]);
        }
    }

    #[test]
    fn a_picture_enlarged_many_times_stays_where_it_belongs() {
        for (source, zoom) in [(4000.0_f32, 10.0_f32), (8000.0, 20.0), (20_000.0, 20.0)] {
            let length = source * zoom;
            let axis = Axis::exact((0.0, length), source, (0.0, length), 1000.0);
            for texel in [0.0, f64::from(1000.0 / zoom)] {
                let (drawn, meant) = (axis.start + texel * axis.scale, texel * f64::from(zoom));
                assert!((drawn - meant).abs() < 0.05, "{source} at {zoom}: {drawn} for {meant}");
            }
        }
    }
}
