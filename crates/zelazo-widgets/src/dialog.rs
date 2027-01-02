use zelazo_app::{Element, Os, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, Justify, Layer, LayoutStyle, NodeKey, Overflow, Position, RevealFocus,
    Role, Size, Style,
    tokens::{color, elevation, radius},
};

use crate::{
    button::{ButtonKind, button},
    style::{boxed, token},
    text::heading,
};

pub const DIALOG_WIDTH: f32 = 340.0;

/// A modal dialog: a dimmed backdrop over the whole window with a card centred on it. The backdrop is on the `Modal`
/// layer, so it paints above everything, hides what is below it, and keyboard focus cannot leave it by tabbing.
/// The backdrop is keyed `{key}-backdrop`, the card `{key}` (a node with the `Dialog` role named after the title).
/// A card higher than the window ends at the window: the title and the last of `body` (the buttons) stay in reach and
/// what is between them scrolls, in a box keyed `{key}-body`. A part that gives way itself, one that may shrink
/// (`LayoutStyle::shrink`) and either scrolls or has a `min_size` height of 0, does so instead of that box: a row of tabs
/// stays above the page of the tab, which scrolls.
/// What closes it is the application's: `.on_key` on the returned backdrop hears Escape from anything inside it.
pub fn dialog<Msg>(cx: &ViewCx, key: &str, title: &str, body: impl IntoIterator<Item = Element<Msg>>) -> Element<Msg> {
    dialog_with_width(cx, key, title, DIALOG_WIDTH, body)
}

/// A [`dialog`] whose card is `width` wide, for a body that does not fit in [`DIALOG_WIDTH`] (a row of radio buttons, a
/// form with a long label), wider as the user's larger text is. In a narrower window the card is as wide as the window.
pub fn dialog_with_width<Msg>(
    cx: &ViewCx,
    key: &str,
    title: &str,
    width: f32,
    body: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
    let mut card_style = boxed(color::SURFACE, Some(color::BORDER), radius::MD);
    card_style.effects.elevation = Some(token(elevation::HIGH));
    let title_line = kept_whole(heading(NodeKey::joined(key, "-title").as_str(), title.to_owned()).ellipsis());
    let card = Element::new(key, Role::Dialog)
        .named(title.to_owned())
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Md),
            padding: Edges::all(cx.space(Space::Lg)),
            size: Size {
                width: Dimension::Px(cx.beside_text(width)),
                height: Dimension::Auto,
            },
            max_size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Percent(100.0),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(card_style)
        .child(title_line)
        .with_children(fitted_body(cx, key, body.into_iter().collect()));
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

/// The parts of a dialog under its title: all but the last (or the only one, or a last one that scrolls) in a box that scrolls when the window is
/// too low for them, unless one of them gives way by itself.
fn fitted_body<Msg>(cx: &ViewCx, key: &str, mut parts: Vec<Element<Msg>>) -> Vec<Element<Msg>> {
    let has_foot = parts.len() > 1 && !parts.last().is_some_and(|part| gives_way(&part.node().layout));
    let foot = if has_foot { parts.pop() } else { None };
    if parts.iter().any(|part| gives_way(&part.node().layout)) {
        let fit = |part: Element<Msg>| {
            if gives_way(&part.node().layout) {
                part
            } else {
                kept_whole(part)
            }
        };
        parts = parts.into_iter().map(fit).collect();
    } else if !parts.is_empty() {
        parts = vec![scrolled(cx, key, parts)];
    }
    parts.extend(foot.map(kept_whole));
    parts
}

fn gives_way(layout: &LayoutStyle) -> bool {
    let scrolls = matches!(layout.overflow_y, Overflow::Scroll | Overflow::ScrollHidden);
    layout.shrink > 0.0 && (scrolls || layout.min_size.height == Dimension::Px(0.0))
}

fn kept_whole<Msg>(part: Element<Msg>) -> Element<Msg> {
    part.map_node(|mut node| {
        node.layout.shrink = 0.0;
        node
    })
}

/// It reaches over the padding of the card, so that neither its scroll bar nor the focus ring of a field is on the
/// content or cut.
fn scrolled<Msg>(cx: &ViewCx, key: &str, parts: Vec<Element<Msg>>) -> Element<Msg> {
    let (gap, side) = (cx.space(Space::Md), cx.space(Space::Lg));
    Element::container(NodeKey::joined(key, "-body"))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap,
            padding: Edges::symmetric(gap / 2.0, side),
            margin: Edges::symmetric(-gap / 2.0, -side),
            grow: 1.0,
            overflow_y: Overflow::Scroll,
            ..LayoutStyle::default()
        })
        .reveals_focus(RevealFocus::Nearest)
        .with_children(parts.into_iter().map(kept_whole))
}

/// The standard buttons of a dialog, with their usual labels and looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogButton {
    Ok,
    Cancel,
    Yes,
    No,
    Save,
    Apply,
    Close,
    /// Throws the changes away: danger colored.
    Discard,
}

impl DialogButton {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Cancel => "Cancel",
            Self::Yes => "Yes",
            Self::No => "No",
            Self::Save => "Save",
            Self::Apply => "Apply",
            Self::Close => "Close",
            Self::Discard => "Discard",
        }
    }

    pub const fn kind(self) -> ButtonKind {
        match self {
            Self::Ok | Self::Yes | Self::Save | Self::Apply => ButtonKind::Primary,
            Self::Discard => ButtonKind::Danger,
            Self::Cancel | Self::No | Self::Close => ButtonKind::Secondary,
        }
    }

    const fn affirmative(self) -> bool {
        matches!(self, Self::Ok | Self::Yes | Self::Save | Self::Apply)
    }

    /// The key suffix of the button: `{key}-ok`, `{key}-cancel`.
    const fn id(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Cancel => "cancel",
            Self::Yes => "yes",
            Self::No => "no",
            Self::Save => "save",
            Self::Apply => "apply",
            Self::Close => "close",
            Self::Discard => "discard",
        }
    }
}

/// Whether the buttons that accept come before the ones that refuse (Windows, Android) or after them (macOS, GNOME).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonOrder {
    AffirmativeFirst,
    AffirmativeLast,
}

impl ButtonOrder {
    /// The order of the system the program runs on.
    pub const fn of_this_system() -> Self {
        match Os::current() {
            Os::Windows | Os::Android => Self::AffirmativeFirst,
            Os::Linux | Os::MacOs | Os::Web | Os::Other => Self::AffirmativeLast,
        }
    }
}

/// The row of buttons at the foot of a dialog: `buttons` in the order of [`ButtonOrder::of_this_system`] (`order`
/// overrides it), at the right edge, each keyed `{key}-ok`, `{key}-cancel` and so on and sending its message. Enter in a
/// one-line field of the dialog presses the first that accepts (`Element::takes_enter`), never `Discard`.
pub fn dialog_buttons<Msg: Clone>(
    cx: &ViewCx,
    key: &str,
    order: Option<ButtonOrder>,
    buttons: impl IntoIterator<Item = (DialogButton, Msg)>,
) -> Element<Msg> {
    dialog_buttons_labeled(cx, key, order, buttons, DialogButton::label)
}

/// What a button of [`dialog_buttons_labeled`] says; a string is one without an access key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogLabel {
    text: String,
    access_key: Option<char>,
}

impl DialogLabel {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            access_key: None,
        }
    }

    /// The letter that presses the button with Alt and is underlined in the label (`Element::access_key`).
    #[must_use]
    pub fn access_key(mut self, letter: impl Into<Option<char>>) -> Self {
        self.access_key = letter.into();
        self
    }
}

impl From<String> for DialogLabel {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

impl From<&str> for DialogLabel {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

/// [`dialog_buttons`] with the labels from `label` (a translation catalog) instead of the English ones, a string or a
/// [`DialogLabel`] with the letter of the button.
pub fn dialog_buttons_labeled<Msg: Clone, Label: Into<DialogLabel>>(
    cx: &ViewCx,
    key: &str,
    order: Option<ButtonOrder>,
    buttons: impl IntoIterator<Item = (DialogButton, Msg)>,
    label: impl Fn(DialogButton) -> Label,
) -> Element<Msg> {
    let order = order.unwrap_or_else(ButtonOrder::of_this_system);
    let mut buttons: Vec<_> = buttons.into_iter().collect();
    let first = order == ButtonOrder::AffirmativeFirst;
    let default = buttons
        .iter()
        .map(|&(which, _)| which)
        .find(|which| which.affirmative());
    buttons.sort_by_key(|(which, _)| which.affirmative() != first);
    Element::container(NodeKey::joined(key, "-buttons"))
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            gap: cx.space(Space::Sm),
            justify: Justify::End,
            ..LayoutStyle::default()
        })
        .with_children(buttons.into_iter().map(|(which, msg)| {
            let label: DialogLabel = label(which).into();
            let button = button(
                cx,
                NodeKey::joined(key, &format!("-{}", which.id())).as_str(),
                label.text,
            )
            .kind(which.kind())
            .on_press(msg)
            .access_key(label.access_key);
            if which == DialogButton::Discard {
                button.destructive()
            } else if Some(which) == default {
                button.takes_enter()
            } else {
                button
            }
        }))
}

#[cfg(test)]
mod tests {
    use zelazo_ir::{Layer, NodeMark};

    use super::*;
    use crate::text::muted;

    #[test]
    fn only_the_button_that_throws_work_away_is_marked_destructive() {
        let buttons = [(DialogButton::Discard, 0u8), (DialogButton::Cancel, 1)];
        let row = dialog_buttons(&ViewCx::default(), "d", Some(ButtonOrder::AffirmativeLast), buttons).build();
        let marked: Vec<bool> = row
            .node
            .children
            .iter()
            .map(|button| button.marks.contains(NodeMark::Destructive))
            .collect();
        assert_eq!(marked, [true, false]);
    }

    #[test]
    fn buttons_sort_by_the_order_of_the_system_and_keep_their_own_order_otherwise() {
        let cx = ViewCx::default();
        let keys = |order| {
            dialog_buttons(
                &cx,
                "d",
                Some(order),
                [
                    (DialogButton::Cancel, 0u8),
                    (DialogButton::Ok, 1),
                    (DialogButton::Discard, 2),
                ],
            )
            .build()
            .node
            .children
            .iter()
            .map(|child| child.key.as_str().to_owned())
            .collect::<Vec<_>>()
        };
        assert_eq!(keys(ButtonOrder::AffirmativeFirst), ["d-ok", "d-cancel", "d-discard"]);
        assert_eq!(keys(ButtonOrder::AffirmativeLast), ["d-cancel", "d-discard", "d-ok"]);
    }

    #[test]
    fn labeled_buttons_take_their_text_from_the_given_function() {
        let cx = ViewCx::default();
        let built = dialog_buttons_labeled(
            &cx,
            "d",
            Some(ButtonOrder::AffirmativeLast),
            [(DialogButton::Cancel, 0u8), (DialogButton::Ok, 1)],
            |which| format!("t-{}", which.id()),
        )
        .build();
        let names: Vec<_> = built.node.children.iter().map(|c| c.name.clone()).collect();
        assert_eq!(names, [Some("t-cancel".into()), Some("t-ok".into())]);
    }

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
        assert_eq!(children, ["confirm-title", "confirm-body"]);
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
