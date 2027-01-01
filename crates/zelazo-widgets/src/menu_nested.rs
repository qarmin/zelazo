//! A context menu whose items can open submenus beside them.

use std::sync::Arc;

use zelazo_app::{Element, Handler, Key, Modifiers, ViewCx};
use zelazo_ir::{Anchor, AnchorAlign, AnchorSide, EventKind, LayoutStyle, NodeKey, Position, State};

use crate::{
    direction::{onward, onward_and_back_keys, sides},
    icons::glyph,
    menu::{MenuItem, PADDING, PanelKeys, access_keys, corner_at, hung_at, panel, picked_by},
};

const CHEVRON: f32 = 14.0;

/// What a [`nested_menu`] asks of its application, which keeps the path of the open submenus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuInput {
    /// An item without a submenu was picked: its index in each menu on the way, from the top.
    Pick(Vec<usize>),
    /// The submenus open now: the item that opened each, from the top; empty for none.
    Open(Vec<usize>),
    /// A press outside, or Escape in the top menu.
    Close,
}

/// A menu at `at` like [`crate::context_menu`], where an item with [`MenuItem::submenu`] opens its submenu beside
/// it instead of being picked: when the pointer comes onto it, when it is pressed, or with Right, Enter or Space
/// while it has focus (the focus then moves into the submenu). `open` is the path the last [`MenuInput::Open`]
/// gave. Left or Escape in a submenu closes it and gives the focus back to its item; the pointer or the focus on an
/// item of a menu closes the submenus deeper than that menu.
pub fn nested_menu<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    at: (f32, f32),
    items: &[MenuItem],
    open: &[usize],
    on: impl Fn(MenuInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let on: Arc<dyn Fn(MenuInput) -> Msg + Send + Sync> = Arc::new(on);
    if let Some(back) = focus_lost_with_submenu(cx, key, items, open) {
        cx.focus_on_show(back.as_str());
    }
    let tree = Tree { key, open, on: &on };
    let place = |layout: &mut LayoutStyle| {
        layout.position = Position::Absolute;
        layout.inset = corner_at(cx, at);
    };
    let close = on(MenuInput::Close);
    let by_letter = tree.by_letter(&[], items);
    let menu = tree
        .level(cx, &[], items, place)
        .kept_in_window()
        .on_press_outside(close.clone())
        .on_key(move |key, modifiers| match key {
            Key::Escape => Some(close.clone()),
            _ => by_letter(key, modifiers),
        });
    hung_at(cx, key, at, menu)
}

struct Tree<'a, Msg> {
    key: &'a str,
    open: &'a [usize],
    on: &'a Arc<dyn Fn(MenuInput) -> Msg + Send + Sync>,
}

impl<Msg: Clone + Send + Sync + 'static> Tree<'_, Msg> {
    /// The panel of the menu reached through `path` (empty for the top one) and the open submenu inside it.
    fn level(
        &self,
        cx: &ViewCx,
        path: &[usize],
        items: &[MenuItem],
        place: impl FnOnce(&mut LayoutStyle),
    ) -> Element<Msg> {
        let keys = panel_keys(self.key, path);
        let open_here = self.open.get(..path.len()) == Some(path);
        let opened = open_here.then(|| self.open.get(path.len()).copied()).flatten();
        panel(cx, &keys, items, place, &mut |index, item, row| {
            // The keys went past the item whose submenu is open.
            let row = if opened.is_some_and(|opened| opened != index) && !item.disabled {
                row.on_focus((self.on)(MenuInput::Open(path.to_vec())))
            } else {
                row
            };
            if item.children.is_empty() || item.disabled {
                return self.leaf(row, path, index);
            }
            let row = self.parent(cx, row, &keys, path, index);
            if opened == Some(index) {
                let submenu = self.submenu(cx, path, (index, items.len()), &item.children, &keys.item(index));
                row.child(submenu)
            } else {
                row
            }
        })
    }

    fn leaf(&self, row: Element<Msg>, menu_path: &[usize], index: usize) -> Element<Msg> {
        let shows_deeper = self.open.len() > menu_path.len() && self.open.starts_with(menu_path);
        let close_deeper = shows_deeper.then(|| (self.on)(MenuInput::Open(menu_path.to_vec())));
        let pick = (self.on)(MenuInput::Pick(joined(menu_path, index)));
        row.on_event(Handler::Map(Arc::new(move |_| Some(pick.clone()))), EventKind::Press)
            .on_event(
                Handler::Map(Arc::new(move |data| match data {
                    zelazo_app::EventData::Hover(true) => close_deeper.clone(),
                    _ => None,
                })),
                EventKind::Hover,
            )
    }

    fn parent(
        &self,
        cx: &ViewCx,
        row: Element<Msg>,
        keys: &PanelKeys,
        menu_path: &[usize],
        index: usize,
    ) -> Element<Msg> {
        let path = joined(menu_path, index);
        let is_open = self.open.starts_with(&path);
        let opens = (self.on)(MenuInput::Open(path));
        let (pressed, by_key) = (opens.clone(), opens.clone());
        // A press never closes a submenu, which the pointer has opened before it comes.
        let toggles = if is_open {
            (self.on)(MenuInput::Open(menu_path.to_vec()))
        } else {
            opens.clone()
        };
        let hovered = (!is_open).then_some(opens);
        let (onward_key, _) = onward_and_back_keys(cx);
        let chevron = glyph(
            NodeKey::joined(keys.item(index).as_str(), "-chevron").as_str(),
            onward(cx),
            CHEVRON,
        );
        row.child(chevron)
            .map_node(|mut node| {
                node.state = State {
                    expanded: Some(is_open),
                    ..node.state
                };
                node
            })
            .on_event(Handler::Map(Arc::new(move |_| Some(pressed.clone()))), EventKind::Press)
            .on_event(
                Handler::Map(Arc::new(move |data| match data {
                    zelazo_app::EventData::Hover(true) => hovered.clone(),
                    _ => None,
                })),
                EventKind::Hover,
            )
            .on_key(move |key, _| (key == onward_key).then(|| by_key.clone()))
            .on_expand(toggles)
    }

    fn submenu(
        &self,
        cx: &ViewCx,
        menu_path: &[usize],
        (index, count): (usize, usize),
        items: &[MenuItem],
        item_key: &NodeKey,
    ) -> Element<Msg> {
        let path = joined(menu_path, index);
        // The focus was on the item when its submenu opened from the keyboard (or a press), or on another item of the
        // same menu when its access key opened it: it goes in.
        let siblings = panel_keys(self.key, menu_path);
        let entered = cx.focused().is_some_and(|focus| {
            focus.key == item_key.as_str()
                || (!cx.is_hovered(item_key.as_str())
                    && (0..count).any(|sibling| siblings.item(sibling).as_str() == focus.key))
        });
        if entered && let Some(first) = items.iter().position(|item| !item.disabled) {
            cx.focus_on_show(panel_keys(self.key, &path).item(first).as_str());
        }
        let back = (self.on)(MenuInput::Open(menu_path.to_vec()));
        let (_, back_key) = onward_and_back_keys(cx);
        let (_, beside) = sides(cx, AnchorSide::Left, AnchorSide::Right);
        let anchor = Anchor::new(beside)
            .align(AnchorAlign::Start)
            .gap(PADDING)
            .bridge()
            .fit();
        let by_letter = self.by_letter(&path, items);
        self.level(cx, &path, items, |_| {})
            .anchored(anchor)
            .on_key(move |key, modifiers| match key {
                Key::Escape => Some(back.clone()),
                _ if key == back_key => Some(back.clone()),
                _ => by_letter(key, modifiers),
            })
    }

    /// What the access key of an item of the menu at `path` does: it picks the item or opens its submenu.
    fn by_letter(
        &self,
        path: &[usize],
        items: &[MenuItem],
    ) -> impl Fn(Key, Modifiers) -> Option<Msg> + Send + Sync + 'static {
        let access_keys = access_keys(items);
        let opens: Vec<bool> = items.iter().map(|item| !item.children.is_empty()).collect();
        let (on, path) = (Arc::clone(self.on), path.to_vec());
        move |key, modifiers| {
            let index = picked_by(&access_keys, key, modifiers)?;
            let path = joined(&path, index);
            Some(on(if opens.get(index) == Some(&true) {
                MenuInput::Open(path)
            } else {
                MenuInput::Pick(path)
            }))
        }
    }
}

fn joined(path: &[usize], index: usize) -> Vec<usize> {
    let mut joined = Vec::with_capacity(path.len() + 1);
    joined.extend_from_slice(path);
    joined.push(index);
    joined
}

fn panel_keys(key: &str, path: &[usize]) -> PanelKeys {
    if path.is_empty() {
        return PanelKeys::top(key);
    }
    let joined = path.iter().map(usize::to_string).collect::<Vec<_>>().join("-");
    PanelKeys {
        panel: format!("{key}-menu-{joined}"),
        item: format!("{key}-item-{joined}"),
        divider: format!("{key}-divider-{joined}"),
    }
}

/// The item to give the focus back to when the focused item is in a submenu that is no longer open: the deepest
/// item on its way that still shows.
fn focus_lost_with_submenu(cx: &ViewCx, key: &str, items: &[MenuItem], open: &[usize]) -> Option<NodeKey> {
    let focus = cx.focused()?.key;
    let path = find_item(key, items, &mut Vec::new(), focus)?;
    // The item `depth` deep shows when the submenus on its way are open.
    let shown = |depth: usize| path.get(..depth - 1).is_some_and(|way| open.starts_with(way));
    if shown(path.len()) {
        return None;
    }
    let depth = (1..path.len()).rev().find(|&depth| shown(depth))?;
    let (index, way) = path.get(..depth)?.split_last()?;
    Some(panel_keys(key, way).item(*index))
}

fn find_item(key: &str, items: &[MenuItem], path: &mut Vec<usize>, focus: &str) -> Option<Vec<usize>> {
    let keys = panel_keys(key, path);
    for (index, item) in items.iter().enumerate() {
        if keys.item(index).as_str() == focus {
            let mut found = path.clone();
            found.push(index);
            return Some(found);
        }
        if !item.children.is_empty() {
            path.push(index);
            let found = find_item(key, &item.children, path, focus);
            path.pop();
            if found.is_some() {
                return found;
            }
        }
    }
    None
}
