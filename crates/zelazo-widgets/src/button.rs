use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::tokens::{color, radius};
use zelazo_ir::{Align, Dimension, Edges, Justify, LayoutStyle, NodeKey, Role, State};

use crate::style::{boxed, colored};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonKind {
    /// The main action of a screen: accent colored.
    #[default]
    Primary,
    /// A normal action: raised neutral background with a border.
    Secondary,
    /// A quiet action with no background; under the pointer it lies on the theme's `color.ghost` veil, where the theme
    /// has one.
    Ghost,
    /// A destructive action (delete, discard): danger colored.
    Danger,
}

/// A push button. Configure it, then `build()` it or finish with `on_press(msg)`.
pub struct Button<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    label: String,
    kind: ButtonKind,
    disabled: bool,
}

pub fn button<'a>(cx: &'a ViewCx, key: &'a str, label: impl Into<String>) -> Button<'a> {
    Button {
        cx,
        key,
        label: label.into(),
        kind: ButtonKind::Primary,
        disabled: false,
    }
}

impl Button<'_> {
    #[must_use]
    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    #[must_use]
    pub fn primary(self) -> Self {
        self.kind(ButtonKind::Primary)
    }

    #[must_use]
    pub fn secondary(self) -> Self {
        self.kind(ButtonKind::Secondary)
    }

    #[must_use]
    pub fn ghost(self) -> Self {
        self.kind(ButtonKind::Ghost)
    }

    #[must_use]
    pub fn danger(self) -> Self {
        self.kind(ButtonKind::Danger)
    }

    /// A disabled button ignores events and takes the theme's `-disabled` colors.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn build<Msg>(self) -> Element<Msg> {
        let style = match self.kind {
            ButtonKind::Primary => filled(color::ACCENT, color::ON_ACCENT),
            ButtonKind::Danger => filled(color::DANGER, color::ON_DANGER),
            ButtonKind::Secondary => boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM),
            ButtonKind::Ghost => {
                let veil = zelazo_ir::Token::new(color::GHOST);
                let mut style = colored(None, Some(color::ON_SURFACE));
                if self.cx.theme().optional_color(&veil).is_some() {
                    style.fill = Some(veil);
                    style.radius = Some(zelazo_ir::Token::new(radius::SM));
                }
                style
            }
        };
        let sizes = self.cx.controls();
        let layout = LayoutStyle {
            padding: Edges::symmetric(sizes.padding_y, self.cx.space(Space::Md)),
            min_size: zelazo_ir::Size {
                width: Dimension::Auto,
                height: Dimension::Px(sizes.height),
            },
            justify: Justify::Center,
            align_items: Align::Center,
            ..LayoutStyle::default()
        };
        let label = Element::text(NodeKey::joined(self.key, "-label"), self.label.clone());
        Element::new(self.key, Role::Button)
            .named(self.label)
            .state(State {
                disabled: self.disabled,
                ..State::default()
            })
            .layout(layout)
            .style(style)
            .child(label)
    }

    pub fn on_press<Msg>(self, msg: Msg) -> Element<Msg> {
        self.build().on_press(msg)
    }
}

fn filled(fill: &'static str, foreground: &'static str) -> zelazo_ir::Style {
    let mut style = boxed(fill, None, radius::SM);
    style.foreground = Some(zelazo_ir::Token::new(foreground));
    style
}

#[cfg(test)]
mod tests {
    use zelazo_ir::{EventKind, Node};

    use super::*;

    fn built(button: Button<'_>) -> Node {
        let built = button.on_press(1u8).build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        built.node
    }

    #[test]
    fn a_primary_button_is_accent_colored_with_a_named_label_child() {
        let cx = ViewCx::default();
        let node = built(button(&cx, "save", "Save"));
        assert_eq!(node.role, Role::Button);
        assert_eq!(
            node.style.fill.as_ref().map(zelazo_ir::Token::as_str),
            Some(color::ACCENT)
        );
        assert_eq!(
            node.style.foreground.as_ref().map(zelazo_ir::Token::as_str),
            Some(color::ON_ACCENT)
        );
        assert_eq!(
            node.children.first().map(|child| child.key.as_str()),
            Some("save-label")
        );
        assert!(node.listens.contains(EventKind::Press));
        assert_eq!(node.layout.min_size.height, Dimension::Px(cx.controls().height));
    }

    #[test]
    fn kinds_pick_the_fill_and_border() {
        let cx = ViewCx::default();
        let secondary = built(button(&cx, "b", "B").secondary());
        assert_eq!(
            secondary.style.fill.as_ref().map(zelazo_ir::Token::as_str),
            Some(color::SURFACE_VARIANT)
        );
        assert_eq!(
            secondary.style.border.as_ref().map(zelazo_ir::Token::as_str),
            Some(color::BORDER)
        );
        let ghost = built(button(&cx, "g", "G").ghost());
        assert_eq!(
            ghost.style.fill.as_ref().map(zelazo_ir::Token::as_str),
            Some(color::GHOST),
            "the veil of the theme: nothing at rest, something under the pointer"
        );
        assert!(ghost.style.border.is_none());
        let danger = built(button(&cx, "d", "Delete").danger());
        assert_eq!(
            danger.style.fill.as_ref().map(zelazo_ir::Token::as_str),
            Some(color::DANGER)
        );
        assert_eq!(
            danger.style.foreground.as_ref().map(zelazo_ir::Token::as_str),
            Some(color::ON_DANGER)
        );

        let without_veil: String = include_str!("../../zelazo-theme/themes/dark.toml")
            .lines()
            .filter(|line| !line.starts_with("ghost"))
            .flat_map(|line| [line, "\n"])
            .collect();
        let plain = ViewCx::new(zelazo_theme::load(&without_veil).unwrap().theme);
        let bare = built(button(&plain, "g", "G").ghost());
        assert!(
            bare.style.fill.is_none(),
            "a theme without the veil keeps the ghost bare"
        );
    }

    #[test]
    fn a_disabled_button_is_flagged_and_keeps_its_tokens_for_the_theme_to_swap() {
        let cx = ViewCx::default();
        let node = built(button(&cx, "x", "X").disabled(true));
        assert!(node.state.disabled);
        assert_eq!(
            node.style.fill.as_ref().map(zelazo_ir::Token::as_str),
            Some(color::ACCENT)
        );
    }
}
