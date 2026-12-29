use zelazo_app::{Space, ViewCx};
use zelazo_ir::{
    Edges, Style, Token,
    tokens::{color, radius, typography},
};
use zelazo_theme::ControlSizes;

use crate::style::{boxed, colored, token};

/// Over and under the text of a field in a cell, which the border of the cell takes.
const IN_CELL: f32 = 3.0;

/// How a field looks: its box, its text and where the text stands in the box. The default is the look of the
/// bundled themes; an application with a design of its own gives every field its own.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldLook {
    /// The box: fill, border, radius.
    pub style: Style,
    pub typography: Token,
    /// The text, and the caret unless `caret` names its own color.
    pub text: Token,
    /// The caret's own color (Material's text field has a caret in the primary color over dark text).
    pub caret: Option<Token>,
    pub placeholder: Token,
    pub disabled_text: Token,
    /// The border of a field whose value is not accepted.
    pub invalid: Token,
    pub selection: Token,
    /// The letters of the selected text; they keep `text` when the theme does not define this token.
    pub selected_text: Token,
    /// Room between the box and the text.
    pub padding: Edges<f32>,
    /// The least height of the box; the caret and the selection are as high as what the padding leaves of it.
    pub height: f32,
}

impl FieldLook {
    pub(crate) fn caret_color(&self) -> &Token {
        self.caret.as_ref().unwrap_or(&self.text)
    }

    /// The stock look with the control sizes and spacing of the context's theme.
    pub fn of(cx: &ViewCx) -> Self {
        let sizes = cx.controls();
        Self {
            padding: Edges::symmetric(sizes.padding_y, cx.space(Space::Md)),
            height: sizes.height,
            ..Self::default()
        }
    }

    /// A field that fills a cell of a table: no box and no ring of its own, its text where that of the cell stood.
    /// `row_height` is the table's.
    pub fn in_cell(cx: &ViewCx, row_height: f32) -> Self {
        Self {
            style: colored(Some(color::SURFACE), None).focus_ring(zelazo_ir::FocusRing::Hidden),
            padding: Edges::symmetric(IN_CELL, cx.space(Space::Sm)),
            height: row_height,
            ..Self::default()
        }
    }
}

impl Default for FieldLook {
    fn default() -> Self {
        let sizes = ControlSizes::default();
        Self {
            style: boxed(color::SURFACE, Some(color::BORDER), radius::SM),
            typography: token(typography::BODY),
            text: token(color::ON_SURFACE),
            caret: None,
            placeholder: token(color::ON_SURFACE_MUTED),
            disabled_text: token(color::ON_SURFACE_MUTED),
            invalid: token(color::DANGER),
            selection: token(color::SELECTION),
            selected_text: token(color::TEXT_SELECTED),
            padding: Edges::symmetric(sizes.padding_y, 12.0),
            height: sizes.height,
        }
    }
}
