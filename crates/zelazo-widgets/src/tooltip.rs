use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Anchor, AnchorSide, Dimension, Edges, FlexDirection, Layer, LayoutStyle, NodeKey, Role, Size, Style,
    tokens::{color, elevation, motion, radius, typography},
};

use crate::style::{boxed, token};

const TOOLTIP_HEIGHT: f32 = 24.0;
const GAP: f32 = 4.0;
/// How long the pointer rests on a control before its hint shows: a pointer passing over shows nothing.
pub const TOOLTIP_DELAY_MS: u64 = 500;

/// `element` (whose key is `key`) with a short hint under it once the pointer has rested on it for
/// [`TOOLTIP_DELAY_MS`], or while the keyboard has moved the focus to it, above everything else.
pub fn with_tooltip<Msg>(cx: &ViewCx, key: &str, element: Element<Msg>, text: impl Into<String>) -> Element<Msg> {
    let text = text.into();
    let mut wrapper = Element::container(NodeKey::joined(key, "-tooltip-anchor"))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            ..LayoutStyle::default()
        })
        .child(element.map_node(|mut node| {
            node.description = Some(Box::new(text.clone().into()));
            node
        }));
    if cx.hovered_for(key, TOOLTIP_DELAY_MS) || cx.shows_focus_on(key) {
        let mut style = boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM);
        style.effects.elevation = Some(token(elevation::LOW));
        style.effects.motion = Some(token(motion::QUICK));
        wrapper = wrapper.child(
            Element::new(NodeKey::joined(key, "-tooltip"), Role::Tooltip)
                .layer(Layer::Tooltip)
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Auto,
                        height: Dimension::Px(TOOLTIP_HEIGHT),
                    },
                    padding: Edges::symmetric(0.0, cx.space(Space::Sm)),
                    align_items: zelazo_ir::Align::Center,
                    ..LayoutStyle::default()
                })
                .style(style)
                // Under the element, or over it near the bottom of the window.
                .anchored(Anchor::new(AnchorSide::Bottom).gap(GAP))
                .child(Element::text(NodeKey::joined(key, "-tooltip-text"), text).style(Style {
                    typography: Some(token(typography::CAPTION)),
                    ..Style::default()
                })),
        );
    }
    wrapper
}
