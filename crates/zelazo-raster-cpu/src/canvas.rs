//! The recording side of the `vello_cpu` renderer: drawing operations are recorded in a render context the size of
//! the surface (or of the region being repainted) and rasterized onto the pixmap by [`Canvas::flush`], which a
//! caller that reads or writes pixels directly must call first.

use std::sync::Arc;

use vello_cpu::{
    Image, ImageSource, Level, Pixmap, RasterizerSettings, RenderContext, RenderMode, RenderSettings, ResetOptions,
    Resources, TargetInit,
    kurbo::{Affine, BezPath, Rect as KRect},
    peniko::{Fill, ImageQuality, ImageSampler},
};
use zelazo_layout::Rect;

use crate::{clip::Clip, paths::rounded_corners};

/// Side of the tiles `vello_cpu` rasterizes in.
pub(crate) const TILE: i32 = 4;

/// The tiles `region` touches and one more on every side. A picture cut there has the pixels of the whole picture in
/// `region`: `vello_cpu` rounds the pixels of a tile an edge goes through in another way than those of one it fills.
pub(crate) fn tiles_around(region: Rect) -> Rect {
    let tile = TILE as f32;
    let first = |from: f32| ((from / tile).floor() - 1.0) * tile;
    let last = |to: f32| ((to / tile).ceil() + 1.0) * tile;
    let (left, top) = (first(region.x), first(region.y));
    Rect::new(left, top, last(region.right()) - left, last(region.bottom()) - top)
}

/// Which pixels along an edge of a picture are drawn.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Edges {
    /// Those whose centres are inside, as a GPU rasterizes the quad.
    Centres,
    /// The edge in 64ths of a pixel, rounded half up: where a centre is exactly on it, the GPU leaves the pixel out.
    Rounded,
}

impl Edges {
    fn first_pixel_from(self, edge: f32) -> f32 {
        match self {
            Self::Centres => (edge - 0.5).ceil(),
            Self::Rounded => (((edge * 64.0) as i32 + 32) >> 6) as f32,
        }
    }
}

pub(crate) fn krect(rect: Rect) -> KRect {
    KRect::new(
        f64::from(rect.x),
        f64::from(rect.y),
        f64::from(rect.right()),
        f64::from(rect.bottom()),
    )
}

pub(crate) struct Canvas {
    ctx: RenderContext,
    resources: Resources,
    /// The pixels of the target that are rasterized when only a region of it is repainted: whole pixels (left, top, width, height).
    region: Option<[u32; 4]>,
    /// The region's pixels while they are rasterized, kept for the next region.
    scratch: Option<Pixmap>,
    clip: Clip,
    pushed: usize,
    dirty: bool,
}

impl Canvas {
    pub(crate) fn new(level: Level) -> Self {
        Self {
            ctx: RenderContext::new_with(1, 1, settings(level)),
            resources: Resources::new(),
            region: None,
            scratch: None,
            clip: Clip::default(),
            pushed: 0,
            dirty: false,
        }
    }

    /// Starts recording a whole target of `size` pixels.
    pub(crate) fn begin_surface(&mut self, (width, height): (u32, u32)) {
        self.begin_region(Rect::new(0.0, 0.0, width as f32, height as f32), (width, height));
    }

    /// Starts recording what lies in `region`, whole pixels on tile boundaries of a target of
    /// `target` pixels. The context is the one of a full render, the surface at the origin with nothing cut, and
    /// only the region is rasterized from it onto the target: `vello_cpu`'s pixels depend on the f32 values of the
    /// coordinates, on where its 4x4 tiles lie and on whether a clip cuts through a tile, so only that gives the pixels
    /// of a full render, byte for byte.
    pub(crate) fn begin_region(&mut self, region: Rect, target: (u32, u32)) {
        let side = |length: u32| ((length as i32 + TILE - 1) & !(TILE - 1)).clamp(TILE, i32::from(u16::MAX)) as u16;
        self.ctx.reset_with(ResetOptions {
            size: Some((side(target.0), side(target.1))),
            shrink: false,
        });
        let whole = region.x <= 0.0
            && region.y <= 0.0
            && region.right() >= target.0 as f32
            && region.bottom() >= target.1 as f32;
        self.region = (!whole).then(|| [region.x, region.y, region.width, region.height].map(|edge| edge as u32));
        self.clip = Clip::default();
        self.pushed = 0;
        self.dirty = false;
    }

    pub(crate) fn clip(&self) -> Clip {
        self.clip
    }

    /// Returns whether the clip changed.
    pub(crate) fn set_clip(&mut self, clip: Clip) -> bool {
        if self.clip == clip {
            return false;
        }
        for _ in 0..self.pushed {
            self.ctx.pop_clip();
        }
        self.clip = clip;
        self.push_clip();
        true
    }

    fn push_clip(&mut self) {
        self.pushed = 0;
        self.ctx.set_transform(Affine::IDENTITY);
        self.ctx.set_fill_rule(Fill::NonZero);
        if let Some(rect) = self.clip.rect() {
            self.ctx.push_clip_rect(&krect(rect));
            self.pushed += 1;
        }
        if let Some(path) = self
            .clip
            .round()
            .and_then(|(shape, radii)| rounded_corners(shape, radii))
        {
            self.ctx.push_clip_path(&path);
            self.pushed += 1;
        }
    }

    pub(crate) fn fill_path(&mut self, path: &BezPath, paint: impl Into<vello_cpu::PaintType>, rule: Fill) {
        self.fill_path_at(path, (0.0, 0.0), paint, rule);
    }

    pub(crate) fn fill_path_at(
        &mut self,
        path: &BezPath,
        (x, y): (f32, f32),
        paint: impl Into<vello_cpu::PaintType>,
        rule: Fill,
    ) {
        self.ctx.set_transform(Affine::translate((f64::from(x), f64::from(y))));
        self.ctx.set_fill_rule(rule);
        self.ctx.set_paint(paint);
        self.ctx.fill_path(path);
        self.dirty = true;
    }

    /// `vello_cpu`'s rectangle path: coverage straight from the edges, no strips of a path to build and sort.
    pub(crate) fn fill_rect(&mut self, rect: Rect, paint: impl Into<vello_cpu::PaintType>) {
        self.ctx.set_transform(Affine::IDENTITY);
        self.ctx.set_paint(paint);
        self.ctx.fill_rect(&krect(rect));
        self.dirty = true;
    }

    /// `pixmap` (premultiplied) copied with its top left corner on the whole pixel `at`.
    pub(crate) fn draw_pixels(&mut self, pixmap: &Arc<Pixmap>, at: (i32, i32)) {
        let place = Affine::translate((f64::from(at.0), f64::from(at.1)));
        self.draw_image(pixmap, place, ImageQuality::Low);
    }

    /// `draw_pixels` of a picture of glyphs, whose outermost pixels are clear, by filling whole tiles. `vello_cpu` rounds
    /// the pixels of a tile an edge goes through in another way than those of one it fills, by up to one level: a text
    /// that got wider or longer would look different where its letters stayed.
    pub(crate) fn draw_glyph_pixels(&mut self, pixmap: &Arc<Pixmap>, (x, y): (i32, i32)) {
        let tiles = |start: i32, length: u16| {
            let end = start + i32::from(length);
            let (first, last) = (start.div_euclid(TILE), (end + TILE - 1).div_euclid(TILE));
            (f64::from(first * TILE), f64::from(last * TILE))
        };
        let ((left, right), (top, bottom)) = (tiles(x, pixmap.width()), tiles(y, pixmap.height()));
        self.set_image_paint(pixmap, ImageQuality::Low);
        self.ctx.set_transform(Affine::IDENTITY);
        self.ctx
            .set_paint_transform(Affine::translate((f64::from(x), f64::from(y))));
        self.ctx.fill_rect(&KRect::new(left, top, right, bottom));
        self.ctx.reset_paint_transform();
        self.dirty = true;
    }

    /// `pixmap` drawn through `place` (its pixels' space into the target's), all of it.
    pub(crate) fn draw_image(&mut self, pixmap: &Arc<Pixmap>, place: Affine, quality: ImageQuality) {
        let whole = KRect::new(0.0, 0.0, f64::from(pixmap.width()), f64::from(pixmap.height()));
        self.set_image_paint(pixmap, quality);
        self.ctx.set_transform(place);
        self.ctx.fill_rect(&whole);
        self.dirty = true;
    }

    /// `pixmap` drawn through `place` into the whole pixels of `area`, the ones `edges` says.
    pub(crate) fn draw_image_in(
        &mut self,
        pixmap: &Arc<Pixmap>,
        place: Affine,
        quality: ImageQuality,
        (area, edges): (Rect, Edges),
    ) {
        let covered = KRect::new(
            f64::from(edges.first_pixel_from(area.x)),
            f64::from(edges.first_pixel_from(area.y)),
            f64::from(edges.first_pixel_from(area.x + area.width)),
            f64::from(edges.first_pixel_from(area.y + area.height)),
        );
        self.set_image_paint(pixmap, quality);
        self.ctx.set_transform(Affine::IDENTITY);
        self.ctx.set_paint_transform(place);
        self.ctx.fill_rect(&covered);
        self.ctx.reset_paint_transform();
        self.dirty = true;
    }

    fn set_image_paint(&mut self, pixmap: &Arc<Pixmap>, quality: ImageQuality) {
        let image = Image {
            image: ImageSource::Pixmap(Arc::clone(pixmap)),
            sampler: ImageSampler {
                quality,
                ..ImageSampler::default()
            },
        };
        self.ctx.set_fill_rule(Fill::NonZero);
        self.ctx.set_paint(image);
    }

    /// `pixmap` painted through the shape `path` (in the target's space) at the whole pixel `at`.
    pub(crate) fn fill_path_with_pixels(&mut self, path: &BezPath, pixmap: &Arc<Pixmap>, at: (i32, i32)) {
        self.ctx.set_transform(Affine::IDENTITY);
        self.ctx.push_clip_path(path);
        self.draw_pixels(pixmap, at);
        self.ctx.pop_clip();
    }

    /// The context itself, for drawing the canvas has no operation for.
    pub(crate) fn context(&mut self) -> &mut RenderContext {
        self.dirty = true;
        &mut self.ctx
    }

    /// Rasterizes what was recorded onto `target` over what it holds and starts recording again.
    pub(crate) fn flush(&mut self, target: &mut Pixmap) {
        if !self.dirty {
            return;
        }
        self.ctx.flush();
        match self.region {
            Some(region) => self.render_region(target, region),
            None => self.render(target, (0, 0)),
        }
        self.ctx.reset();
        self.dirty = false;
        self.push_clip();
    }

    fn render(&mut self, target: &mut Pixmap, offset: (i32, i32)) {
        let rasterizer = RasterizerSettings {
            render_mode: RenderMode::OptimizeSpeed,
            target_init: TargetInit::SrcOver,
            offset,
            ..RasterizerSettings::default()
        };
        self.ctx.render_with(&mut *target, &mut self.resources, rasterizer);
    }

    /// The region's rows of `target` rasterized in a pixmap of the region's size, the context shifted over it.
    fn render_region(&mut self, target: &mut Pixmap, [x, y, width, height]: [u32; 4]) {
        let (x, y) = (x as usize, y as usize);
        let (target_width, target_height) = (usize::from(target.width()), usize::from(target.height()));
        let (width, height) = (
            (width as usize).min(target_width.saturating_sub(x)),
            (height as usize).min(target_height.saturating_sub(y)),
        );
        let (Ok(wide), Ok(high)) = (u16::try_from(width), u16::try_from(height)) else {
            return;
        };
        let mut scratch = match self.scratch.take() {
            Some(scratch) if (scratch.width(), scratch.height()) == (wide, high) => scratch,
            _ => Pixmap::new(wide.max(1), high.max(1)),
        };
        let stride = target_width * 4;
        let row_bytes = width * 4;
        for row in 0..height {
            let from = (y + row) * stride + x * 4;
            if let (Some(source), Some(into)) = (
                target.data_as_u8_slice().get(from..from + row_bytes),
                scratch
                    .data_as_u8_slice_mut()
                    .get_mut(row * row_bytes..(row + 1) * row_bytes),
            ) {
                into.copy_from_slice(source);
            }
        }
        scratch.set_may_have_transparency(true);
        self.render(&mut scratch, (-(x as i32), -(y as i32)));
        for row in 0..height {
            let from = (y + row) * stride + x * 4;
            if let (Some(source), Some(into)) = (
                scratch.data_as_u8_slice().get(row * row_bytes..(row + 1) * row_bytes),
                target.data_as_u8_slice_mut().get_mut(from..from + row_bytes),
            ) {
                into.copy_from_slice(source);
            }
        }
        self.scratch = Some(scratch);
    }
}

fn settings(level: Level) -> RenderSettings {
    RenderSettings { level, num_threads: 0 }
}
