//! A row of menus at the top of a window (File, Edit, ...). Pressing a title opens its menu under it and pressing it
//! again, anywhere outside or Escape closes it; while one is open, the pointer coming to another title opens that one,
//! and Left and Right go to the neighbouring menu. From anywhere in the window Alt with the access key of a menu opens
//! it and F10 or Alt alone opens the first and closes what is open (once a menu has such a key), with the focus on its first item; Down on a focused title opens its menu, Down again or Tab goes into it. The
//! application keeps which menu is open (`MenuBarState`).

use std::sync::Arc;

use zelazo_app::{Element, Key, Modifiers, Space, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, NodeKey, Role, Shown};

use crate::{
    access_key::{alt_letter, position_of},
    button::button,
    direction::{onward_and_back_keys, under},
    ext::ElementExt,
    menu::{MenuItem, access_keys, menu_list, picked_by},
};

/// A title and the items of its menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub title: String,
    pub items: Vec<MenuItem>,
    /// The letter that opens the menu with Alt.
    pub access_key: Option<char>,
}

impl Menu {
    pub fn new(title: impl Into<String>, items: impl IntoIterator<Item = impl Into<MenuItem>>) -> Self {
        Self {
            title: title.into(),
            items: items.into_iter().map(Into::into).collect(),
            access_key: None,
        }
    }

    /// The letter, underlined in the title, that opens the menu with Alt from anywhere in the window. A shortcut the
    /// application listens for on a node after the bar wins over it.
    #[must_use]
    pub fn access_key(mut self, letter: char) -> Self {
        self.access_key = Some(letter);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuBarInput {
    /// A title was pressed.
    Toggle(usize),
    /// Its access key, F10 or Alt alone was pressed.
    OpenByKey(usize),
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
    /// The open menu was opened from the keyboard, so the focus goes to its first item.
    pub by_key: bool,
}

impl MenuBarState {
    /// Takes an input for a bar of `count` menus; returns the menu and the item picked, when one was.
    pub fn apply(&mut self, input: MenuBarInput, count: usize) -> Option<(usize, usize)> {
        match input {
            MenuBarInput::Toggle(menu) => {
                self.open = (self.open != Some(menu) && menu < count).then_some(menu);
                self.by_key = false;
            }
            MenuBarInput::OpenByKey(menu) if menu < count => {
                self.open = Some(menu);
                self.by_key = true;
            }
            MenuBarInput::OpenByKey(_) => {}
            MenuBarInput::Hover { menu, over } => {
                if over && self.open.is_some_and(|open| open != menu) && menu < count {
                    self.open = Some(menu);
                    self.by_key = false;
                }
            }
            MenuBarInput::Step { forward } => {
                if let Some(open) = self.open.filter(|_| count > 0) {
                    self.open = Some(if forward {
                        (open + 1) % count
                    } else {
                        (open + count - 1) % count
                    });
                    self.by_key = true;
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
    // The menu hangs on this box, so it is never lower than the title in it.
    let slot = |title_key: &NodeKey| {
        Element::container(NodeKey::joined(title_key.as_str(), "-slot")).map_node(|mut node| {
            node.layout.min_size.height = Dimension::Px(cx.controls().height);
            node
        })
    };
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
            .on_hover(move |over| hover(MenuBarInput::Hover { menu: index, over }))
            .access_key(menu.access_key);
        // Down opens a closed menu from the keyboard; Tab then goes on into its items.
        let opens = on_input(MenuBarInput::Toggle(index));
        let title = title.on_key(move |key, _| (key == Key::Down && !open).then(|| opens.clone()));
        if !open {
            return slot(&title_key).child(title);
        }
        // The open menu's title keeps the look of one under the pointer.
        if state.by_key {
            let first = menu.items.iter().position(|item| !item.disabled);
            cx.focus_on_show(
                first
                    .map_or(title_key.as_str().to_owned(), |item| {
                        format!("{key}-{index}-menu-item-{item}")
                    })
                    .as_str(),
            );
        }
        let (pick, by_letter) = (Arc::clone(&on_input), Arc::clone(&on_input));
        let access_keys = access_keys(&menu.items);
        let on_pick: Arc<dyn Fn(usize) -> Msg + Send + Sync> =
            Arc::new(move |item| pick(MenuBarInput::Pick { menu: index, item }));
        let list = menu_list(
            cx,
            NodeKey::joined(title_key.as_str(), "-menu").as_str(),
            &menu.items,
            |_| {},
            &on_pick,
        )
        .anchored(under(cx, 0.0).fit());
        let escape = on_input(MenuBarInput::Close);
        // The title is inside what a press outside means here, so pressing it again closes the menu once.
        slot(&title_key)
            .child(title.shown_as(Shown::Hovered))
            .child(list)
            .on_press_outside(on_input(MenuBarInput::Close))
            .on_key(move |key, modifiers| {
                if key == Key::Escape {
                    return Some(escape.clone());
                }
                let item = picked_by(&access_keys, key, modifiers)?;
                Some(by_letter(MenuBarInput::Pick { menu: index, item }))
            })
    });
    let (back, forward) = (
        on_input(MenuBarInput::Step { forward: false }),
        on_input(MenuBarInput::Step { forward: true }),
    );
    let (onward_key, back_key) = onward_and_back_keys(cx);
    let any_open = state.open.is_some();
    let titles: Vec<Element<Msg>> = titles.collect();
    let bar = Element::new(key, Role::MenuBar)
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            gap: cx.space(Space::Xs),
            ..LayoutStyle::default()
        })
        .keeps_focus()
        .on_key(move |key, _| match key {
            _ if !any_open => None,
            _ if key == back_key => Some(back.clone()),
            _ if key == onward_key => Some(forward.clone()),
            _ => None,
        })
        .with_children(titles);
    let menu_keys: Vec<Option<char>> = menus.iter().map(|menu| menu.access_key).collect();
    if menu_keys.iter().all(Option::is_none) {
        return bar;
    }
    bar.on_shortcut(move |key, modifiers| match key {
        Key::F(10) | Key::Alt if modifiers == Modifiers::NONE => Some(on_input(if any_open {
            MenuBarInput::Close
        } else {
            MenuBarInput::OpenByKey(0)
        })),
        _ => {
            let menu = position_of(&menu_keys, alt_letter(key, modifiers)?)?;
            Some(on_input(MenuBarInput::OpenByKey(menu)))
        }
    })
}

#[cfg(test)]
#[path = "menu_bar_tests.rs"]
mod tests;
