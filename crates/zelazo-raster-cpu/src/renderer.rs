use std::ops::Range;

use tiny_skia::{BlendMode, Color, FillRule, Mask, Paint, Pixmap, Transform};
use zelazo_ir::{Diagnostics, MediaFit, Sampling, TextDecoration, TextPlacement};
use zelazo_layout::Rect;
use zelazo_scene::{Assets, Command, DisplayList, ImageLevels, Op, Radii, SpanColor, glyph_color, video_level};
use zelazo_text::{SharedText, decoration_bars, glyph_origin};
use zelazo_theme::{Color as ThemeColor, TextRaster, Typography};

use crate::bounds::{KeptBounds, effective_clip, pixel_aligned, reach_of};
use crate::boxes::{draw_shadow, fill, stroke};
use crate::clip::Clip;
use crate::coverage::{CoverageCache, GlyphKey, RingKey, ShapeKey, moves_exactly};
use crate::frame::{Frame, RenderError};
use crate::lines::draw_line;
use crate::media::{Pixels, ScaledImages, draw_media};
use crate::outlines::Outlines;
use crate::shapes::{gradient_paint, polyline_path, rounded_corners};
use crate::turned::TurnedPictures;
use crate::video::{VideoScaling, draw_nearest};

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

/// Draws display lists with tiny-skia, one pixel at a time the same way on every machine (no SIMD, no system fonts).
pub struct CpuRenderer {
    pub(crate) text: SharedText,
    pub(crate) outlines: Outlines,
    coverage: CoverageCache<GlyphKey>,
    shapes: CoverageCache<ShapeKey>,
    rings: CoverageCache<RingKey>,
    scaled: ScaledImages,
    levels: ImageLevels,
    /// The frame a backdrop draws what lies under it into, kept for the next one.
    pub(crate) spare_under: Option<Pixmap>,
    spare_mask: Option<Mask>,
    bounds: KeptBounds,
    video_scaling: VideoScaling,
    /// The last video frame scaled by nearest pixels, its buffer reused.
    scaled_video: Option<Pixmap>,
    turned: TurnedPictures,
}

pub(crate) struct Surface<'a> {
    pub(crate) pixmap: &'a mut Pixmap,
    pub(crate) clip: Clip,
    pub(crate) region: Option<Rect>,
}

pub(crate) struct Pass<'a> {
    pub(crate) assets: &'a dyn Assets,
    pub(crate) found: Diagnostics,
    stats: RenderStats,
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
            coverage: CoverageCache::default(),
            shapes: CoverageCache::default(),
            rings: CoverageCache::even_odd(),
            scaled: ScaledImages::default(),
            levels: ImageLevels::default(),
            spare_under: None,
            spare_mask: None,
            bounds: KeptBounds::default(),
            video_scaling: VideoScaling::default(),
            scaled_video: None,
            turned: TurnedPictures::new(text),
        }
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
        frame.pixmap_mut().fill(skia_color(background));
        let mut pass = Pass::new(assets, background);
        self.turned.begin_frame();
        let mut surface = Surface {
            pixmap: frame.pixmap_mut(),
            clip: Clip::reusing(self.spare_mask.take()),
            region: None,
        };
        self.bounds.note(list);
        self.draw_all(&mut surface, list, &mut pass, 0);
        self.spare_mask = surface.clip.into_spare();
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
            let mut surface = Surface {
                pixmap: frame.pixmap_mut(),
                clip: Clip::reusing(self.spare_mask.take()),
                region: Some(region),
            };
            self.draw_all(&mut surface, list, &mut pass, first.unwrap_or(0));
            self.spare_mask = surface.clip.into_spare();
        }
        (pass.found, pass.stats)
    }

    /// Draws `list` over what `frame` already shows, nothing cleared.
    pub fn draw_over(&mut self, frame: &mut Frame, list: &DisplayList, assets: &dyn Assets) -> RenderStats {
        let mut pass = Pass::new(assets, ThemeColor::rgba(0, 0, 0, 0));
        self.turned.begin_frame();
        let mut surface = Surface {
            pixmap: frame.pixmap_mut(),
            clip: Clip::reusing(self.spare_mask.take()),
            region: None,
        };
        self.bounds.note(list);
        self.draw_all(&mut surface, list, &mut pass, 0);
        self.spare_mask = surface.clip.into_spare();
        pass.stats
    }

    /// Draws the commands of `list` from the one at `first` on.
    fn draw_all(&mut self, surface: &mut Surface<'_>, list: &DisplayList, pass: &mut Pass<'_>, first: usize) {
        self.coverage.next_pass();
        self.shapes.next_pass();
        self.rings.next_pass();
        self.scaled.next_pass();
        self.levels.next_pass();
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
        let reach = reach_of(surface.region);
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
            Op::Fill { rect, radii, color } => fill(surface, &mut self.shapes, *rect, *radii, *color),
            Op::Stroke {
                rect,
                radii,
                width,
                color,
            } => stroke(surface, &mut self.rings, (*rect, *radii, *width), *color),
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
                tint,
                sampling,
            } => {
                let drawn = (rect.width, rect.height);
                let image = (pass.assets.image(source)).map(|image| self.levels.drawn(source, image, drawn, *sampling));
                draw_media(
                    surface,
                    (*rect, *tint, MediaFit::Fill, *sampling),
                    image.as_deref().map(Pixels::of_image).as_ref(),
                    (command, Some((&mut self.scaled, source.as_str()))),
                    pass,
                );
            }
            Op::Video {
                rect,
                source,
                fit,
                tint,
            } => {
                let frame = pass.assets.video_frame(source);
                if frame.is_none() && pass.assets.video_waiting(source) {
                    return;
                }
                if let (VideoScaling::Nearest, Some(frame), true) =
                    (self.video_scaling, frame.as_deref(), tint.is_white())
                    && draw_nearest(surface, (*rect, *fit), frame, &mut self.scaled_video)
                {
                    return;
                }
                let level = frame
                    .as_deref()
                    .map_or(0, |frame| video_level(frame, (rect.width, rect.height)));
                let leveled = frame.as_deref().and_then(|frame| frame.level_rgba8(level));
                let pixels = match (frame.as_deref(), leveled.as_deref()) {
                    (Some(frame), Some(data)) => Some(Pixels::of_video_level(frame, level, data)),
                    (frame, _) => frame.map(Pixels::of_video),
                };
                draw_media(
                    surface,
                    (*rect, *tint, *fit, Sampling::Linear),
                    pixels.as_ref(),
                    (command, None),
                    pass,
                );
            }
            Op::Polyline {
                points,
                width,
                closed,
                cap,
                dash,
                color,
                ..
            } => draw_line(
                surface.pixmap,
                &mut surface.clip,
                (points, *closed),
                (*width, *cap, *dash),
                skia_color(*color),
            ),
            // Drawn by `draw_backdrop`, which needs the commands before it.
            Op::Backdrop { .. } => {}
            Op::Gradient {
                rect,
                radii,
                stops,
                angle,
                shape,
            } => {
                let stops: Vec<Color> = stops.iter().map(|stop| skia_color(*stop)).collect();
                let paint = gradient_paint(*rect, &stops, (*angle, *shape));
                if let (Some(path), Some(paint)) = (rounded_corners(*rect, *radii), paint) {
                    let mask = surface.clip.mask_around(*rect);
                    surface
                        .pixmap
                        .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), mask);
                }
            }
            Op::Polygon { points, color, .. } => {
                if let Some(path) = polyline_path(points, true) {
                    let bounds = path.bounds();
                    let area = Rect::new(bounds.x(), bounds.y(), bounds.width(), bounds.height());
                    surface.pixmap.fill_path(
                        &path,
                        &solid(*color),
                        FillRule::Winding,
                        Transform::identity(),
                        surface.clip.mask_around(area),
                    );
                }
            }
            Op::Turned { rect, .. } => {
                if let Some((image, found)) = self.turned.picture(command, pass.assets) {
                    pass.found.extend(found);
                    draw_media(
                        surface,
                        (*rect, ThemeColor::white(), MediaFit::Fill, Sampling::Nearest),
                        Some(&Pixels::of_image(&image)),
                        (command, None),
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
                    (command, None),
                    pass,
                );
            }
        }
    }

    fn draw_text(
        &mut self,
        surface: &mut Surface<'_>,
        (rect, wrap, placement, decoration): (Rect, Option<f32>, TextPlacement, TextDecoration),
        (text, typography, raster): (&str, &Typography, TextRaster),
        (color, spans): (ThemeColor, &[SpanColor]),
        pass: &mut Pass<'_>,
    ) {
        let shaped = self
            .text
            .with(|engine| engine.shape_placed(text, typography, (rect.width, rect.height, wrap), placement));
        let bars = decoration_bars(&shaped, (rect.x, rect.y), decoration);
        let mut decorate = |surface: &mut Surface<'_>, under: bool| {
            for bar in bars.iter().filter(|bar| bar.line.under_glyphs() == under) {
                let at = Rect::new(bar.x, bar.y, bar.width, bar.height);
                fill(surface, &mut self.shapes, at, Radii::ZERO, color);
            }
        };
        decorate(surface, true);
        for run in &shaped.runs {
            for glyph in &run.glyphs {
                let color = skia_color(glyph_color(color, spans, glyph.text));
                let Some(outline) =
                    self.outlines
                        .get(&run.face, (glyph.id, run.font_size, raster.hinting), &mut pass.found)
                else {
                    continue;
                };
                let path = &outline.path;
                let (x, y) = glyph_origin(rect.x + glyph.x, rect.y + glyph.y, raster.position);
                let bounds = path.bounds();
                let inked = Rect::new(bounds.x() + x, bounds.y() + y, bounds.width(), bounds.height());
                // A glyph outside the surface or the clip leaves no pixel; a long text is mostly such glyphs.
                let size = (surface.pixmap.width(), surface.pixmap.height());
                if !shows(inked, surface.clip.rect(), size) {
                    continue;
                }
                let mask = surface.clip.mask_for(inked);
                let movable = movable(outline.grain, bounds, (x, y), size);
                let (whole_x, whole_y) = (x.floor(), y.floor());
                let key = (
                    run.face.id,
                    run.face.index,
                    glyph.id,
                    run.font_size.to_bits(),
                    (x - whole_x).to_bits(),
                    (y - whole_y).to_bits(),
                    raster,
                    (!movable).then_some((whole_x as i32, whole_y as i32)),
                );
                if movable {
                    self.coverage
                        .fill_moved(surface.pixmap, key, path, (x, y), (color, raster.coverage), mask);
                } else {
                    self.coverage
                        .fill(surface.pixmap, key, path, (x, y), (color, raster.coverage), mask);
                }
                pass.stats.glyphs += 1;
            }
        }
        decorate(surface, false);
    }
}

/// Whether ink within `inked` can reach a pixel of `pixmap` inside `clip`: anti-aliasing reaches at most the pixel an
/// edge is in, so a pixel of room on each side.
pub(crate) fn shows(inked: Rect, clip: Option<Rect>, (width, height): (u32, u32)) -> bool {
    let room = Rect::new(inked.x - 1.0, inked.y - 1.0, inked.width + 2.0, inked.height + 2.0);
    let surface = Rect::new(0.0, 0.0, width as f32, height as f32);
    let meets = |other: Rect| {
        room.x < other.right() && other.x < room.right() && room.y < other.bottom() && other.y < room.bottom()
    };
    meets(surface) && clip.is_none_or(meets)
}

/// Whether a glyph whose outline has `bounds` at `(x, y)` is blended from coverage kept for its fraction of a pixel:
/// those pixels are the same wherever it stands.
pub(crate) fn movable(grain: i32, bounds: tiny_skia::Rect, (x, y): (f32, f32), (width, height): (u32, u32)) -> bool {
    let (right, bottom) = (bounds.right() + x + 1.0, bounds.bottom() + y + 1.0);
    bounds.left() + x >= 1.0
        && bounds.top() + y >= 1.0
        && right <= width as f32
        && bottom <= height as f32
        && moves_exactly(grain, bounds, (x, y))
}

pub(crate) fn skia_color(color: ThemeColor) -> Color {
    Color::from_rgba8(color.r, color.g, color.b, color.a)
}

/// The high quality pipeline is forced because tiny-skia otherwise picks a lower precision one when no mask is set,
/// and a pixel would then differ by one level between a full render and a repaint of a region.
pub(crate) fn solid(color: ThemeColor) -> Paint<'static> {
    crate::clip::solid(skia_color(color), true)
}

fn set_clip(surface: &mut Surface<'_>, (clip, round): (Option<Rect>, Option<(Rect, Radii)>), stats: &mut RenderStats) {
    if surface
        .clip
        .set_rounded(clip, round, surface.pixmap.width(), surface.pixmap.height())
    {
        stats.clip_changes += 1;
    }
}

pub(crate) fn clear_region(pixmap: &mut Pixmap, region: Rect, background: ThemeColor) {
    let Some(rect) = tiny_skia::Rect::from_xywh(region.x, region.y, region.width, region.height) else {
        return;
    };
    let mut paint = solid(background);
    paint.blend_mode = BlendMode::Source;
    paint.anti_alias = false;
    pixmap.fill_rect(rect, &paint, Transform::identity(), None);
}
