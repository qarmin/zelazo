use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, Justify, Layer, LayoutStyle, NodeKey, Position, Role, Size, Style,
    tokens::{color, elevation, radius},
};

use crate::{
    style::{boxed, token},
    text::heading,
};

pub const DIALOG_WIDTH: f32 = 340.0;

/// A modal dialog: a dimmed backdrop over the whole window with a card centred on it. The backdrop is on the `Modal`
/// layer, so it paints above everything, hides what is below it, and keyboard focus cannot leave it by tabbing.
/// The backdrop is keyed `{key}-backdrop`, the card `{key}` (a node with the `Dialog` role named after the title).
/// What closes it is the application's: `.on_key` on the returned backdrop hears Escape from anything inside it.
pub fn dialog<Msg>(cx: &ViewCx, key: &str, title: &str, body: impl IntoIterator<Item = Element<Msg>>) -> Element<Msg> {
    dialog_with_width(cx, key, title, DIALOG_WIDTH, body)
}

/// A [`dialog`] whose card is `width` wide, for a body that does not fit in [`DIALOG_WIDTH`] (a row of radio buttons, a
/// form with a long label).
pub fn dialog_with_width<Msg>(
    cx: &ViewCx,
    key: &str,
    title: &str,
    width: f32,
    body: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
    let mut card_style = boxed(color::SURFACE, Some(color::BORDER), radius::MD);
    card_style.effects.elevation = Some(token(elevation::HIGH));
    let card = Element::new(key, Role::Dialog)
        .named(title.to_owned())
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Md),
            padding: Edges::all(cx.space(Space::Lg)),
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(card_style)
        .child(heading(NodeKey::joined(key, "-title").as_str(), title.to_owned()))
        .with_children(body);
    Element::container(NodeKey::joined(key, "-backdrop"))
        .layer(Layer::Modal)
        // Never a Tab stop of its own, also when the application gives it a key handler.
        .keeps_focus()
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(0.0),
                right: Some(0.0),
                bottom: Some(0.0),
                left: Some(0.0),
            },
            justify: Justify::Center,
            align_items: Align::Center,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(token(color::SHADOW)),
            ..Style::default()
        })
        .child(card)
}

#[cfg(test)]
mod tests {
    use zelazo_ir::Layer;

    use super::*;
    use crate::text::muted;

    #[test]
    fn a_dialog_is_a_modal_backdrop_holding_a_named_card_with_its_title_and_body() {
        let cx = ViewCx::default();
        let built = dialog(
            &cx,
            "confirm",
            "Save changes?",
            [muted::<u8>("confirm-text", "This cannot be undone.")],
        )
        .build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        let backdrop = &built.node;
        assert_eq!(
            (backdrop.key.as_str(), backdrop.layer),
            ("confirm-backdrop", Layer::Modal)
        );
        assert_eq!(backdrop.layout.position, Position::Absolute);
        let card = backdrop.find(&NodeKey::new("confirm")).expect("card");
        assert_eq!(
            (card.role, card.name.clone()),
            (Role::Dialog, Some("Save changes?".into()))
        );
        let children: Vec<&str> = card.children.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(children, ["confirm-title", "confirm-text"]);
        assert_eq!(card.layout.size.width, Dimension::Px(DIALOG_WIDTH));
    }

    #[test]
    fn a_dialog_can_be_wider_than_the_default() {
        let cx = ViewCx::default();
        let built = dialog_with_width::<u8>(&cx, "wide", "Wide", 520.0, []).build();
        let card = built.node.find(&NodeKey::new("wide")).expect("card");
        assert_eq!(card.layout.size.width, Dimension::Px(520.0));
    }
}
