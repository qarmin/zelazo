//! A short word or a count in a colored pill: a state in a table, the number of unread messages on a button.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, Justify, LayoutStyle, NodeKey, Position, Role, Size,
    tokens::{color, radius, typography},
};

use crate::{
    direction::sides,
    style::{boxed, token},
};

const HEIGHT: f32 = 18.0;
/// How far a badge on a corner stands out of what it marks.
const OVERHANG: f32 = 6.0;
/// The most a count shows before it says only that there are more.
const COUNT_MAX: u32 = 99;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeKind {
    #[default]
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
    Info,
}

impl BadgeKind {
    pub(crate) const fn colors(self) -> (&'static str, &'static str) {
        match self {
            Self::Neutral => (color::SURFACE_VARIANT, color::ON_SURFACE),
            Self::Accent => (color::ACCENT, color::ON_ACCENT),
            Self::Success => (color::SUCCESS, color::ON_SUCCESS),
            Self::Warning => (color::WARNING, color::ON_WARNING),
            Self::Danger => (color::DANGER, color::ON_DANGER),
            Self::Info => (color::INFO, color::ON_INFO),
        }
    }
}

/// As wide as its text; one that may hold a long name gets a `max_width` and then ends in an ellipsis.
pub fn badge<Msg>(cx: &ViewCx, key: &str, text: impl Into<String>, kind: BadgeKind) -> Element<Msg> {
    let text = text.into();
    let (fill, ink) = kind.colors();
    let border = (kind == BadgeKind::Neutral).then_some(color::BORDER);
    let mut style = boxed(fill, border, radius::FULL);
    style.foreground = Some(token(ink));
    style.typography = Some(token(typography::CAPTION));
    Element::new(key, Role::Label)
        .named(text.clone())
        .layout(LayoutStyle {
            padding: Edges::symmetric(0.0, cx.space(Space::Sm)),
            min_size: Size {
                width: Dimension::Px(HEIGHT),
                height: Dimension::Px(HEIGHT),
            },
            justify: Justify::Center,
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(style)
        .child(Element::text(NodeKey::joined(key, "-text"), text).ellipsis())
}

/// `child` with a count on its upper corner (`<key>-count`), `99+` past 99; nothing at zero. `name` tells a screen
/// reader what is counted, such as `3 unread`.
pub fn with_count<Msg>(
    cx: &ViewCx,
    key: &str,
    child: Element<Msg>,
    count: u32,
    name: impl Into<String>,
) -> Element<Msg> {
    let holder = Element::container(key)
        .layout(LayoutStyle {
            // As wide as `child` in a column too, so that the count stays on its corner.
            direction: FlexDirection::Column,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(child);
    if count == 0 {
        return holder;
    }
    let shown = if count > COUNT_MAX {
        format!("{COUNT_MAX}+")
    } else {
        count.to_string()
    };
    let mark = badge(cx, &format!("{key}-count"), shown, BadgeKind::Danger)
        .named(name.into())
        .overhangs()
        .map_node(|mut node| {
            node.layout.position = Position::Absolute;
            node.layout.inset.top = Some(-OVERHANG);
            (node.layout.inset.left, node.layout.inset.right) = sides(cx, None, Some(-OVERHANG));
            node.layout.padding = Edges::symmetric(0.0, cx.space(Space::Xs));
            node
        });
    holder.child(mark)
}

#[cfg(test)]
mod tests {
    use zelazo_ir::{Primitive, TextContent};

    use super::*;

    fn shown(count: u32) -> Option<String> {
        let cx = ViewCx::default();
        let node = with_count(&cx, "b", Element::<()>::container("b-box"), count, "unread")
            .build()
            .node;
        node.find(&NodeKey::new("b-count-text"))
            .and_then(|text| match &text.kind {
                Primitive::Text(TextContent::Literal(text)) => Some(text.clone()),
                _ => None,
            })
    }

    #[test]
    fn a_count_shows_up_to_99_and_nothing_at_zero() {
        assert_eq!(shown(0), None);
        assert_eq!(shown(7).as_deref(), Some("7"));
        assert_eq!(shown(99).as_deref(), Some("99"));
        assert_eq!(shown(1200).as_deref(), Some("99+"));
    }
}
