//! A header that shows or hides what is under it, like a section of a settings page.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Align, Dimension, Edges, FlexDirection, LayoutStyle, NodeKey, Role, Size, Style, tokens::motion};

use crate::{
    icons::{Glyph, glyph},
    style::{expanded, token},
};

const GLYPH: f32 = 16.0;
const INDENT: f32 = 18.0;
/// How far above its place the body starts as it appears.
const ENTER_DROP: f32 = 8.0;
/// The turn of the chevron of an open section: from right to down.
const OPEN_TURN: f32 = 90.0;

/// A header with a chevron and `title`; pressing it sends `toggle` (the application flips `open`), and while `open`
/// the `body` is shown under it, indented. The chevron turns and the body slides in from under the header.
pub fn collapsing<Msg: Clone + 'static>(
    cx: &ViewCx,
    key: &str,
    title: &str,
    open: bool,
    toggle: Msg,
    body: impl FnOnce() -> Element<Msg>,
) -> Element<Msg> {
    let header = Element::new(NodeKey::joined(key, "-header"), Role::Button)
        .named(title.to_owned())
        .layout(LayoutStyle {
            gap: cx.space(Space::Xs),
            align_items: Align::Center,
            padding: Edges::symmetric(cx.space(Space::Xs), 0.0),
            ..LayoutStyle::default()
        })
        .child(
            glyph(&format!("{key}-chevron"), Glyph::ChevronRight, GLYPH)
                .style(moving(Style::default().rotate(if open { OPEN_TURN } else { 0.0 }))),
        )
        .child(Element::text(NodeKey::joined(key, "-title"), title.to_owned()))
        .state(expanded(open))
        .on_press(toggle);
    let mut section = Element::container(key.to_owned())
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Xs),
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(header);
    if open {
        section = section.child(
            Element::container(NodeKey::joined(key, "-body"))
                .layout(LayoutStyle {
                    direction: FlexDirection::Column,
                    padding: Edges {
                        left: INDENT,
                        top: 0.0,
                        right: 0.0,
                        bottom: 0.0,
                    },
                    size: Size {
                        width: Dimension::Auto,
                        height: Dimension::Auto,
                    },
                    ..LayoutStyle::default()
                })
                .style(moving(Style::default().enter_from(0.0, -ENTER_DROP)))
                .child(body()),
        );
    }
    section
}

fn moving(mut style: Style) -> Style {
    style.effects.motion = Some(token(motion::QUICK));
    style
}
