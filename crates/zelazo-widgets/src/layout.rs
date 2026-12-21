use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Display, Edges, FlexDirection, Grid, LayoutStyle, NodeKey, Role, Style, Track,
    tokens::{color, elevation, radius, typography},
};

use crate::style::{boxed, token};

/// Children stacked top to bottom with `gap` between them; they stretch to the full width.
pub fn column<Msg>(
    cx: &ViewCx,
    key: &str,
    gap: Space,
    children: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
    let layout = LayoutStyle {
        direction: FlexDirection::Column,
        gap: cx.space(gap),
        ..LayoutStyle::default()
    };
    Element::container(key).layout(layout).with_children(children)
}

/// Children side by side with `gap` between them, centred vertically; from the right in a right-to-left subtree
/// (`ViewCx::directed`).
pub fn row<Msg>(cx: &ViewCx, key: &str, gap: Space, children: impl IntoIterator<Item = Element<Msg>>) -> Element<Msg> {
    let layout = LayoutStyle {
        direction: cx.row_direction(),
        gap: cx.space(gap),
        align_items: Align::Center,
        ..LayoutStyle::default()
    };
    Element::container(key).layout(layout).with_children(children)
}

/// A [`row`] that starts a new line when its children do not fit the width, instead of pushing them out of its box.
pub fn row_wrap<Msg>(
    cx: &ViewCx,
    key: &str,
    gap: Space,
    children: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
    let layout = LayoutStyle {
        direction: cx.row_direction(),
        wrap: true,
        gap: cx.space(gap),
        align_items: Align::Center,
        ..LayoutStyle::default()
    };
    Element::container(key).layout(layout).with_children(children)
}

/// Children in the tracks of `columns`, row after row, `gap` apart both ways; a child picks its own cells with
/// `grid_column` and `grid_row` in its layout.
pub fn grid<Msg>(
    cx: &ViewCx,
    key: &str,
    columns: impl IntoIterator<Item = Track>,
    gap: Space,
    children: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
    let layout = LayoutStyle {
        display: Display::Grid,
        grid: Grid {
            columns: columns.into_iter().collect(),
            ..Grid::default()
        }
        .into(),
        gap: cx.space(gap),
        ..LayoutStyle::default()
    };
    Element::container(key).layout(layout).with_children(children)
}

/// A raised panel: filled, bordered, rounded, with room inside and its children stacked.
pub fn card<Msg>(cx: &ViewCx, key: &str, children: impl IntoIterator<Item = Element<Msg>>) -> Element<Msg> {
    let layout = LayoutStyle {
        direction: FlexDirection::Column,
        gap: cx.space(Space::Md),
        padding: Edges::all(cx.space(Space::Lg)),
        ..LayoutStyle::default()
    };
    let mut style = boxed(color::SURFACE, Some(color::BORDER), radius::MD);
    style.effects.elevation = Some(token(elevation::LOW));
    Element::container(key)
        .layout(layout)
        .style(style)
        .with_children(children)
}

/// A titled frame around related controls, flat (no fill or shadow) so it can sit inside a card: the title is the
/// group's accessible name, and the children are stacked under it.
pub fn group_box<Msg>(
    cx: &ViewCx,
    key: &str,
    title: &str,
    children: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
    let heading = Element::text(NodeKey::joined(key, "-title"), title.to_owned()).style(Style {
        foreground: Some(token(color::ON_SURFACE_MUTED)),
        typography: Some(token(typography::CAPTION)),
        ..Style::default()
    });
    let layout = LayoutStyle {
        direction: FlexDirection::Column,
        gap: cx.space(Space::Sm),
        padding: Edges::all(cx.space(Space::Md)),
        ..LayoutStyle::default()
    };
    Element::container(key)
        .named(title.to_owned())
        .layout(layout)
        .style(Style {
            border: Some(token(color::BORDER)),
            radius: Some(token(radius::MD)),
            ..Style::default()
        })
        .child(heading)
        .with_children(children)
}

/// Takes all the space the siblings leave, pushing them apart (for example a button to the right edge of a row).
pub fn spacer<Msg>(key: &str) -> Element<Msg> {
    Element::container(key).layout(LayoutStyle {
        grow: 1.0,
        ..LayoutStyle::default()
    })
}

/// A one pixel rule across the container.
pub fn separator<Msg>(key: &str) -> Element<Msg> {
    let layout = LayoutStyle {
        size: zelazo_ir::Size {
            width: Dimension::Auto,
            height: Dimension::Px(1.0),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    };
    Element::new(key, Role::Separator)
        .layout(layout)
        .style(boxed(color::BORDER, None, radius::SM))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_group_box_is_named_by_its_title_and_holds_the_title_first() {
        let cx = ViewCx::default();
        let built = group_box::<u8>(&cx, "g", "Options", [Element::text("a", "x")]).build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        assert_eq!(built.node.name, Some("Options".into()));
        assert_eq!(built.node.children.len(), 2);
    }

    use zelazo_ir::{Node, NodeKey};

    use super::*;

    fn build(element: Element<u8>) -> Node {
        let built = element.build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        built.node
    }

    #[test]
    fn column_and_row_take_their_gap_from_the_theme() {
        let cx = ViewCx::default();
        let column_node = build(column(
            &cx,
            "c",
            Space::Lg,
            [Element::container("a"), Element::container("b")],
        ));
        assert_eq!(
            (column_node.layout.direction, column_node.layout.gap.to_bits()),
            (FlexDirection::Column, 16.0f32.to_bits())
        );
        let row_node = build(row(&cx, "r", Space::Xs, [Element::container("a")]));
        assert_eq!(
            (
                row_node.layout.direction,
                row_node.layout.align_items,
                row_node.layout.gap.to_bits()
            ),
            (FlexDirection::Row, Align::Center, 4.0f32.to_bits())
        );
        assert_eq!(column_node.children.len(), 2);
    }

    #[test]
    fn a_card_is_a_styled_padded_column() {
        let cx = ViewCx::default();
        let node = build(card(&cx, "card", [Element::container("inner")]));
        assert_eq!(node.layout.padding.top.to_bits(), 16.0f32.to_bits());
        assert_eq!(
            node.style.fill.as_ref().map(zelazo_ir::Token::as_str),
            Some(color::SURFACE)
        );
        assert_eq!(
            node.style.effects.elevation.as_ref().map(zelazo_ir::Token::as_str),
            Some(elevation::LOW)
        );
        assert!(node.find(&NodeKey::new("inner")).is_some());
    }

    #[test]
    fn spacer_grows_and_separator_is_a_thin_labelled_rule() {
        let spacer_node = build(spacer("s"));
        assert_eq!(spacer_node.layout.grow.to_bits(), 1.0f32.to_bits());
        let rule = build(separator("rule"));
        assert_eq!(
            (rule.role, rule.layout.size.height),
            (Role::Separator, Dimension::Px(1.0))
        );
    }
}
