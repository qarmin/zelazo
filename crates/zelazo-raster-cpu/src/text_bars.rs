use zelazo_ir::TextDecoration;
use zelazo_layout::Rect;
use zelazo_scene::{Radii, SpanPaint, glyph_color};
use zelazo_text::{DecorationBar, DecorationLine, ShapedText, decoration_bars, part_bars};
use zelazo_theme::Color;

/// A line or a box drawn with a text, as both renderers fill it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextBar {
    pub rect: Rect,
    pub radii: Radii,
    pub color: Color,
    /// Before the glyphs, or after them.
    pub under: bool,
}

/// How round the box behind a part of a text is, as a part of its height.
const FILL_RADIUS: f32 = 0.2;

/// What `decoration` and the marked parts among `spans` draw with `shaped`, a text in `color` set at `origin`, in the
/// order they are drawn: boxes lie under every line.
pub fn text_bars(
    shaped: &ShapedText,
    origin: (f32, f32),
    decoration: TextDecoration,
    (color, spans): (Color, &[SpanPaint]),
) -> Vec<TextBar> {
    let mut bars = Vec::new();
    let mut add = |found: Vec<DecorationBar>, color: Color| {
        bars.extend(found.into_iter().map(|bar| TextBar {
            rect: Rect::new(bar.x, bar.y, bar.width, bar.height),
            radii: match bar.line {
                DecorationLine::Fill => Radii::all((bar.height * FILL_RADIUS).round()),
                DecorationLine::Underline | DecorationLine::LineThrough => Radii::ZERO,
            },
            color,
            under: bar.line.under_glyphs(),
        }));
    };
    let marked = || spans.iter().filter(|span| span.is_marked());
    for (span, fill) in marked().filter_map(|span| Some((span, span.fill?))) {
        add(
            part_bars(shaped, origin, &(span.start..span.end), DecorationLine::Fill),
            fill,
        );
    }
    add(decoration_bars(shaped, origin, decoration), color);
    for span in marked() {
        let lines = [
            (span.underline, DecorationLine::Underline),
            (span.line_through, DecorationLine::LineThrough),
        ];
        for (_, line) in lines.into_iter().filter(|(drawn, _)| *drawn) {
            add(
                part_bars(shaped, origin, &(span.start..span.end), line),
                glyph_color(color, spans, span.start),
            );
        }
    }
    bars
}
