use zelazo_app::Element;
use zelazo_ir::tokens::{color, typography};
use zelazo_ir::{Cursor, Role, Style, TextContent, TextDecoration};

use crate::style::token;

/// Body text in the default color.
pub fn label<Msg>(key: &str, text: impl Into<TextContent>) -> Element<Msg> {
    Element::text(key, text)
}

pub fn heading<Msg>(key: &str, text: impl Into<TextContent>) -> Element<Msg> {
    Element::text(key, text).role(Role::Heading).style(Style {
        typography: Some(token(typography::HEADING)),
        ..Style::default()
    })
}

pub fn title<Msg>(key: &str, text: impl Into<TextContent>) -> Element<Msg> {
    Element::text(key, text).role(Role::Heading).style(Style {
        typography: Some(token(typography::TITLE)),
        ..Style::default()
    })
}

/// Body text in the muted color, for secondary information.
pub fn muted<Msg>(key: &str, text: impl Into<TextContent>) -> Element<Msg> {
    Element::text(key, text).style(Style {
        foreground: Some(token(color::ON_SURFACE_MUTED)),
        ..Style::default()
    })
}

/// A validation message under a field, in the danger color.
pub fn error_text<Msg>(key: &str, text: impl Into<TextContent>) -> Element<Msg> {
    Element::text(key, text).style(Style {
        foreground: Some(token(color::DANGER)),
        typography: Some(token(typography::CAPTION)),
        ..Style::default()
    })
}

/// Underlined text in the accent color that sends `msg` when pressed (or Enter or Space while focused), with a hand
/// cursor; the theme's `accent-hover` and `accent-pressed` show under the pointer. Opening a page is the
/// application's part.
pub fn link<Msg>(key: &str, text: impl Into<TextContent>, msg: Msg) -> Element<Msg> {
    Element::text(key, text)
        .role(Role::Link)
        .cursor(Cursor::Pointer)
        .style(
            Style {
                foreground: Some(token(color::ACCENT)),
                ..Style::default()
            }
            .text_decoration(TextDecoration::UNDERLINE),
        )
        .on_press(msg)
}

pub fn caption<Msg>(key: &str, text: impl Into<TextContent>) -> Element<Msg> {
    Element::text(key, text).style(Style {
        foreground: Some(token(color::ON_SURFACE_MUTED)),
        typography: Some(token(typography::CAPTION)),
        ..Style::default()
    })
}

#[cfg(test)]
mod tests {
    use zelazo_ir::Primitive;

    use super::*;

    #[test]
    fn text_variants_differ_only_in_role_and_style_tokens() {
        let node = heading::<u8>("h", "Settings").build().node;
        assert_eq!(node.role, Role::Heading);
        assert_eq!(
            node.style.typography.as_ref().map(zelazo_ir::Token::as_str),
            Some(typography::HEADING)
        );
        assert!(matches!(node.kind, Primitive::Text(TextContent::Literal(ref text)) if text == "Settings"));
        let small = caption::<u8>("c", "hint").build().node;
        assert_eq!(
            small.style.foreground.as_ref().map(zelazo_ir::Token::as_str),
            Some(color::ON_SURFACE_MUTED)
        );
        assert_eq!(
            small.style.typography.as_ref().map(zelazo_ir::Token::as_str),
            Some(typography::CAPTION)
        );
        assert_eq!(label::<u8>("l", "x").build().node.style, Style::default());
        assert_eq!(muted::<u8>("m", "x").build().node.style.typography, None);
        assert_eq!(
            title::<u8>("t", "x")
                .build()
                .node
                .style
                .typography
                .as_ref()
                .map(zelazo_ir::Token::as_str),
            Some(typography::TITLE)
        );
    }
}
