use zelazo_app::ViewCx;
use zelazo_ir::{
    Dimension, Size, State, Style, Token,
    tokens::{color, radius},
};

/// The side of the checkbox and radio mark the drawn check and dot are designed for; another size scales them.
pub(crate) const STOCK_MARK: f32 = 18.0;

pub fn token(name: &'static str) -> Token {
    Token::new(name)
}

pub fn px(width: f32, height: f32) -> Size<Dimension> {
    Size {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
    }
}

/// What a button that shows and hides something says about it.
pub fn expanded(open: bool) -> State {
    State {
        expanded: Some(open),
        ..State::default()
    }
}

pub fn colored(fill: Option<&'static str>, foreground: Option<&'static str>) -> Style {
    Style {
        fill: fill.map(token),
        foreground: foreground.map(token),
        ..Style::default()
    }
}

/// Fill, optional border and the corner radius token: the look of every box-like control.
pub fn boxed(fill: &'static str, border: Option<&'static str>, radius: &'static str) -> Style {
    Style {
        fill: Some(token(fill)),
        border: border.map(token),
        radius: Some(token(radius)),
        ..Style::default()
    }
}

/// What the theme has for `color` in something selected.
pub fn selected_variant(cx: &ViewCx, color: &Token) -> Option<Token> {
    let variant = Token::new(format!("{}-selected", color.as_str()));
    cx.theme().optional_color(&variant).is_some().then_some(variant)
}

/// A control that lies bare on what is under it, with a veil under the pointer: the look of a ghost button. A theme may
/// leave the veil out (`color.ghost`), and then nothing is drawn.
pub fn veiled(cx: &ViewCx) -> Style {
    let veil = token(color::GHOST);
    Style {
        fill: cx.theme().optional_color(&veil).is_some().then_some(veil),
        ..focus_frame(radius::SM)
    }
}

/// What a control without a box of its own paints nothing with, except that its focus ring takes this corner radius.
pub fn focus_frame(radius: &'static str) -> Style {
    Style {
        radius: Some(token(radius)),
        ..Style::default()
    }
}

/// A control whose focus ring runs round its first child, the mark, and not round the label beside it.
pub fn mark_ring() -> Style {
    Style::default().focus_ring(zelazo_ir::FocusRing::Mark)
}

/// The bordered box of a table or a tree.
pub fn list_frame() -> Style {
    boxed(
        zelazo_ir::tokens::color::SURFACE,
        Some(zelazo_ir::tokens::color::BORDER),
        zelazo_ir::tokens::radius::SM,
    )
    .steady()
}
