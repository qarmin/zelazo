//! What a screen says about itself: a line across it (`banner`), or what stands in place of content that is not there
//! (`status_page`).

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, Justify, LayoutStyle, Node, NodeKey, Position, Role, Size, Style,
    TextAlign, Token, WritingDirection, tokens::color,
};

use crate::{
    badge::BadgeKind,
    style::{colored, token},
    text::{heading, muted},
};

const STRIPE: f32 = 4.0;
/// How much of the color of its kind a banner lies on, so that its text stays readable in every theme.
const TINT_PERCENT: u8 = 15;
/// Lines of a `status_page` are no wider than this: longer ones are hard to read in the middle of a large window.
const TEXT_WIDTH: f32 = 420.0;

/// A line across a window or a panel that says what holds for all of it (no connection, a file changed on the disk, an
/// update to install) for as long as it does; a `snackbar` goes by itself. Its buttons are children: they stand after the
/// text, and under it in a narrow window. A screen reader reads it out when it comes. The text has the key
/// `<key>-text`.
pub fn banner<Msg>(cx: &ViewCx, key: &str, kind: BadgeKind, text: impl Into<String>) -> Element<Msg> {
    let text = text.into();
    let strong = kind.colors().0;
    let ground = if kind == BadgeKind::Neutral {
        token(strong)
    } else {
        Token::new(format!("{strong}/{TINT_PERCENT}"))
    };
    let (left, right) = match cx.direction() {
        WritingDirection::Ltr => (Some(0.0), None),
        WritingDirection::Rtl => (None, Some(0.0)),
    };
    let part = |name: &str| NodeKey::joined(key, name);
    let stripe = Element::container(part("-stripe"))
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(0.0),
                bottom: Some(0.0),
                left,
                right,
            },
            size: Size {
                width: Dimension::Px(STRIPE),
                height: Dimension::Auto,
            },
            ..LayoutStyle::default()
        })
        .style(colored(Some(strong), None));
    let words = Element::text(part("-text"), text.clone()).layout(LayoutStyle {
        grow: 1.0,
        basis: Dimension::Px(cx.beside_text(TEXT_WIDTH / 2.0)),
        ..LayoutStyle::default()
    });
    Element::new(key, Role::Status)
        .named(text)
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            wrap: true,
            align_items: Align::Center,
            gap: cx.space(Space::Sm),
            padding: Edges::symmetric(cx.space(Space::Sm), cx.space(Space::Md) + STRIPE),
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(ground),
            foreground: Some(token(color::ON_SURFACE)),
            ..Style::default()
        })
        .child(stripe)
        .child(words)
}

fn centered(cx: &ViewCx, mut node: Node) -> Node {
    node.style = node.style.text_align(TextAlign::Center);
    node.layout.max_size.width = Dimension::Px(cx.beside_text(TEXT_WIDTH));
    node
}

/// What a list, a folder or a search shows while it has nothing to show: what is so (`title`), what to do about it
/// (`text`, may be empty) and maybe a picture (`icon`), in the middle of the place it is given. A button to begin with
/// is a child. The keys are `<key>-title` and `<key>-text`.
pub fn status_page<Msg>(
    cx: &ViewCx,
    key: &str,
    icon: Option<Element<Msg>>,
    title: impl Into<String>,
    text: impl Into<String>,
) -> Element<Msg> {
    let (title, text) = (title.into(), text.into());
    let part = |name: &str| NodeKey::joined(key, name);
    let title_text = heading(part("-title").as_str(), title.clone()).map_node(|node| centered(cx, node));
    let text = (!text.is_empty()).then(|| muted(part("-text").as_str(), text).map_node(|node| centered(cx, node)));
    Element::new(key, Role::Group)
        .named(title)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            align_items: Align::Center,
            justify: Justify::Center,
            gap: cx.space(Space::Md),
            padding: Edges::all(cx.space(Space::Lg)),
            grow: 1.0,
            ..LayoutStyle::default()
        })
        .with_children(icon)
        .child(title_text)
        .with_children(text)
}
