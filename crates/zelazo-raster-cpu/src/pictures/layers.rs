//! Paints the layers of a `COLR` glyph.

use std::cell::RefCell;

use skrifa::{
    FontRef, GlyphId,
    color::{Brush, ColorGlyph, ColorPainter, ColorStop, CompositeMode, Extend as ColrExtend, Transform},
    instance::LocationRef,
    raw::{
        TableProvider,
        types::{BoundingBox, Point as ColrPoint},
    },
};
use vello_cpu::{
    PaintType, Pixmap, RenderContext,
    color::{AlphaColor, DynamicColor, Srgb},
    kurbo::{Affine, BezPath, Point, Rect as KRect, Shape},
    peniko::{
        BlendMode, ColorStop as Stop, Compose, Extend, Fill, Gradient, LinearGradientPosition, Mix,
        RadialGradientPosition, SweepGradientPosition,
    },
};
use zelazo_text::{FontFace, glyph_path};
use zelazo_theme::TextHinting;

use crate::{canvas::Canvas, coverage::RasterPath, level::SimdLevel};

/// The index of a palette that means the color of the text.
const TEXT_COLOR: u16 = u16::MAX;
/// Degrees by which a sweep that starts where it ends is opened, since the rasterizer takes no empty one.
const OPENED_SWEEP: f32 = 0.01;

thread_local! {
    static CANVAS: RefCell<Canvas> = RefCell::new(Canvas::new(SimdLevel::default().level()));
}

/// Paints `layers` at `size` pixels per em onto the clear `target`, whose top left corner is at `corner` from the
/// glyph's origin; whether any of it has the text's color, `ink`.
pub(super) fn paint(
    (face, font): (&FontFace, &FontRef<'_>),
    layers: &ColorGlyph<'_>,
    (size, corner, ink): (f32, (i32, i32), [u8; 3]),
    target: &mut Pixmap,
) -> bool {
    let em = f32::from(font.head().map_or(0, |head| head.units_per_em()).max(1));
    let scale = f64::from(size / em);
    let place = Affine::new([scale, 0.0, 0.0, -scale, -f64::from(corner.0), -f64::from(corner.1)]);
    let extent = (u32::from(target.width()), u32::from(target.height()));
    CANVAS.with(|canvas| {
        let mut canvas = canvas.borrow_mut();
        canvas.begin_surface(extent);
        let mut painter = Painter {
            face,
            em,
            palette: palette(font),
            ink: AlphaColor::from_rgba8(ink[0], ink[1], ink[2], u8::MAX),
            inked: false,
            page: KRect::new(0.0, 0.0, f64::from(extent.0), f64::from(extent.1)),
            transforms: vec![place],
            opened: Vec::new(),
            context: canvas.context(),
        };
        let coords = face.location();
        // What a broken layer is reached with stays.
        let _ = layers.paint(LocationRef::new(&coords), &mut painter);
        // A paint cut short leaves its clips and layers open.
        while let Some(opened) = painter.opened.pop() {
            painter.close(opened);
        }
        let inked = painter.inked;
        canvas.flush(target);
        inked
    })
}

/// The first palette of the font.
fn palette(font: &FontRef<'_>) -> Vec<AlphaColor<Srgb>> {
    let records = font.cpal().ok().and_then(|cpal| {
        let first = usize::from(cpal.color_record_indices().first()?.get());
        let count = usize::from(cpal.num_palette_entries());
        cpal.color_records_array()?.ok()?.get(first..first + count)
    });
    records
        .unwrap_or_default()
        .iter()
        .map(|color| AlphaColor::from_rgba8(color.red, color.green, color.blue, color.alpha))
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Opened {
    Clip,
    Layer,
}

struct Painter<'a> {
    face: &'a FontFace,
    em: f32,
    palette: Vec<AlphaColor<Srgb>>,
    ink: AlphaColor<Srgb>,
    inked: bool,
    page: KRect,
    transforms: Vec<Affine>,
    opened: Vec<Opened>,
    context: &'a mut RenderContext,
}

impl Painter<'_> {
    fn transform(&self) -> Affine {
        self.transforms.last().copied().unwrap_or_default()
    }

    /// The outline of a glyph in the target's space, empty for one without an outline.
    fn outline(&self, glyph: GlyphId) -> BezPath {
        let flipped = self.transform() * Affine::FLIP_Y;
        glyph_path(self.face, glyph.to_u32(), self.em, TextHinting::Off)
            .ok()
            .and_then(|outline| RasterPath::from_commands(&outline.commands))
            .map_or_default(|outline| flipped * &outline.path)
    }

    fn clip(&mut self, path: &BezPath) {
        self.context.set_transform(Affine::IDENTITY);
        self.context.set_fill_rule(Fill::NonZero);
        self.context.push_clip_path(path);
        self.opened.push(Opened::Clip);
    }

    fn close(&mut self, opened: Opened) {
        match opened {
            Opened::Clip => self.context.pop_clip(),
            Opened::Layer => self.context.pop_layer(),
        }
    }

    /// Closes what was opened last when it is what the font closes.
    fn close_last(&mut self, expected: Opened) {
        if self.opened.last() == Some(&expected) {
            self.opened.pop();
            self.close(expected);
        }
    }

    fn color(&mut self, index: u16, alpha: f32) -> AlphaColor<Srgb> {
        if index == TEXT_COLOR {
            self.inked = true;
            return self.ink.multiply_alpha(alpha);
        }
        let color = self.palette.get(usize::from(index)).copied();
        color.unwrap_or(AlphaColor::BLACK).multiply_alpha(alpha)
    }

    /// The stops from 0 to 1, as the rasterizer wants them. Of several at 1 the font means the last.
    fn stops(&mut self, stops: &[ColorStop]) -> Vec<Stop> {
        let mut found: Vec<Stop> = Vec::with_capacity(stops.len() + 2);
        for stop in stops {
            let color = DynamicColor::from_alpha_color(self.color(stop.palette_index, stop.alpha));
            if found.is_empty() && stop.offset > 0.0 {
                found.push(Stop { offset: 0.0, color });
            }
            if stop.offset >= 1.0 && found.last().is_some_and(|last| last.offset >= 1.0) {
                found.pop();
            }
            found.push(Stop {
                offset: stop.offset,
                color,
            });
        }
        if let Some(last) = found.last().copied().filter(|last| last.offset < 1.0) {
            found.push(Stop { offset: 1.0, ..last });
        }
        found
    }

    /// What the rasterizer paints for a brush, with the transform of a gradient; `None` when it has no color at all.
    fn paint(&mut self, brush: &Brush<'_>) -> Option<(PaintType, Affine)> {
        let (kind, stops, extend, flip) = match *brush {
            Brush::Solid { palette_index, alpha } => {
                return Some((self.color(palette_index, alpha).into(), Affine::IDENTITY));
            }
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend,
            } => (
                LinearGradientPosition {
                    start: point(p0),
                    end: point(p1),
                }
                .into(),
                color_stops,
                extend,
                Affine::IDENTITY,
            ),
            Brush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                extend,
            } => (
                RadialGradientPosition {
                    start_center: point(c0),
                    start_radius: r0,
                    end_center: point(c1),
                    end_radius: r1,
                }
                .into(),
                color_stops,
                extend,
                Affine::IDENTITY,
            ),
            Brush::SweepGradient {
                c0,
                start_angle,
                end_angle,
                color_stops,
                extend,
            } => {
                let opened = if start_angle < end_angle { 0.0 } else { OPENED_SWEEP };
                (
                    // The font turns against the clock, the rasterizer with it.
                    SweepGradientPosition {
                        center: Point::new(f64::from(c0.x), -f64::from(c0.y)),
                        start_angle: start_angle.to_radians(),
                        end_angle: (end_angle.max(start_angle) + opened).to_radians(),
                    }
                    .into(),
                    color_stops,
                    extend,
                    Affine::FLIP_Y,
                )
            }
        };
        let stops = self.stops(stops);
        let last = stops.last()?.color;
        if stops.iter().all(|stop| stop.color == last) {
            return Some((last.to_alpha_color::<Srgb>().into(), Affine::IDENTITY));
        }
        let gradient = Gradient {
            kind,
            extend: match extend {
                ColrExtend::Repeat => Extend::Repeat,
                ColrExtend::Reflect => Extend::Reflect,
                ColrExtend::Pad | ColrExtend::Unknown => Extend::Pad,
            },
            ..Gradient::default()
        }
        .with_stops(stops.as_slice());
        Some((gradient.into(), self.transform() * flip))
    }

    fn fill_shape(&mut self, path: &BezPath, brush: &Brush<'_>) {
        let Some((paint, place)) = self.paint(brush) else {
            return;
        };
        self.context.set_transform(Affine::IDENTITY);
        self.context.set_fill_rule(Fill::NonZero);
        self.context.set_paint(paint);
        self.context.set_paint_transform(place);
        self.context.fill_path(path);
        self.context.reset_paint_transform();
    }
}

fn point(at: ColrPoint<f32>) -> Point {
    Point::new(f64::from(at.x), f64::from(at.y))
}

impl ColorPainter for Painter<'_> {
    fn push_transform(&mut self, by: Transform) {
        let by = [by.xx, by.yx, by.xy, by.yy, by.dx, by.dy].map(f64::from);
        self.transforms.push(self.transform() * Affine::new(by));
    }

    fn pop_transform(&mut self) {
        self.transforms.pop();
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let path = self.outline(glyph);
        self.clip(&path);
    }

    fn push_clip_box(&mut self, inside: BoundingBox<f32>) {
        let inside = KRect::new(
            f64::from(inside.x_min),
            f64::from(inside.y_min),
            f64::from(inside.x_max),
            f64::from(inside.y_max),
        );
        let path = self.transform() * inside.to_path(0.0);
        self.clip(&path);
    }

    fn pop_clip(&mut self) {
        self.close_last(Opened::Clip);
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let page = self.page.to_path(0.0);
        self.fill_shape(&page, &brush);
    }

    /// The outline filled as it is: a clip and a fill of the page would do the same with more work.
    fn fill_glyph(&mut self, glyph: GlyphId, turned: Option<Transform>, brush: Brush<'_>) {
        let path = self.outline(glyph);
        if let Some(turned) = turned {
            self.push_transform(turned);
        }
        self.fill_shape(&path, &brush);
        if turned.is_some() {
            self.pop_transform();
        }
    }

    fn push_layer(&mut self, mode: CompositeMode) {
        self.context.push_blend_layer(blend(mode));
        self.opened.push(Opened::Layer);
    }

    fn pop_layer(&mut self) {
        self.close_last(Opened::Layer);
    }
}

const fn blend(mode: CompositeMode) -> BlendMode {
    let (mix, compose) = match mode {
        CompositeMode::Clear => (Mix::Normal, Compose::Clear),
        CompositeMode::Src => (Mix::Normal, Compose::Copy),
        CompositeMode::Dest => (Mix::Normal, Compose::Dest),
        CompositeMode::SrcOver | CompositeMode::Unknown => (Mix::Normal, Compose::SrcOver),
        CompositeMode::DestOver => (Mix::Normal, Compose::DestOver),
        CompositeMode::SrcIn => (Mix::Normal, Compose::SrcIn),
        CompositeMode::DestIn => (Mix::Normal, Compose::DestIn),
        CompositeMode::SrcOut => (Mix::Normal, Compose::SrcOut),
        CompositeMode::DestOut => (Mix::Normal, Compose::DestOut),
        CompositeMode::SrcAtop => (Mix::Normal, Compose::SrcAtop),
        CompositeMode::DestAtop => (Mix::Normal, Compose::DestAtop),
        CompositeMode::Xor => (Mix::Normal, Compose::Xor),
        CompositeMode::Plus => (Mix::Normal, Compose::Plus),
        CompositeMode::Screen => (Mix::Screen, Compose::SrcOver),
        CompositeMode::Overlay => (Mix::Overlay, Compose::SrcOver),
        CompositeMode::Darken => (Mix::Darken, Compose::SrcOver),
        CompositeMode::Lighten => (Mix::Lighten, Compose::SrcOver),
        CompositeMode::ColorDodge => (Mix::ColorDodge, Compose::SrcOver),
        CompositeMode::ColorBurn => (Mix::ColorBurn, Compose::SrcOver),
        CompositeMode::HardLight => (Mix::HardLight, Compose::SrcOver),
        CompositeMode::SoftLight => (Mix::SoftLight, Compose::SrcOver),
        CompositeMode::Difference => (Mix::Difference, Compose::SrcOver),
        CompositeMode::Exclusion => (Mix::Exclusion, Compose::SrcOver),
        CompositeMode::Multiply => (Mix::Multiply, Compose::SrcOver),
        CompositeMode::HslHue => (Mix::Hue, Compose::SrcOver),
        CompositeMode::HslSaturation => (Mix::Saturation, Compose::SrcOver),
        CompositeMode::HslColor => (Mix::Color, Compose::SrcOver),
        CompositeMode::HslLuminosity => (Mix::Luminosity, Compose::SrcOver),
    };
    BlendMode::new(mix, compose)
}
