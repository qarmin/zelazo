use zelazo_ir::{TextOverflow, TextPlacement};
use zelazo_layout::Rect;
use zelazo_scene::{InkReach, Op, SpanPaint, TextChange, TextInk, glyph_color};
use zelazo_text::SharedText;
use zelazo_theme::{Color, TextRaster, Typography};

use crate::text_bars::{TextBar, text_bars};

/// The ink of texts as both renderers draw them: shaped by `text`, whose fonts are at `fonts` (anything that changes
/// which fonts it has changes it).
pub struct ShapedInk<'a> {
    pub text: &'a SharedText,
    pub fonts: u64,
}

impl TextInk for ShapedInk<'_> {
    fn revision(&self) -> u64 {
        self.fonts
    }

    fn reach(&self, op: &Op) -> Option<InkReach> {
        let Op::Text {
            rect,
            wrap,
            text,
            typography,
            placement,
            raster,
            decoration,
            color,
            spans,
            ..
        } = op
        else {
            return None;
        };
        let box_size = (rect.width, rect.height, *wrap);
        let marked = spans.iter().any(SpanPaint::is_marked);
        let (ink, shaped) = self.text.with(|engine| {
            let ink = engine.ink(text, typography, box_size, (*placement, *decoration, *raster));
            let shaped = marked.then(|| engine.shape_placed(text, typography, box_size, *placement));
            (ink, shaped)
        });
        let bars = shaped.map_or_default(|shaped| text_bars(&shaped, (0.0, 0.0), *decoration, (*color, spans)));
        let ink = bars.iter().fold(ink, |ink, TextBar { rect, .. }| {
            let [left, top, right, bottom] = ink.unwrap_or([rect.x, rect.y, rect.x, rect.y]);
            Some([
                left.min(rect.x),
                top.min(rect.y),
                right.max(rect.right()),
                bottom.max(rect.bottom()),
            ])
        });
        Some(ink.map_or_else(InkReach::default, |ink| InkReach::of(ink, (rect.width, rect.height))))
    }

    fn change(&self, before: &Op, after: &Op) -> TextChange {
        let (Some(old), Some(new)) = (Drawn::of(before), Drawn::of(after)) else {
            return TextChange::Unknown;
        };
        // Whatever else differs shows in the glyphs. The color of one is looked for among all the spans.
        let many_colors = old.spans.len().max(new.spans.len()) > MANY_SPANS;
        let corner = |drawn: &Drawn<'_>| (drawn.rect.x, drawn.rect.y);
        // A clipped line is as long in any box and cut at its edge.
        let cut_elsewhere = old.rect != new.rect
            && [&old, &new]
                .iter()
                .any(|drawn| drawn.placement.overflow == TextOverflow::Clip);
        if corner(&old) != corner(&new) || cut_elsewhere || old.raster != new.raster || many_colors {
            return TextChange::Unknown;
        }
        let one_color = old.color == new.color && old.spans.is_empty() && new.spans.is_empty();
        let same_color = |at: u32, now: u32| {
            one_color || glyph_color(old.color, old.spans, at) == glyph_color(new.color, new.spans, now)
        };
        let rows = self.text.with(|engine| {
            let texts = [&old, &new].map(|drawn| {
                let box_size = (drawn.rect.width, drawn.rect.height, drawn.wrap);
                engine.shape_placed(drawn.text, drawn.typography, box_size, drawn.placement)
            });
            engine.changed_rows((&texts[0], &texts[1]), same_color)
        });
        rows.map_or(TextChange::Nothing, |(top, bottom)| TextChange::Rows {
            top: old.rect.y + top,
            bottom: old.rect.y + bottom,
        })
    }
}

const MANY_SPANS: usize = 32;

/// What the look of a text without lines under or through it comes from.
struct Drawn<'a> {
    rect: Rect,
    wrap: Option<f32>,
    text: &'a str,
    typography: &'a Typography,
    placement: TextPlacement,
    raster: TextRaster,
    color: Color,
    spans: &'a [SpanPaint],
}

impl<'a> Drawn<'a> {
    fn of(op: &'a Op) -> Option<Self> {
        match op {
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
                ink: _,
            } if decoration.is_none() && !spans.iter().any(SpanPaint::is_marked) => Some(Self {
                rect: *rect,
                wrap: *wrap,
                text,
                typography,
                placement: *placement,
                raster: *raster,
                color: *color,
                spans,
            }),
            _ => None,
        }
    }
}
