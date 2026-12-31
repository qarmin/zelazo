//! How large the lines, the columns and the line numbers are in the editor's text style.

use zelazo_app::ViewCx;
use zelazo_ir::{Token, tokens::typography};

use super::{CODE_CHAR_WIDTH, CODE_GUTTER_WIDTH, CODE_ROW_HEIGHT, CodeEditor, GUTTER_DIGITS};

/// Digits a line number is padded to.
const PADDED_DIGITS: usize = 5;

#[derive(Clone, Copy, Debug)]
pub(super) struct Metrics {
    pub(super) row_height: f32,
    /// One column's advance; the estimate without a text engine.
    pub(super) advance: f32,
    /// How much larger the text is than `type.mono`.
    growth: f32,
    /// The style of the line numbers: that of the lines where it has the font of `type.mono`, so the numbers stand in
    /// a column, else `type.mono`.
    pub(super) numbers: &'static str,
}

impl Metrics {
    pub(super) fn of(cx: &ViewCx, style: &'static str) -> Self {
        let theme = cx.theme();
        let mono = theme.typography(&Token::new(typography::MONO)).ok();
        let own = theme.typography_of(Some(&Token::new(style))).ok();
        let same_font = matches!((&own, &mono), (Some(own), Some(mono)) if own.family == mono.family);
        let sizes = own.as_ref().zip(mono.as_ref()).filter(|(_, mono)| mono.size > 0.0);
        Self {
            row_height: own
                .as_ref()
                .map_or(CODE_ROW_HEIGHT, |own| own.line_height.ceil().max(1.0)),
            advance: cx
                .caret_offsets("0", style)
                .and_then(|offsets| offsets.get(1).copied())
                .filter(|advance| *advance > 0.0)
                .unwrap_or(CODE_CHAR_WIDTH),
            growth: sizes
                .filter(|_| same_font)
                .map_or(1.0, |(own, mono)| own.size / mono.size),
            numbers: if same_font { style } else { typography::MONO },
        }
    }
}

impl CodeEditor<'_> {
    pub(super) fn row_height(&self) -> f32 {
        self.metrics.row_height
    }

    pub(super) fn advance(&self) -> f32 {
        self.metrics.advance
    }

    pub(super) fn gutter_width(&self) -> f32 {
        let digits = self.editor.buffer().len_lines().max(1).ilog10() + 1;
        let more = digits.saturating_sub(GUTTER_DIGITS) as f32 * CODE_CHAR_WIDTH.ceil();
        (self.cx.beside_text(CODE_GUTTER_WIDTH + more) * self.metrics.growth).ceil()
    }

    /// Where the text starts: after the line numbers when they are shown.
    pub(super) fn text_left(&self) -> f32 {
        if self.gutter { self.gutter_width() + 8.0 } else { 8.0 }
    }
}

pub(super) fn line_number(line: usize) -> String {
    format!("{:>PADDED_DIGITS$}", line + 1)
}
