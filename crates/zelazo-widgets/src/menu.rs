use std::sync::Arc;

use zelazo_app::{Element, Handler, Key, Space, ViewCx};
use zelazo_behavior::ensure_visible;
use zelazo_ir::{
    Align, Dimension, Edges, EventKind, FlexDirection, Justify, Layer, LayoutStyle, NodeKey, Overflow, Position, Role,
    Size, State, Style,
    tokens::{color, elevation, motion, radius},
};

use crate::{
    layout::separator,
    style::{boxed, colored, token},
};

const ITEM_HEIGHT: f32 = 28.0;
const MIN_WIDTH: f32 = 180.0;

/// An entry of a menu: its label, and whether it can be picked now (a disabled one is muted and takes no press).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub label: String,
    pub disabled: bool,
    /// A line above it starts a group of items.
    pub divided: bool,
    /// The keys that do the same, shown at the right end (the application listens for them itself).
    pub shortcut: Option<String>,
    /// Picking it deletes or discards something; the explorer and agents treat it as needing care.
    pub destructive: bool,
    /// The items of the submenu it opens instead of being picked; shown by [`crate::nested_menu`] only.
    pub children: Vec<Self>,
    /// The image source drawn before the label (an application's icon in an "Open with" menu).
    pub icon: Option<String>,
}

impl MenuItem {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            disabled: false,
            divided: false,
            shortcut: None,
            destructive: false,
            children: Vec::new(),
            icon: None,
        }
    }

    /// Makes the item open a submenu of `children` (in a [`crate::nested_menu`]).
    #[must_use]
    pub fn submenu(mut self, children: impl IntoIterator<Item = impl Into<Self>>) -> Self {
        self.children = children.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A line above the item, between it and the group before it.
    #[must_use]
    pub fn divided(mut self) -> Self {
        self.divided = true;
        self
    }

    /// Marks the item as destructive (delete, discard), like `Element::destructive` on a button.
    #[must_use]
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// An image before the label, 16 px square; the items of the same menu without one keep an empty space of
    /// that size, so the labels line up.
    #[must_use]
    pub fn icon(mut self, source: impl Into<String>) -> Self {
        self.icon = Some(source.into());
        self
    }

    /// The keys shown at the right end of the item, such as `Ctrl+S`; listening for them is the application's.
    #[must_use]
    pub fn shortcut(mut self, keys: impl Into<String>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }
}

impl From<&str> for MenuItem {
    fn from(label: &str) -> Self {
        Self::new(label)
    }
}

impl From<String> for MenuItem {
    fn from(label: String) -> Self {
        Self::new(label)
    }
}

impl From<&String> for MenuItem {
    fn from(label: &String) -> Self {
        Self::new(label.clone())
    }
}
pub(crate) const PADDING: f32 = 4.0;
/// The side of an item's icon.
pub(crate) const ICON_SIZE: f32 = 16.0;
/// A divider line with its margins above and below.
const DIVIDER_SPAN: f32 = 1.0 + 2.0 * PADDING;

/// A menu at `at` (in the coordinates of the node it is a child of: where `on_context_menu` said the click was), in
/// the popup layer. Pressing an item, or Enter or Space on a focused one, sends `on_pick(index)`; Up and Down move the
/// focus among the items; a press anywhere outside or Escape sends `on_close`. The items fill with the theme's ghost
/// veil, clear at rest, so the one under the pointer or pressed shows on the menu's own fill.
pub fn context_menu<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    at: (f32, f32),
    items: impl IntoIterator<Item = impl Into<MenuItem>>,
    on_pick: impl Fn(usize) -> Msg + Send + Sync + 'static,
    on_close: Msg,
) -> Element<Msg> {
    let escape = on_close.clone();
    let on_pick: Arc<dyn Fn(usize) -> Msg + Send + Sync> = Arc::new(on_pick);
    let items: Vec<MenuItem> = items.into_iter().map(Into::into).collect();
    menu_list(cx, key, at, &items, &on_pick)
        .on_press_outside(on_close)
        .on_key(move |key, _| (key == Key::Escape).then(|| escape.clone()))
}

/// The menu itself, without what closes it: a press outside means another thing for a menu bar's title.
pub(crate) fn menu_list<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    at: (f32, f32),
    items: &[MenuItem],
    on_pick: &Arc<dyn Fn(usize) -> Msg + Send + Sync>,
) -> Element<Msg> {
    let keys = PanelKeys::top(key);
    let place = |layout: &mut LayoutStyle| {
        layout.position = Position::Absolute;
        layout.inset = Edges {
            top: Some(at.1),
            left: Some(at.0),
            right: None,
            bottom: None,
        };
    };
    panel(cx, &keys, items, place, &mut |index, _, row| {
        let pick = Arc::clone(on_pick);
        row.on_event(Handler::Map(Arc::new(move |_| Some(pick(index)))), EventKind::Press)
    })
    // Opened near an edge of the window, it moves in rather than out of sight.
    .kept_in_window()
}

/// The keys of one panel of a menu: the panel, its items and the lines between them.
pub(crate) struct PanelKeys {
    pub panel: String,
    pub item: String,
    pub divider: String,
}

impl PanelKeys {
    pub(crate) fn top(key: &str) -> Self {
        Self {
            panel: key.to_owned(),
            item: format!("{key}-item"),
            divider: format!("{key}-divider"),
        }
    }

    pub(crate) fn item(&self, index: usize) -> NodeKey {
        NodeKey::formatted(format_args!("{}-{index}", self.item))
    }
}

/// The box of a menu's items, in the popup layer, where `place` puts it; `decorate` gives each item what it does (the
/// state of a disabled one blocks its handlers).
pub(crate) fn panel<Msg: 'static>(
    cx: &ViewCx,
    keys: &PanelKeys,
    items: &[MenuItem],
    place: impl FnOnce(&mut LayoutStyle),
    decorate: &mut dyn FnMut(usize, &MenuItem, Element<Msg>) -> Element<Msg>,
) -> Element<Msg> {
    let veil = cx.theme().optional_color(&token(color::GHOST)).is_some();
    let icon_column = items.iter().any(|item| item.icon.is_some());
    let rows = items.iter().enumerate().flat_map(|(index, item)| {
        let line = (item.divided && index > 0).then(|| {
            separator(NodeKey::formatted(format_args!("{}-{index}", keys.divider)).as_str()).map_node(|mut node| {
                node.layout.margin = Edges::symmetric(PADDING, 0.0);
                node
            })
        });
        let style = Style {
            radius: Some(token(radius::SM)),
            ..match (veil, item.disabled) {
                (_, true) => colored(None, Some(color::ON_SURFACE_MUTED)),
                (true, false) => colored(Some(color::GHOST), None),
                (false, false) => Style::default(),
            }
        };
        let item_key = keys.item(index);
        let row = Element::new(item_key.clone(), Role::MenuItem)
            .named(item.label.clone())
            .state(State {
                disabled: item.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(ITEM_HEIGHT),
                },
                padding: Edges::symmetric(0.0, cx.space(Space::Md)),
                align_items: Align::Center,
                justify: Justify::SpaceBetween,
                gap: cx.space(Space::Lg),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(style)
            .child(label_with_icon(cx, item_key.as_str(), item, icon_column))
            .with_children(item.shortcut.as_ref().map(|shortcut| {
                Element::text(NodeKey::joined(item_key.as_str(), "-shortcut"), shortcut.clone())
                    .style(colored(None, Some(color::ON_SURFACE_MUTED)))
            }));
        let row = if item.destructive { row.destructive() } else { row };
        let row = decorate(index, item, row);
        line.into_iter().chain([row])
    });
    let rows: Vec<Element<Msg>> = rows.collect();
    let mut style = boxed(color::SURFACE, Some(color::BORDER), radius::SM);
    style.effects.elevation = Some(token(elevation::HIGH));
    style.effects.motion = Some(token(motion::QUICK));
    let mut layout = LayoutStyle {
        // As wide as its longest item, and no narrower than a usual menu.
        min_size: Size {
            width: Dimension::Px(MIN_WIDTH),
            height: Dimension::Auto,
        },
        direction: FlexDirection::Column,
        padding: Edges::all(PADDING),
        // taller than the window, it is cut to the window and the items scroll
        overflow_y: Overflow::Scroll,
        ..LayoutStyle::default()
    };
    place(&mut layout);
    let menu = Element::new(keys.panel.as_str(), Role::Menu)
        .layer(Layer::Popup)
        .layout(layout)
        .style(style)
        // The items are the focus targets; the menu only hears what closes it.
        .keeps_focus()
        .with_children(rows);
    match reveal_focused(cx, keys, items) {
        Some((request, y)) => menu.scroll_to(request, y),
        None => menu,
    }
}

/// The label of an item, after its icon (or, when another item of the menu has one, after an empty space as large);
/// the pair stays together at the left end of the row.
fn label_with_icon<Msg: 'static>(cx: &ViewCx, item_key: &str, item: &MenuItem, icon_column: bool) -> Element<Msg> {
    let label = Element::text(NodeKey::joined(item_key, "-label"), item.label.clone());
    let icon_layout = LayoutStyle {
        size: Size {
            width: Dimension::Px(ICON_SIZE),
            height: Dimension::Px(ICON_SIZE),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    };
    let icon = match &item.icon {
        Some(source) => Element::image(NodeKey::joined(item_key, "-icon"), source.clone()),
        None if icon_column => Element::container(NodeKey::joined(item_key, "-icon-space")),
        None => return label,
    };
    Element::new(NodeKey::joined(item_key, "-lead"), Role::Group)
        .layout(LayoutStyle {
            align_items: Align::Center,
            gap: cx.space(Space::Sm),
            ..LayoutStyle::default()
        })
        .child(icon.layout(icon_layout))
        .child(label)
}

/// The scroll offset at which the focused item shows whole, asked for again whenever the focus moves to another item,
/// so Up and Down reach items the window cut off; `None` while no item has focus or before the first layout.
fn reveal_focused(cx: &ViewCx, keys: &PanelKeys, items: &[MenuItem]) -> Option<(u64, f64)> {
    let focus = cx.focused()?.key;
    let index = (0..items.len()).find(|&index| keys.item(index).as_str() == focus)?;
    let key = keys.panel.as_str();
    let (shown, content) = (cx.viewport(key)?, cx.content(key)?);
    let dividers = items.iter().take(index + 1).skip(1).filter(|item| item.divided).count();
    let start = DIVIDER_SPAN * dividers as f32 + ITEM_HEIGHT * index as f32;
    let y = ensure_visible(
        cx.scroll(key).y,
        f64::from(start),
        f64::from(ITEM_HEIGHT),
        f64::from(content.height - 2.0 * PADDING),
        f64::from(shown.height - 2.0 * PADDING),
    );
    Some((index as u64, y))
}

#[cfg(test)]
mod tests {
    use zelazo_ir::NodeKey;

    use super::*;

    #[test]
    fn an_item_shows_its_shortcut_muted_at_its_right_end_and_keeps_its_label_as_name() {
        let cx = ViewCx::default();
        let items = [MenuItem::new("Save").shortcut("Ctrl+S"), MenuItem::new("Close")];
        let built = context_menu(&cx, "m", (0.0, 0.0), items, |index| index, 99).build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        let node = |key: &str| built.node.find(&NodeKey::new(key));
        let save = node("m-item-0").unwrap();
        assert_eq!(save.name, Some("Save".into()));
        assert_eq!(save.layout.justify, Justify::SpaceBetween);
        let keys = node("m-item-0-shortcut").unwrap();
        assert_eq!(
            keys.style.foreground.as_ref().map(zelazo_ir::Token::as_str),
            Some(color::ON_SURFACE_MUTED)
        );
        assert!(node("m-item-1-shortcut").is_none());
    }

    #[test]
    fn an_item_with_an_icon_draws_it_before_its_label() {
        let cx = ViewCx::default();
        let items = [MenuItem::new("Firefox").icon("app:firefox"), MenuItem::new("Other")];
        let built = context_menu(&cx, "m", (0.0, 0.0), items, |index| index, 99).build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        let lead = built.node.find(&NodeKey::new("m-item-0-lead")).unwrap();
        let keys: Vec<&str> = lead.children.iter().map(|child| child.key.as_str()).collect();
        assert_eq!(keys, ["m-item-0-icon", "m-item-0-label"]);
        assert_eq!(
            built.node.find(&NodeKey::new("m-item-0")).unwrap().name,
            Some("Firefox".into())
        );
        assert!(built.node.find(&NodeKey::new("m-item-1-icon")).is_none());
        let other = built.node.find(&NodeKey::new("m-item-1-lead")).unwrap();
        let keys: Vec<&str> = other.children.iter().map(|child| child.key.as_str()).collect();
        assert_eq!(keys, ["m-item-1-icon-space", "m-item-1-label"]);
        assert_eq!(other.children[0].layout.size, lead.children[0].layout.size);
    }

    #[test]
    fn a_menu_without_icons_has_no_icon_column() {
        let cx = ViewCx::default();
        let items = [MenuItem::new("Cut"), MenuItem::new("Copy")];
        let built = context_menu(&cx, "m", (0.0, 0.0), items, |index| index, 99).build();
        assert!(built.node.find(&NodeKey::new("m-item-0-lead")).is_none());
        assert!(built.node.find(&NodeKey::new("m-item-0-icon-space")).is_none());
        assert!(built.node.find(&NodeKey::new("m-item-0-label")).is_some());
    }

    #[test]
    fn a_destructive_item_marks_its_node() {
        let cx = ViewCx::default();
        let items = [MenuItem::new("Rename"), MenuItem::new("Delete").destructive()];
        let built = context_menu(&cx, "m", (0.0, 0.0), items, |index| index, 99).build();
        let node = |key: &str| built.node.find(&NodeKey::new(key)).unwrap();
        assert!(!node("m-item-0").destructive);
        assert!(node("m-item-1").destructive);
    }
}
