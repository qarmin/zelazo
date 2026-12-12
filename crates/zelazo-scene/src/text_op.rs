//! The text of a text node as a command: its colors, its typography and the box it is set in.

use std::cell::OnceCell;

use zelazo_ir::tokens::{color, typography};
use zelazo_ir::{Diagnostic, Diagnostics, Node, Size, TextAlign, TextContent, TextOverflow, TextPlacement, Token};
use zelazo_layout::{NodeLayout, Rect};
use zelazo_theme::{Color, Theme, Typography};

use crate::builder::{default_token, text_of};
use crate::ink::TextInk;
use crate::op::{Op, SpanColor};

/// The theme and what a node that names no color or typography of its own gets from it, looked up once per scene.
pub(crate) struct Defaults<'t> {
    pub(crate) theme: &'t Theme,
    ink: &'t dyn TextInk,
    foreground: OnceCell<Result<Color, Diagnostic>>,
    typography: OnceCell<Result<Typography, Diagnostic>>,
}

impl<'t> Defaults<'t> {
    pub(crate) fn new(theme: &'t Theme, ink: &'t dyn TextInk) -> Self {
        Self {
            theme,
            ink,
            foreground: OnceCell::new(),
            typography: OnceCell::new(),
        }
    }

    pub(crate) fn foreground(&self) -> Result<Color, Diagnostic> {
        let found = self
            .foreground
            .get_or_init(|| self.theme.color(&Token::new(color::ON_SURFACE)));
        found.clone()
    }

    fn typography(&self) -> Result<Typography, Diagnostic> {
        let found = self
            .typography
            .get_or_init(|| self.theme.typography(&Token::new(typography::BODY)));
        found.clone()
    }
}

pub(crate) fn text_op(
    source: &Node,
    content: &TextContent,
    rect: Rect,
    (style, defaults): (&zelazo_theme::ResolvedStyle, &Defaults<'_>),
    (placed, found, direction): (&NodeLayout, &mut Diagnostics, Option<zelazo_ir::WritingDirection>),
) -> Option<Op> {
    let theme = defaults.theme;
    let color = style
        .foreground
        .or_else(|| default_token(defaults.foreground(), placed, found))?;
    let typography = style
        .typography
        .clone()
        .or_else(|| default_token(defaults.typography(), placed, found))?;
    // Padding of a text node is room around the text: it is set inside the padding, as layout measured it.
    let padding = source.layout.padding;
    let shift = source.style.effects.text_shift.map_or(0.0, |shift| shift.0);
    let inner = Rect::new(
        rect.x + padding.left,
        rect.y + padding.top + shift,
        (rect.width - padding.left - padding.right).max(0.0),
        (rect.height - padding.top - padding.bottom).max(0.0),
    );
    let mut placement = source.style.effects.text.unwrap_or_default();
    placement.direction = placement.direction.or(direction);
    let exact = (placed.exact_width - padding.left - padding.right).max(0.0);
    let (inner, wrap) = if placement.overflow == TextOverflow::Visible {
        (grown_by(inner, placed.max_scroll, placement), None)
    } else {
        (inner, (exact.to_bits() != inner.width.to_bits()).then_some(exact))
    };
    let spans = source
        .style
        .effects
        .text_spans
        .iter()
        .filter(|span| span.start < span.end)
        .filter_map(|span| {
            let color = default_token(theme.color(&span.color), placed, found)?;
            Some(SpanColor {
                start: span.start,
                end: span.end,
                color,
            })
        })
        .collect();
    let mut op = Op::Text {
        rect: inner,
        wrap,
        text: text_of(content)?.to_owned(),
        typography,
        placement,
        color,
        spans,
        raster: theme.text_raster,
        decoration: source.style.effects.text_decoration,
        ink: None,
    };
    let reach = defaults.ink.reach(&op);
    if let Op::Text { ink, .. } = &mut op {
        *ink = reach;
    }
    Some(op)
}

/// The box of a visible line grown by how far the line reaches past it, on the sides its alignment leaves it to, so
/// the line stands where it would in the box and is drawn whole.
fn grown_by(inner: Rect, reach: Size<f32>, placement: TextPlacement) -> Rect {
    let before = |align: TextAlign, past: f32| match align {
        TextAlign::Start => 0.0,
        TextAlign::Center => (past / 2.0).round(),
        TextAlign::End => past,
    };
    let (across, down) = (reach.width.max(0.0), reach.height.max(0.0));
    Rect::new(
        inner.x - before(placement.align, across),
        inner.y - before(placement.vertical, down),
        inner.width + across,
        inner.height + down,
    )
}
