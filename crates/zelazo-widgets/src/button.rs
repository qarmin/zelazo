use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Align, CheckState, Dimension, Edges, Justify, LayoutStyle, NodeKey, Role, State, TextAlign, TextOverflow,
    tokens::{color, radius, typography},
};

use crate::style::{boxed, veiled};

/// The height of a [`Button::compact`].
const COMPACT: f32 = 22.0;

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
    key: NodeKey,
    label: String,
    kind: ButtonKind,
    disabled: bool,
    align: TextAlign,
    ellipsis: bool,
    compact: bool,
    toggled: Option<bool>,
}

pub fn button(cx: &ViewCx, key: impl Into<NodeKey>, label: impl Into<String>) -> Button<'_> {
    Button {
        cx,
        key: key.into(),
        label: label.into(),
        kind: ButtonKind::Primary,
        disabled: false,
        align: TextAlign::Center,
        ellipsis: false,
        compact: false,
        toggled: None,
    }
}

impl Button<'_> {
    /// Lets the button shrink below its label, which then ends in an ellipsis. By default a button never gets smaller
    /// than its whole label (its container clips, scrolls or wraps instead), because a button that shows only "..."
    /// tells the user nothing about what it does.
    #[must_use]
    pub fn ellipsis(mut self) -> Self {
        self.ellipsis = true;
        self
    }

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

    /// Only as high as a line of text with a little room, for a button in a row of a list or in the head of a section,
    /// where one of the theme's `space.control_height` would not fit. Not for a touch screen: it is too low for a finger.
    #[must_use]
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// What the button is laid out with: its height, and the room above and below and beside its label.
    fn sizes(&self) -> (f32, f32, f32) {
        let sizes = self.cx.controls();
        if self.compact {
            (self.cx.line_box(COMPACT), 0.0, self.cx.space(Space::Sm))
        } else {
            (sizes.height, sizes.padding_y, self.cx.space(Space::Md))
        }
    }

    /// A disabled button ignores events and takes the theme's `-disabled` colors.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A button that stays on until it is pressed again, such as shuffle in a player or bold in an editor: while `on` it
    /// lies on the color of what is selected, and a screen reader is told of both. The label names what is on or off and
    /// stays the same. A primary button would look as if it were on, so it becomes a secondary one.
    #[must_use]
    pub fn toggled(mut self, on: bool) -> Self {
        self.toggled = Some(on);
        if self.kind == ButtonKind::Primary {
            self.kind = ButtonKind::Secondary;
        }
        self
    }

    /// Where the label (and the icon before it) sits in the button: centered by default; `Start` or `End` make the
    /// label fill the button's width and take that edge, for a button that a panel stretches (a sidebar entry, a menu
    /// row).
    #[must_use]
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    pub fn build<Msg>(self) -> Element<Msg> {
        self.assemble(None)
    }

    /// The button with `icon` before its label; finish it with `.on_press(..)` of the element. The button is named
    /// after its label, so a screen reader and a test find it by text as before.
    pub fn with_icon<Msg>(self, icon: Element<Msg>) -> Element<Msg> {
        self.assemble(Some(icon))
    }

    /// A square button that shows only `icon`, as a toolbar does; the label is the accessible name, so a screen reader
    /// and a test still find it by text, and the application adds a tooltip when the icon needs explaining.
    pub fn icon_only<Msg>(self, icon: Element<Msg>) -> Element<Msg> {
        let (height, ..) = self.sizes();
        self.assemble_with(Some(icon), true).map_node(|mut node| {
            node.layout.min_size.width = Dimension::Px(height);
            node
        })
    }

    fn assemble<Msg>(self, icon: Option<Element<Msg>>) -> Element<Msg> {
        self.assemble_with(icon, false)
    }

    fn assemble_with<Msg>(self, icon: Option<Element<Msg>>, icon_only: bool) -> Element<Msg> {
        let style = match self.kind {
            // Selected, the colors of the surface are those of a selected row.
            _ if self.toggled == Some(true) => boxed(color::SURFACE, None, radius::SM),
            ButtonKind::Primary => filled(color::ACCENT, color::ON_ACCENT),
            ButtonKind::Danger => filled(color::DANGER, color::ON_DANGER),
            ButtonKind::Secondary => boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM),
            ButtonKind::Ghost => {
                let mut style = veiled(self.cx);
                style.foreground = Some(zelazo_ir::Token::new(color::ON_SURFACE));
                style
            }
        };
        let (height, above, beside) = self.sizes();
        let layout = LayoutStyle {
            direction: self.cx.row_direction(),
            padding: if icon_only {
                Edges::all(above)
            } else {
                Edges::symmetric(above, beside)
            },
            min_size: zelazo_ir::Size {
                width: Dimension::Auto,
                height: Dimension::Px(height),
            },
            justify: match self.align {
                TextAlign::Center => Justify::Center,
                TextAlign::Start => Justify::Start,
                TextAlign::End => Justify::End,
            },
            align_items: Align::Center,
            gap: if icon.is_some() { self.cx.space(Space::Sm) } else { 0.0 },
            ..LayoutStyle::default()
        };
        let mut style = style;
        let mut grow = 0.0;
        if self.align != TextAlign::Center {
            grow = 1.0;
            style = style.text_align(self.align);
        }
        let (label_min, label_overflow, shrink) = if self.ellipsis {
            (Dimension::Px(0.0), TextOverflow::Ellipsis, 1.0)
        } else {
            (Dimension::Auto, TextOverflow::Visible, 0.0)
        };
        let label = Element::text(NodeKey::joined(self.key.as_str(), "-label"), self.label.clone())
            .layout(LayoutStyle {
                grow,
                shrink,
                min_size: zelazo_ir::Size {
                    width: label_min,
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            })
            .style(zelazo_ir::Style::default().text_overflow(label_overflow));
        let mut layout = LayoutStyle { shrink, ..layout };
        if !self.ellipsis && !icon_only && icon.is_none() {
            // Also in a column, which stretches the button: its box is never narrower than the whole label.
            let whole = self.cx.text_width(&self.label, typography::BODY);
            if let Some(text) = whole {
                layout.min_size.width = Dimension::Px(text + 2.0 * beside);
            }
        }
        if self.disabled {
            style.effects.opacity = Some(DISABLED_OPACITY_PERCENT);
        }
        let node = Element::new(self.key, Role::Button)
            .named(self.label)
            .state(State {
                disabled: self.disabled,
                checked: self.toggled.map(CheckState::from),
                selected: self.toggled == Some(true),
                ..State::default()
            })
            .layout(layout)
            .style(style)
            .with_children(icon);
        if icon_only { node } else { node.child(label) }
    }

    pub fn on_press<Msg>(self, msg: Msg) -> Element<Msg> {
        self.build().on_press(msg)
    }
}

/// A disabled button is drawn faded, so it reads as inactive even in a ghost style that has no fill.
const DISABLED_OPACITY_PERCENT: u8 = 40;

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
    fn a_compact_button_is_a_line_high_and_no_wider_than_its_label_needs() {
        let cx = ViewCx::default();
        let low = built(button(&cx, "stage", "Stage").compact());
        assert_eq!(low.layout.min_size.height, Dimension::Px(COMPACT));
        assert_eq!(low.layout.padding, Edges::symmetric(0.0, cx.space(Space::Sm)));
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
    fn a_toggled_button_says_so_and_lies_on_the_color_of_a_selection() {
        let cx = ViewCx::default();
        let node = |on| built(button(&cx, "bold", "Bold").toggled(on));
        let (on, off) = (node(true), node(false));
        assert_eq!(
            (on.state.checked, off.state.checked),
            (Some(CheckState::On), Some(CheckState::Off))
        );
        assert!(on.state.selected && !off.state.selected);
        let fill = |node: &Node| node.style.fill.as_ref().map(|fill| fill.as_str().to_owned());
        assert_eq!(fill(&on).as_deref(), Some(color::SURFACE));
        assert_eq!(fill(&off).as_deref(), Some(color::SURFACE_VARIANT));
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

    #[test]
    fn an_icon_comes_before_the_label_and_the_name_stays_the_label() {
        let cx = ViewCx::default();
        let icon = Element::<u8>::new("save-icon", Role::Image);
        let node = button(&cx, "save", "Save").with_icon(icon).on_press(1u8).build().node;
        let keys: Vec<&str> = node.children.iter().map(|child| child.key.as_str()).collect();
        assert_eq!(keys, ["save-icon", "save-label"]);
        assert_eq!(node.name, Some("Save".into()));
        assert!(node.layout.gap > 0.0);
    }

    #[test]
    fn a_start_aligned_button_lets_its_label_fill_the_width_from_the_left() {
        let cx = ViewCx::default();
        let node = built(button(&cx, "entry", "Entry").align(TextAlign::Start));
        assert_eq!(node.layout.justify, Justify::Start);
        assert_eq!(node.children.first().map(|label| label.layout.grow), Some(1.0));
    }

    #[test]
    fn an_icon_only_button_has_just_the_icon_and_is_named_after_its_label() {
        let cx = ViewCx::default();
        let icon = Element::container("back-icon");
        let built = button(&cx, "back", "Back")
            .ghost()
            .icon_only::<u8>(icon)
            .on_press(1u8)
            .build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        let node = built.node;
        assert_eq!(node.role, Role::Button);
        assert_eq!(node.name, Some("Back".into()));
        let keys: Vec<&str> = node.children.iter().map(|child| child.key.as_str()).collect();
        assert_eq!(keys, ["back-icon"]);
        assert!(node.listens.contains(EventKind::Press));
        assert_eq!(node.layout.min_size.width, Dimension::Px(cx.controls().height));
    }
}
