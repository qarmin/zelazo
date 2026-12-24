//! A button that opens a menu under it, alone or as the arrow beside an action (a split button).

use std::sync::Arc;

use zelazo_app::{Element, Handler, Key, ViewCx};
use zelazo_ir::{Corners, Dimension, EventKind, LayoutStyle, NodeKey, WritingDirection, tokens::color};

use crate::{
    button::{ButtonKind, button},
    direction::under,
    icons::{Glyph, glyph},
    menu::{MenuItem, PanelKeys, access_keys, panel, picked_by},
    style::token,
};

const ARROW: f32 = 14.0;
/// Between the action and the arrow of a split button.
const SEAM: f32 = 1.0;
/// Between the button and its menu.
const MENU_GAP: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuButtonInput {
    /// The button was pressed: open a closed menu, close an open one.
    Toggle,
    /// Enter, Space, Down or Up on the button: the focus goes into the menu.
    OpenByKey,
    /// Escape, or a press outside.
    Close,
    /// An item was picked.
    Pick(usize),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuButtonState {
    pub open: bool,
    /// The menu was opened from the keyboard, so the focus goes to its first item.
    pub by_key: bool,
}

impl MenuButtonState {
    /// Returns the item that was picked, if any; picking closes the menu.
    pub fn apply(&mut self, input: MenuButtonInput) -> Option<usize> {
        *self = match input {
            MenuButtonInput::Toggle => Self {
                open: !self.open,
                by_key: false,
            },
            MenuButtonInput::OpenByKey => Self {
                open: true,
                by_key: true,
            },
            MenuButtonInput::Close | MenuButtonInput::Pick(_) => Self::default(),
        };
        match input {
            MenuButtonInput::Pick(item) => Some(item),
            _ => None,
        }
    }
}

pub struct MenuButton<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    label: String,
    items: Vec<MenuItem>,
    state: MenuButtonState,
    kind: ButtonKind,
    disabled: bool,
    access_key: Option<char>,
}

/// A secondary button with an arrow that opens a menu of `items` under it (over it near the bottom of the window). Its
/// button is keyed `<key>-button`, the menu `<key>-menu`, an item `<key>-menu-item-<index>`. To choose a value that
/// stays shown take a `dropdown`; for a menu where the pointer is, `context_menu`.
pub fn menu_button<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    label: impl Into<String>,
    items: impl IntoIterator<Item = impl Into<MenuItem>>,
    state: MenuButtonState,
) -> MenuButton<'a> {
    MenuButton {
        cx,
        key,
        label: label.into(),
        items: items.into_iter().map(Into::into).collect(),
        state,
        kind: ButtonKind::Secondary,
        disabled: false,
        access_key: None,
    }
}

type Input<Msg> = Arc<dyn Fn(MenuButtonInput) -> Msg + Send + Sync>;

impl MenuButton<'_> {
    #[must_use]
    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    /// Neither the menu nor the action of a split button can be used, and an open menu is not shown.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Alt and `letter`, underlined in the label, open the menu; those of a split button do its action.
    #[must_use]
    pub fn access_key(mut self, letter: char) -> Self {
        self.access_key = Some(letter);
        self
    }

    /// Finishes a button that only opens the menu.
    pub fn on_input<Msg: Clone + Send + Sync + 'static>(
        self,
        on_input: impl Fn(MenuButtonInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let on_input: Input<Msg> = Arc::new(on_input);
        let trigger = button(self.cx, self.trigger_key(), self.label.clone())
            .kind(self.kind)
            .disabled(self.disabled)
            .build()
            .child(self.arrow());
        let trigger = trigger.map_node(|mut node| {
            node.layout.gap = self.cx.space(zelazo_app::Space::Sm);
            // The least width a button gives itself is that of its label alone.
            node.layout.min_size.width = Dimension::Auto;
            node
        });
        let trigger = trigger.access_key(self.access_key);
        let trigger = self.opens(trigger, &on_input);
        self.finish([trigger], &on_input)
    }

    /// Finishes a split button: the label is a button of its own (`<key>-action`) that sends `action`, and the arrow
    /// beside it, `menu_name` to a screen reader ("More ways to save"), opens the menu.
    pub fn split<Msg: Clone + Send + Sync + 'static>(
        self,
        action: Msg,
        menu_name: impl Into<String>,
        on_input: impl Fn(MenuButtonInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let on_input: Input<Msg> = Arc::new(on_input);
        let (start, end) = match self.cx.direction() {
            WritingDirection::Ltr => (Corners::LEFT, Corners::RIGHT),
            WritingDirection::Rtl => (Corners::RIGHT, Corners::LEFT),
        };
        let action = button(self.cx, NodeKey::joined(self.key, "-action"), self.label.clone())
            .kind(self.kind)
            .disabled(self.disabled)
            .on_press(action)
            .access_key(self.access_key);
        let action = if self.shows_menu() {
            let close = on_input(MenuButtonInput::Close);
            action.on_pointer_down(move |_| close.clone())
        } else {
            action
        };
        let arrow = button(self.cx, self.trigger_key(), menu_name)
            .kind(self.kind)
            .disabled(self.disabled)
            .icon_only(self.arrow());
        let arrow = self.opens(arrow, &on_input);
        self.finish([with_corners(action, start), with_corners(arrow, end)], &on_input)
    }

    fn trigger_key(&self) -> NodeKey {
        NodeKey::joined(self.key, "-button")
    }

    fn shows_menu(&self) -> bool {
        self.state.open && !self.disabled
    }

    fn arrow<Msg>(&self) -> Element<Msg> {
        let ink = match self.kind {
            ButtonKind::Primary => color::ON_ACCENT,
            ButtonKind::Danger => color::ON_DANGER,
            ButtonKind::Secondary | ButtonKind::Ghost => color::ON_SURFACE,
        };
        glyph(NodeKey::joined(self.key, "-arrow").as_str(), Glyph::ChevronDown, ARROW).map_node(|mut node| {
            for stroke in &mut node.children {
                stroke.style.foreground = Some(token(ink));
            }
            node
        })
    }

    /// The button that opens and closes the menu.
    fn opens<Msg: Clone + Send + Sync + 'static>(&self, trigger: Element<Msg>, on_input: &Input<Msg>) -> Element<Msg> {
        let open = self.shows_menu();
        let by_key = on_input(if open {
            MenuButtonInput::Close
        } else {
            MenuButtonInput::OpenByKey
        });
        trigger
            .map_node(|mut node| {
                node.state.expanded = Some(open);
                node
            })
            .on_press(on_input(MenuButtonInput::Toggle))
            .on_key(move |key, _| match key {
                Key::Enter | Key::Space => Some(by_key.clone()),
                Key::Down | Key::Up if !open => Some(by_key.clone()),
                _ => None,
            })
    }

    fn finish<Msg: Clone + Send + Sync + 'static>(
        &self,
        buttons: impl IntoIterator<Item = Element<Msg>>,
        on_input: &Input<Msg>,
    ) -> Element<Msg> {
        let root = Element::container(self.key)
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                gap: SEAM,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children(buttons);
        if !self.shows_menu() {
            return root;
        }
        let (escape, access_keys, by_letter) = (
            on_input(MenuButtonInput::Close),
            access_keys(&self.items),
            Arc::clone(on_input),
        );
        root.child(self.menu(on_input))
            .on_press_outside(on_input(MenuButtonInput::Close))
            .on_key(move |key, modifiers| {
                if key == Key::Escape {
                    return Some(escape.clone());
                }
                picked_by(&access_keys, key, modifiers).map(|item| by_letter(MenuButtonInput::Pick(item)))
            })
    }

    fn menu<Msg: Clone + Send + Sync + 'static>(&self, on_input: &Input<Msg>) -> Element<Msg> {
        let keys = PanelKeys::top(NodeKey::joined(self.key, "-menu").as_str());
        if self.state.by_key
            && let Some(first) = self.items.iter().position(|item| !item.disabled)
        {
            self.cx.focus_on_show(keys.item(first).as_str());
        }
        panel(self.cx, &keys, &self.items, |_| {}, &mut |index, _, row| {
            let picked = on_input(MenuButtonInput::Pick(index));
            row.on_event(Handler::Map(Arc::new(move |_| Some(picked.clone()))), EventKind::Press)
        })
        .anchored(under(self.cx, MENU_GAP).fit())
    }
}

fn with_corners<Msg>(element: Element<Msg>, corners: Corners) -> Element<Msg> {
    element.map_node(|mut node| {
        node.style.effects.corners = Some(corners);
        node
    })
}
