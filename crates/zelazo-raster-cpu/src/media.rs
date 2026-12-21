use std::{borrow::Cow, collections::HashMap, sync::Arc};

use vello_cpu::{Pixmap, kurbo::Affine, peniko::ImageQuality};
use zelazo_ir::{MediaFit, Sampling};
use zelazo_layout::Rect;
use zelazo_scene::{Command, Radii, Rgba8Image};
use zelazo_theme::Color as ThemeColor;
use zelazo_video::{PixelFormat, VideoFrame};

use crate::{
    boxes::fill,
    canvas::Edges,
    missing::missing_asset,
    pixel::pixmap_from_bytes,
    renderer::{Pass, Surface},
};

/// Pixels a nearest-sampled picture is moved back, so that a pixel centre exactly on the edge between two texels takes
/// the later one in f32 as it does in the GPU's and the old exact arithmetic.
const TIE_NUDGE: f64 = 1.0 / 1024.0;

/// Passes a premultiplied image is kept after its last use.
const KEEP_PASSES: u64 = 8;
/// The premultiplied images kept at most, in bytes: a few report pages of a 1024x1280 window.
const MAX_KEPT_BYTES: usize = 64 << 20;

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

/// The premultiplied pixmaps of images (not of video frames, whose buffers change under one address), made once and
/// kept while they are drawn: converting a page of a million pixels for every frame of a swipe is not free.
struct Kept {
    pixmap: Arc<Pixmap>,
    used: u64,
    _image: Arc<Rgba8Image>,
}

#[derive(Default)]
pub(crate) struct Pictures {
    kept: HashMap<PictureKey, Kept>,
    bytes: usize,
    pass: u64,
}

impl Pictures {
    pub(crate) fn next_pass(&mut self) {
        self.pass += 1;
        let oldest = self.pass.saturating_sub(KEEP_PASSES);
        self.kept.retain(|_, kept| kept.used >= oldest);
        self.bytes = self.kept.values().map(|kept| pixmap_bytes(&kept.pixmap)).sum();
    }

    pub(crate) fn get(&mut self, image: &Arc<Rgba8Image>, tint: ThemeColor) -> Option<Arc<Pixmap>> {
        let key = PictureKey {
            data: (image.data.as_ptr() as usize, image.data.len()),
            size: (image.width, image.height),
            tint: [tint.r, tint.g, tint.b, tint.a],
        };
        if let Some(kept) = self.kept.get_mut(&key) {
            kept.used = self.pass;
            return Some(Arc::clone(&kept.pixmap));
        }
        let pixmap = Arc::new(picture(&Pixels::of_image(image), tint)?);
        let bytes = pixmap_bytes(&pixmap);
        if self.bytes + bytes > MAX_KEPT_BYTES {
            self.kept.clear();
            self.bytes = 0;
        }
        self.bytes += bytes;
        let kept = Kept {
            pixmap: Arc::clone(&pixmap),
            used: self.pass,
            _image: Arc::clone(image),
        };
        self.kept.insert(key, kept);
        Some(pixmap)
    }
}

fn pixmap_bytes(pixmap: &Pixmap) -> usize {
    pixmap.data_as_u8_slice().len()
}

fn picture(image: &Pixels<'_>, tint: ThemeColor) -> Option<Pixmap> {
    pixmap_from_bytes(image.width, image.height, &premultiplied(image, tint, image.opaque)?)
}

/// `tint` multiplies every pixel of the image, as the GPU renderer's instance color does.
pub(crate) fn draw_media(
    surface: &mut Surface<'_>,
    (rect, tint, fit, sampling): (Rect, ThemeColor, MediaFit, Sampling),
    image: Option<&Pixels<'_>>,
    command: &Command,
    pass: &mut Pass<'_>,
) {
    let pixmap = image.and_then(|image| picture(image, tint).map(Arc::new));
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
    draw_pixmap(surface, (rect, fit), sampling, pixmap);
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
    let place = Affine::translate((f64::from(x) + nudge, f64::from(y) + nudge))
        * Affine::scale_non_uniform(f64::from(width / source_width), f64::from(height / source_height));
    let edges = if sampling == Sampling::Linear && fit == MediaFit::Fill {
        Edges::Rounded
    } else {
        Edges::Centres
    };
    surface.canvas.draw_image_in(pixmap, place, quality, (shown, edges));
}

fn is_whole(value: f32) -> bool {
    value.fract() == 0.0
}

/// Premultiplied RGBA of `image`: borrowed when that is the image itself, which an opaque (`opaque`) untinted one is.
fn premultiplied<'a>(image: &Pixels<'a>, tint: ThemeColor, opaque: bool) -> Option<Cow<'a, [u8]>> {
    let expected = u64::from(image.width) * u64::from(image.height) * 4;
    if image.width == 0 || image.height == 0 || image.data.len() as u64 != expected {
        return None;
    }
    let untinted = [tint.r, tint.g, tint.b, tint.a] == [u8::MAX; 4];
    // Opaque pixels without a tint come out of the arithmetic below unchanged.
    if untinted && opaque {
        return Some(Cow::Borrowed(image.data));
    }
    let scale = |channel: u8, by: u8| (u32::from(channel) * u32::from(by) + 127) / 255;
    let mut data = Vec::with_capacity(image.data.len());
    for pixel in image.data.as_chunks::<4>().0 {
        let [r, g, b, a] = *pixel;
        let alpha = scale(a, tint.a);
        for (channel, by) in [(r, tint.r), (g, tint.g), (b, tint.b)] {
            data.push(((scale(channel, by) * alpha + 127) / 255) as u8);
        }
        data.push(alpha as u8);
    }
    Some(Cow::Owned(data))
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
}
