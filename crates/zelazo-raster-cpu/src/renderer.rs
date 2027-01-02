use std::{ops::Range, sync::Arc};

use vello_cpu::{Level, Pixmap, peniko::Fill};
use zelazo_ir::{Diagnostics, MediaFit, Sampling};
use zelazo_layout::Rect;
use zelazo_scene::{Assets, Command, DisplayList, ImageLevels, Op, Radii, Scroll, video_level};
use zelazo_text::SharedText;
use zelazo_theme::Color as ThemeColor;

use crate::{
    bounds::{KeptBounds, effective_clip, pixel_aligned, reach_of},
    boxes::{draw_shadow, fill, stroke},
    canvas::Canvas,
    clip::Clip,
    frame::{Frame, RenderError},
    level::SimdLevel,
    lines::draw_line,
    media::{Pictures, Pixels, draw_media, draw_or_missing},
    outlines::Outlines,
    paths::{gradient, polyline_path, rounded_corners, srgb},
    pixel::{fill_pixmap, premultiply},
    text::Sprites,
    text_runs::TextRuns,
    turned::TurnedPictures,
    video::{VideoScaling, draw_nearest},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderStats {
    pub commands: usize,
    pub drawn: usize,
    pub skipped: usize,
    pub glyphs: usize,
    pub clip_changes: usize,
}

#[derive(Debug)]
pub struct Rendered {
    pub frame: Frame,
    pub diagnostics: Diagnostics,
    pub stats: RenderStats,
}

/// Draws display lists with `vello_cpu`, the same pixels on every machine (no system fonts).
pub struct CpuRenderer {
    pub(crate) text: SharedText,
    pub(crate) outlines: Outlines,
    pub(crate) sprites: Sprites,
    pub(crate) runs: TextRuns,
    pictures: Pictures,
    levels: ImageLevels,
    pub(crate) level: Level,
    canvas: Option<Canvas>,
    /// The canvas a backdrop draws what lies under it with, kept for the next one.
    pub(crate) spare_canvas: Option<Canvas>,
    /// The frame a backdrop draws what lies under it into, kept for the next one.
    pub(crate) spare_under: Option<Pixmap>,
    bounds: KeptBounds,
    video_scaling: VideoScaling,
    /// The last video frame scaled by nearest pixels, its buffer reused.
    scaled_video: Option<Arc<Pixmap>>,
    turned: TurnedPictures,
}

pub(crate) struct Surface<'a> {
    pub(crate) pixmap: &'a mut Pixmap,
    pub(crate) canvas: &'a mut Canvas,
    pub(crate) region: Option<Rect>,
}

impl Surface<'_> {
    pub(crate) fn size(&self) -> (u32, u32) {
        (u32::from(self.pixmap.width()), u32::from(self.pixmap.height()))
    }

    pub(crate) fn extent(&self) -> Rect {
        let (width, height) = self.size();
        Rect::new(0.0, 0.0, width as f32, height as f32)
    }

    /// Rasterizes what was drawn onto the pixmap.
    pub(crate) fn sync(&mut self) {
        self.canvas.flush(self.pixmap);
    }
}

pub(crate) struct Pass<'a> {
    pub(crate) assets: &'a dyn Assets,
    pub(crate) found: Diagnostics,
    pub(crate) stats: RenderStats,
    /// What a backdrop draws what lies under it over.
    pub(crate) background: ThemeColor,
}

impl<'a> Pass<'a> {
    fn new(assets: &'a dyn Assets, background: ThemeColor) -> Self {
        Self {
            assets,
            found: Diagnostics::default(),
            stats: RenderStats::default(),
            background,
        }
    }
}

impl CpuRenderer {
    pub fn new(text: SharedText) -> Self {
        Self {
            text: text.clone(),
            outlines: Outlines::default(),
            sprites: Sprites::default(),
            runs: TextRuns::default(),
            pictures: Pictures::default(),
            levels: ImageLevels::default(),
            level: SimdLevel::default().level(),
            canvas: None,
            spare_canvas: None,
            spare_under: None,
            bounds: KeptBounds::default(),
            video_scaling: VideoScaling::default(),
            scaled_video: None,
            turned: TurnedPictures::new(text),
        }
    }

    /// A renderer set up like this one that draws with `text` and has kept nothing yet: for other fonts.
    #[must_use]
    pub fn renewed(&self, text: SharedText) -> Self {
        Self {
            level: self.level,
            video_scaling: self.video_scaling,
            ..Self::new(text)
        }
    }

    /// The SIMD level to rasterize with; the reference one by default, which gives the same bytes on every machine.
    pub fn set_simd(&mut self, simd: SimdLevel) {
        self.level = simd.level();
        self.canvas = None;
        self.spare_canvas = None;
    }

    pub(crate) fn level(&self) -> Level {
        self.level
    }

    /// How video frames are scaled into their boxes; bilinear, the reference, by default.
    pub fn set_video_scaling(&mut self, scaling: VideoScaling) {
        self.video_scaling = scaling;
    }

    pub fn render(
        &mut self,
        list: &DisplayList,
        width: u32,
        height: u32,
        background: ThemeColor,
        assets: &dyn Assets,
    ) -> Result<Rendered, RenderError> {
        let mut frame = Frame::new(width, height)?;
        fill_pixmap(frame.pixmap_mut(), premultiply(color_bytes(background)));
        let mut pass = Pass::new(assets, background);
        self.turned.begin_frame();
        self.bounds.note(list);
        self.draw_whole(frame.pixmap_mut(), list, &mut pass, 0);
        Ok(Rendered {
            frame,
            diagnostics: pass.found,
            stats: pass.stats,
        })
    }

    /// Redraws only `regions` of an existing frame: each is cleared to the background and every command that
    /// reaches it is drawn again, so the result equals a full render as long as the regions cover all damage.
    pub fn repaint(
        &mut self,
        frame: &mut Frame,
        list: &DisplayList,
        regions: &[Rect],
        background: ThemeColor,
        assets: &dyn Assets,
    ) -> (Diagnostics, RenderStats) {
        let mut pass = Pass::new(assets, background);
        self.turned.begin_frame();
        let (width, height) = (frame.width(), frame.height());
        self.bounds.note(list);
        self.begin_pass();
        let mut canvas = self.canvas.take().unwrap_or_else(|| Canvas::new(self.level));
        for region in regions
            .iter()
            .filter_map(|region| pixel_aligned(*region, width, height))
        {
            // What an opaque fill over the whole region covers is not drawn: on a CPU bound by writing memory
            // (an i.MX6 writes about half a gigabyte a second) every layer of the region costs as much as a fill.
            let first = self.bounds.covering_fill(region);
            if first.is_none() {
                clear_region(frame.pixmap_mut(), region, background);
            }
            pass.stats.skipped += first.unwrap_or(0);
            canvas.begin_region(region, (width, height));
            let mut surface = Surface {
                pixmap: frame.pixmap_mut(),
                canvas: &mut canvas,
                region: Some(region),
            };
            self.draw_with(&mut surface, list, &mut pass, first.unwrap_or(0));
            surface.sync();
        }
        self.canvas = Some(canvas);
        (pass.found, pass.stats)
    }

    /// `repaint`, for a frame showing `previous` with the `scroll` of what moved: the pixels are not moved but the
    /// regions painted again.
    pub fn repaint_scrolled(
        &mut self,
        frame: &mut Frame,
        (_, list): (&DisplayList, &DisplayList),
        (regions, _): (&[Rect], Option<Scroll>),
        background: ThemeColor,
        assets: &dyn Assets,
    ) -> (Diagnostics, RenderStats) {
        self.repaint(frame, list, regions, background, assets)
    }

    /// Draws `list` over what `frame` already shows, nothing cleared.
    pub fn draw_over(&mut self, frame: &mut Frame, list: &DisplayList, assets: &dyn Assets) -> RenderStats {
        let mut pass = Pass::new(assets, ThemeColor::rgba(0, 0, 0, 0));
        self.turned.begin_frame();
        self.bounds.note(list);
        self.draw_whole(frame.pixmap_mut(), list, &mut pass, 0);
        pass.stats
    }

    fn draw_whole(&mut self, pixmap: &mut Pixmap, list: &DisplayList, pass: &mut Pass<'_>, first: usize) {
        self.begin_pass();
        let mut canvas = self.canvas.take().unwrap_or_else(|| Canvas::new(self.level));
        let size = (u32::from(pixmap.width()), u32::from(pixmap.height()));
        canvas.begin_surface(size);
        let mut surface = Surface {
            pixmap,
            canvas: &mut canvas,
            region: None,
        };
        self.draw_with(&mut surface, list, pass, first);
        surface.sync();
        self.canvas = Some(canvas);
    }

    fn begin_pass(&mut self) {
        self.outlines.next_pass();
        self.sprites.next_pass();
        self.runs.next_pass();
        self.pictures.next_pass();
        self.levels.next_pass();
    }

    fn draw_with(&mut self, surface: &mut Surface<'_>, list: &DisplayList, pass: &mut Pass<'_>, first: usize) {
        let bounds = std::mem::take(&mut self.bounds);
        self.draw_range(surface, (list, &bounds), pass, first..list.commands.len());
        self.bounds = bounds;
    }

    pub(crate) fn draw_range(
        &mut self,
        surface: &mut Surface<'_>,
        (list, bounds): (&DisplayList, &KeptBounds),
        pass: &mut Pass<'_>,
        range: Range<usize>,
    ) {
        let reach = surface.region.map(reach_of);
        if list.commands.get(range.clone()).is_none() {
            return;
        }
        let mut index = range.start;
        while index < range.end {
            let next = bounds.next_near(index..range.end, reach);
            pass.stats.commands += next - index;
            pass.stats.skipped += next - index;
            index = next;
            let Some(command) = list.commands.get(index).filter(|_| index < range.end) else {
                break;
            };
            pass.stats.commands += 1;
            let near = bounds.near(index, reach);
            match near.then(|| effective_clip(command, surface.region)).flatten() {
                Some(clip)
                    if command
                        .bounds()
                        .is_some_and(|bounds| clip.is_none_or(|c| c.intersect(bounds).is_some())) =>
                {
                    let round = command.clip.map(|shape| (shape, command.clip_radii));
                    set_clip(surface, (clip, round), &mut pass.stats);
                    if let Op::Backdrop { .. } = command.op {
                        self.draw_backdrop(surface, (list, bounds), pass, index);
                    } else {
                        self.draw(surface, command, pass);
                    }
                    pass.stats.drawn += 1;
                }
                _ => pass.stats.skipped += 1,
            }
            index += 1;
        }
    }

    fn draw(&mut self, surface: &mut Surface<'_>, command: &Command, pass: &mut Pass<'_>) {
        match &command.op {
            Op::Shadow { rect, radii, shadow } => draw_shadow(surface, *rect, *radii, shadow),
            Op::Fill { rect, radii, color } => fill(surface, *rect, *radii, *color),
            Op::Stroke {
                rect,
                radii,
                width,
                color,
            } => stroke(surface, (*rect, *radii, *width), *color),
            Op::Text {
                rect,
                wrap,
                text,
                typography,
                placement,
                color,
                spans,
                raster,
                decoration,
                ..
            } => self.draw_text(
                surface,
                (*rect, *wrap, *placement, *decoration),
                (text, typography, *raster),
                (*color, spans),
                pass,
            ),
            Op::Image {
                rect,
                source,
                fit,
                tint,
                sampling,
            } => {
                let image = pass.assets.image(source).map(|image| {
                    let boxed = [rect.x, rect.y, rect.width, rect.height];
                    let drawn = fit.drawn(boxed, (image.width, image.height));
                    self.levels.drawn(source, image, drawn, *sampling)
                });
                let pixmap = image.and_then(|image| self.pictures.get(&image, *tint));
                draw_or_missing(surface, (*rect, *fit, *sampling), pixmap.as_ref(), command, pass);
            }
            Op::Video {
                rect,
                source,
                fit,
                tint,
                sampling,
            } => {
                let frame = pass.assets.video_frame(source);
                if frame.is_none() && pass.assets.video_waiting(source) {
                    return;
                }
                let nearest = self.video_scaling == VideoScaling::Nearest || *sampling == Sampling::Nearest;
                if let (true, Some(frame), true) = (nearest, frame.as_deref(), tint.is_white())
                    && draw_nearest(surface, (*rect, *fit), frame, &mut self.scaled_video)
                {
                    return;
                }
                let level = match (*sampling, frame.as_deref()) {
                    (Sampling::Linear, Some(frame)) => video_level(frame, (rect.width, rect.height)),
                    _ => 0,
                };
                let leveled = frame.as_deref().and_then(|frame| frame.level_rgba8(level));
                let pixels = match (frame.as_deref(), leveled.as_deref()) {
                    (Some(frame), Some(data)) => Some(Pixels::of_video_level(frame, level, data)),
                    (frame, _) => frame.map(Pixels::of_video),
                };
                draw_media(surface, (*rect, *tint, *fit, *sampling), pixels.as_ref(), command, pass);
            }
            Op::Polyline {
                points,
                width,
                closed,
                breaks,
                cap,
                dash,
                color,
                ..
            } => draw_line(surface, (points, breaks, *closed), (*width, *cap, *dash), *color),
            // Drawn by `draw_backdrop`, which needs the commands before it.
            Op::Backdrop { .. } => {}
            Op::Gradient {
                rect,
                radii,
                stops,
                angle,
                shape,
            } => {
                if let Some(path) = rounded_corners(*rect, *radii) {
                    let paint = gradient(*rect, stops, (*angle, *shape));
                    surface.canvas.fill_path(&path, paint, Fill::NonZero);
                }
            }
            Op::Polygon { points, color, .. } => {
                if let Some(path) = polyline_path(points, true) {
                    surface.canvas.fill_path(&path, srgb(*color), Fill::NonZero);
                }
            }
            Op::Turned { rect, .. } => {
                if let Some((image, found)) = self.turned.picture(command, pass.assets) {
                    pass.found.extend(found);
                    draw_media(
                        surface,
                        (*rect, ThemeColor::white(), MediaFit::Fill, Sampling::Nearest),
                        Some(&Pixels::of_image(&image)),
                        command,
                        pass,
                    );
                }
            }
            Op::Canvas { rect, source, tint } => {
                let image = pass.assets.canvas(source);
                draw_media(
                    surface,
                    (*rect, *tint, MediaFit::Fill, Sampling::Linear),
                    image.as_deref().map(Pixels::of_image).as_ref(),
                    command,
                    pass,
                );
            }
        }
    }
}

fn color_bytes(color: ThemeColor) -> [u8; 4] {
    [color.r, color.g, color.b, color.a]
}

fn set_clip(surface: &mut Surface<'_>, (clip, round): (Option<Rect>, Option<(Rect, Radii)>), stats: &mut RenderStats) {
    if surface.canvas.set_clip(Clip::new(clip, round)) {
        stats.clip_changes += 1;
    }
}

pub(crate) fn clear_region(pixmap: &mut Pixmap, region: Rect, background: ThemeColor) {
    let (width, height) = (usize::from(pixmap.width()), usize::from(pixmap.height()));
    let color = premultiply(color_bytes(background));
    let (left, top) = (region.x.max(0.0) as usize, region.y.max(0.0) as usize);
    let (right, bottom) = (
        (region.right().max(0.0) as usize).min(width),
        (region.bottom().max(0.0) as usize).min(height),
    );
    let data = pixmap.data_as_u8_slice_mut();
    for row in top..bottom {
        if let Some(pixels) = data.get_mut((row * width + left) * 4..(row * width + right) * 4) {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                *pixel = color;
            }
        }
    }
}
