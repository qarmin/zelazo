use std::borrow::Cow;
use std::collections::HashMap;

use tiny_skia::{BlendMode, FilterQuality, Paint, Pixmap, PixmapPaint, PixmapRef, Transform};
use zelazo_ir::{MediaFit, Sampling};
use zelazo_layout::Rect;
use zelazo_scene::{Command, Radii, Rgba8Image};
use zelazo_theme::Color as ThemeColor;
use zelazo_video::{PixelFormat, VideoFrame};

use crate::bilinear::{Edges, fill_bilinear};
use crate::boxes::fill;
use crate::coverage::CoverageCache;
use crate::missing::missing_asset;
use crate::nearest::fill_nearest;
use crate::renderer::{Pass, Surface};

/// Passes an image resampled to another size is kept after its last use.
const KEEP_PASSES: u64 = 8;
/// The resampled images kept at most, in bytes: a few report pages of a 1024x1280 window.
const MAX_SCALED_BYTES: usize = 32 << 20;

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
struct ScaledKey {
    source: String,
    /// Where the pixels live and how many, so an image replaced under the same name is resampled again.
    data: (usize, usize),
    tint: [u8; 4],
    size: (u32, u32),
}

/// Opaque images drawn at another size than their own (a report page in a preview), resampled once and then
/// copied: sampling a page of a million pixels again for every frame of a swipe took over a second on a Cortex-A9.
#[derive(Default)]
pub(crate) struct ScaledImages {
    kept: HashMap<ScaledKey, (Pixmap, u64)>,
    bytes: usize,
    /// Whether the pixels at an address, of a length, are all opaque: a page is not scanned again every frame.
    opacity: HashMap<(usize, usize), (bool, u64)>,
    pass: u64,
}

impl ScaledImages {
    pub(crate) fn next_pass(&mut self) {
        self.pass += 1;
        let oldest = self.pass.saturating_sub(KEEP_PASSES);
        self.kept.retain(|_, (_, used)| *used >= oldest);
        self.opacity.retain(|_, (_, used)| *used >= oldest);
        self.bytes = self.kept.values().map(|(pixmap, _)| pixmap.data().len()).sum();
    }

    fn is_opaque(&mut self, data: &[u8]) -> bool {
        let pass = self.pass;
        let (opaque, used) = self
            .opacity
            .entry((data.as_ptr() as usize, data.len()))
            .or_insert_with(|| (is_opaque(data), pass));
        *used = pass;
        *opaque
    }

    /// `pixmap` sampled at `size` as drawing it scaled samples it.
    fn get(&mut self, key: &ScaledKey, pixmap: PixmapRef<'_>) -> Option<PixmapRef<'_>> {
        let (width, height) = key.size;
        let bytes = width as usize * height as usize * 4;
        if !self.kept.contains_key(key) {
            if self.bytes + bytes > MAX_SCALED_BYTES {
                self.kept.clear();
                self.bytes = 0;
            }
            let mut scaled = Pixmap::new(width, height)?;
            let transform = Transform::from_scale(
                width as f32 / pixmap.width() as f32,
                height as f32 / pixmap.height() as f32,
            );
            scaled.draw_pixmap(0, 0, pixmap, &bilinear(), transform, None);
            self.bytes += bytes;
            self.kept.insert(key.clone(), (scaled, self.pass));
        }
        let (scaled, used) = self.kept.get_mut(key)?;
        *used = self.pass;
        Some(scaled.as_ref())
    }
}

fn bilinear() -> PixmapPaint {
    PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    }
}

/// `tint` multiplies every pixel of the image, as the GPU renderer's instance color does. `scaled` keeps an image
/// drawn at another size, named by its source.
pub(crate) fn draw_media(
    surface: &mut Surface<'_>,
    (rect, tint, fit, sampling): (Rect, ThemeColor, MediaFit, Sampling),
    image: Option<&Pixels<'_>>,
    (command, scaled): (&Command, Option<(&mut ScaledImages, &str)>),
    pass: &mut Pass<'_>,
) {
    let (mut scaled, source) = match scaled {
        Some((scaled, source)) => (Some(scaled), source),
        None => (None, ""),
    };
    let opaque_source = image.is_some_and(|image| {
        image.opaque
            || scaled
                .as_deref_mut()
                .map_or_else(|| is_opaque(image.data), |scaled| scaled.is_opaque(image.data))
    });
    let premultiplied = image.and_then(|image| Some((image, premultiplied(image, tint, opaque_source)?)));
    let pixmap = premultiplied
        .as_ref()
        .and_then(|(image, data)| PixmapRef::from_bytes(data, image.width, image.height));
    let Some(pixmap) = pixmap else {
        pass.found.push(missing_asset(command));
        fill(
            surface,
            &mut CoverageCache::default(),
            rect,
            Radii::ZERO,
            ThemeColor::rgba(255, 0, 255, 90),
        );
        return;
    };
    let [x, y, width, height] = fit.place(
        [rect.x, rect.y, rect.width, rect.height],
        (pixmap.width(), pixmap.height()),
    );
    let Some(shown) = rect.intersect(Rect::new(x, y, width, height)) else {
        return;
    };
    let opaque = opaque_source && tint.a == u8::MAX;
    if opaque && [x, y, width, height].into_iter().all(is_whole) {
        let size = (width as u32, height as u32);
        let resampled = match scaled {
            Some(scaled) if size != (pixmap.width(), pixmap.height()) && sampling == Sampling::Linear => {
                let data = premultiplied
                    .as_ref()
                    .map_or((0, 0), |(image, _)| (image.data.as_ptr() as usize, image.data.len()));
                let key = ScaledKey {
                    source: source.to_owned(),
                    data,
                    tint: [tint.r, tint.g, tint.b, tint.a],
                    size,
                };
                scaled.get(&key, pixmap)
            }
            _ => Some(pixmap).filter(|pixmap| size == (pixmap.width(), pixmap.height())),
        };
        if let Some(whole) = resampled {
            return draw_whole_pixels(surface, shown, (x, y), whole);
        }
    }
    if sampling == Sampling::Nearest {
        fill_nearest(surface, (shown, [x, y, width, height]), pixmap, opaque);
        return;
    }
    // A stretched picture keeps the pixels tiny-skia's path fill gives its box.
    let edges = if fit == MediaFit::Fill {
        Edges::Rounded
    } else {
        Edges::Centres
    };
    fill_bilinear(surface, (shown, [x, y, width, height], edges), pixmap, opaque);
}

/// An opaque picture drawn without a clip mask replaces what is under it: no blending, about a fifth of drawing a
/// scaled video. With a mask tiny-skia clears the pixels the mask leaves out (`EXTERNAL_DEPS.md` TS-12).
pub(crate) fn replacing(opaque: bool, mask: Option<&tiny_skia::Mask>) -> BlendMode {
    if opaque && mask.is_none() {
        BlendMode::Source
    } else {
        BlendMode::SourceOver
    }
}

fn is_whole(value: f32) -> bool {
    value.fract() == 0.0
}

fn is_opaque(premultiplied: &[u8]) -> bool {
    premultiplied.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == u8::MAX)
}

/// `shown` filled from the opaque `pixmap`, each pixel the texel under it through `transform`.
fn fill_with(surface: &mut Surface<'_>, shown: Rect, pixmap: PixmapRef<'_>, transform: Transform) {
    // The pixels whose centres are inside, as a GPU rasterizes the quad; tiny-skia's own rounding floors (TS-11).
    let centred = |edge: f32| (edge - 0.5).ceil();
    let (left, top) = (centred(shown.x), centred(shown.y));
    let (right, bottom) = (centred(shown.right()), centred(shown.bottom()));
    let Some(area) = tiny_skia::Rect::from_ltrb(left, top, right, bottom) else {
        return;
    };
    let mask = surface.clip.mask_for(shown);
    let paint = Paint {
        shader: tiny_skia::Pattern::new(
            pixmap,
            tiny_skia::SpreadMode::Pad,
            FilterQuality::Nearest,
            1.0,
            transform,
        ),
        blend_mode: replacing(true, mask),
        anti_alias: false,
        ..Paint::default()
    };
    surface.pixmap.fill_rect(area, &paint, Transform::identity(), mask);
}

/// The opaque `pixmap` at its own size with its top left corner at `origin`, a whole pixel, cut to `shown`: copied
/// row by row where no mask cuts it, else filled from it without sampling between pixels. Both are what bilinear
/// sampling on pixel centres gives.
pub(crate) fn draw_whole_pixels(surface: &mut Surface<'_>, shown: Rect, origin: (f32, f32), pixmap: PixmapRef<'_>) {
    if !copy_whole_pixels(surface, shown, origin, pixmap) {
        let transform = Transform::from_translate(origin.0, origin.1);
        fill_with(surface, shown, pixmap, transform);
    }
}

/// Says whether it copied: `shown` must lie on whole pixels inside the surface, and the clip must not cut it
/// through a pixel.
fn copy_whole_pixels(surface: &mut Surface<'_>, shown: Rect, origin: (f32, f32), pixmap: PixmapRef<'_>) -> bool {
    let edges = [shown.x, shown.y, shown.right(), shown.bottom(), origin.0, origin.1];
    if !edges.into_iter().all(is_whole) {
        return false;
    }
    let Some(shown) = surface.clip.cut_to_whole_pixels(shown) else {
        return false;
    };
    let (target_width, target_height) = (surface.pixmap.width() as usize, surface.pixmap.height() as usize);
    // A picture sliding in from beyond the left or top edge starts outside the surface.
    let Some(shown) = shown.intersect(Rect::new(0.0, 0.0, target_width as f32, target_height as f32)) else {
        return true;
    };
    let [left, top, right, bottom] = [shown.x, shown.y, shown.right(), shown.bottom()].map(|edge| edge as usize);
    let (from_x, from_y) = ((shown.x - origin.0) as usize, (shown.y - origin.1) as usize);
    let source_width = pixmap.width() as usize;
    if right > target_width
        || bottom > target_height
        || from_x + (right - left) > source_width
        || from_y + (bottom - top) > pixmap.height() as usize
    {
        return false;
    }
    let (source, target) = (pixmap.data(), surface.pixmap.data_mut());
    let length = (right - left) * 4;
    for row in 0..bottom - top {
        let from = ((from_y + row) * source_width + from_x) * 4;
        let to = ((top + row) * target_width + left) * 4;
        if let (Some(source), Some(target)) = (source.get(from..from + length), target.get_mut(to..to + length)) {
            target.copy_from_slice(source);
        }
    }
    true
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
