//! A row of menus at the top of a window (File, Edit, ...). Pressing a title opens its menu under it and pressing it
//! again, anywhere outside or Escape closes it; while one is open, the pointer coming to another title opens that one,
//! and Left and Right go to the neighbouring menu; Down on a focused title opens its menu, Down again or Tab goes into it. The
//! application keeps which menu is open (`MenuBarState`).

use std::sync::Arc;

use zelazo_app::{Element, Key, Space, ViewCx};
use zelazo_ir::{LayoutStyle, NodeKey, Role, Shown};

use crate::{
    button::button,
    ext::ElementExt,
    menu::{MenuItem, menu_list},
};

/// A title and the items of its menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub title: String,
    pub items: Vec<MenuItem>,
}

impl Menu {
    pub fn new(title: impl Into<String>, items: impl IntoIterator<Item = impl Into<MenuItem>>) -> Self {
        Self {
            title: title.into(),
            items: items.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuBarInput {
    /// A title was pressed.
    Toggle(usize),
    /// The pointer came to a title (`over`) or left it.
    Hover {
        menu: usize,
        over: bool,
    },
    /// Left (`forward` false) or Right.
    Step {
        forward: bool,
    },
    Close,
    Pick {
        menu: usize,
        item: usize,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuBarState {
    pub open: Option<usize>,
}

impl MenuBarState {
    /// Takes an input for a bar of `count` menus; returns the menu and the item picked, when one was.
    pub fn apply(&mut self, input: MenuBarInput, count: usize) -> Option<(usize, usize)> {
        match input {
            MenuBarInput::Toggle(menu) => {
                self.open = (self.open != Some(menu) && menu < count).then_some(menu);
            }
            MenuBarInput::Hover { menu, over } => {
                if over && self.open.is_some() && menu < count {
                    self.open = Some(menu);
                }
            }
            MenuBarInput::Step { forward } => {
                if let Some(open) = self.open.filter(|_| count > 0) {
                    self.open = Some(if forward {
                        (open + 1) % count
                    } else {
                        (open + count - 1) % count
                    });
                }
            }
            MenuBarInput::Close => self.open = None,
            MenuBarInput::Pick { menu, item } => {
                self.open = None;
                return Some((menu, item));
            }
        }
        None
    }
}

/// The bar of `menus`, each title keyed `<key>-<index>` and its open menu `<key>-<index>-menu` with items
/// `<key>-<index>-menu-item-<item>`.
pub fn menu_bar<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    menus: &[Menu],
    state: MenuBarState,
    on_input: impl Fn(MenuBarInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let on_input: Arc<dyn Fn(MenuBarInput) -> Msg + Send + Sync> = Arc::new(on_input);
    let titles = menus.iter().enumerate().map(|(index, menu)| {
        let open = state.open == Some(index);
        let title_key = NodeKey::formatted(format_args!("{key}-{index}"));
        let hover = Arc::clone(&on_input);
        let title = button(cx, title_key.as_str(), menu.title.clone())
            .ghost()
            .build()
            .map_node(|mut node| {
                node.state.expanded = Some(open);
                node
            })
            .on_press(on_input(MenuBarInput::Toggle(index)))
            .on_hover(move |over| hover(MenuBarInput::Hover { menu: index, over }));
        // Down opens a closed menu from the keyboard; Tab then goes on into its items.
        let opens = on_input(MenuBarInput::Toggle(index));
        let title = title.on_key(move |key, _| (key == Key::Down && !open).then(|| opens.clone()));
        if !open {
            return Element::container(NodeKey::joined(title_key.as_str(), "-slot")).child(title);
        }
        // The open menu's title keeps the look of one under the pointer.
        let slot =
            Element::container(NodeKey::joined(title_key.as_str(), "-slot")).child(title.shown_as(Shown::Hovered));
        let pick = Arc::clone(&on_input);
        let on_pick: Arc<dyn Fn(usize) -> Msg + Send + Sync> =
            Arc::new(move |item| pick(MenuBarInput::Pick { menu: index, item }));
        let list = menu_list(
            cx,
            NodeKey::joined(title_key.as_str(), "-menu").as_str(),
            (0.0, cx.controls().height),
            &menu.items,
            &on_pick,
        );
        let escape = on_input(MenuBarInput::Close);
        // The title is inside what a press outside means here, so pressing it again closes the menu once.
        slot.child(list)
            .on_press_outside(on_input(MenuBarInput::Close))
            .on_key(move |key, _| (key == Key::Escape).then(|| escape.clone()))
    });
    let (left, right) = (
        on_input(MenuBarInput::Step { forward: false }),
        on_input(MenuBarInput::Step { forward: true }),
    );
    let any_open = state.open.is_some();
    Element::new(key, Role::MenuBar)
        .layout(LayoutStyle {
            gap: cx.space(Space::Xs),
            ..LayoutStyle::default()
        })
        .keeps_focus()
        .on_key(move |key, _| match key {
            Key::Left if any_open => Some(left.clone()),
            Key::Right if any_open => Some(right.clone()),
            _ => None,
        })
        .with_children(titles)
}

#[cfg(test)]
#[path = "menu_bar_tests.rs"]
mod tests;
