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
}

impl MenuItem {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            disabled: false,
            divided: false,
            shortcut: None,
            destructive: false,
        }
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
const PADDING: f32 = 4.0;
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
    let veil = cx.theme().optional_color(&token(color::GHOST)).is_some();
    let rows = items.iter().enumerate().flat_map(|(index, item)| {
        let line = (item.divided && index > 0).then(|| {
            separator(NodeKey::formatted(format_args!("{key}-divider-{index}")).as_str()).map_node(|mut node| {
                node.layout.margin = Edges::symmetric(PADDING, 0.0);
                node
            })
        });
        let pick = Arc::clone(on_pick);
        let style = Style {
            radius: Some(token(radius::SM)),
            ..match (veil, item.disabled) {
                (_, true) => colored(None, Some(color::ON_SURFACE_MUTED)),
                (true, false) => colored(Some(color::GHOST), None),
                (false, false) => Style::default(),
            }
        };
        let row = Element::new(NodeKey::formatted(format_args!("{key}-item-{index}")), Role::MenuItem)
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
            .child(Element::text(
                NodeKey::formatted(format_args!("{key}-item-{index}-label")),
                item.label.clone(),
            ))
            .with_children(item.shortcut.as_ref().map(|keys| {
                Element::text(
                    NodeKey::formatted(format_args!("{key}-item-{index}-shortcut")),
                    keys.clone(),
                )
                .style(colored(None, Some(color::ON_SURFACE_MUTED)))
            }))
            .on_event(Handler::Map(Arc::new(move |_| Some(pick(index)))), EventKind::Press);
        let row = if item.destructive { row.destructive() } else { row };
        line.into_iter().chain([row])
    });
    let mut style = boxed(color::SURFACE, Some(color::BORDER), radius::SM);
    style.effects.elevation = Some(token(elevation::HIGH));
    style.effects.motion = Some(token(motion::QUICK));
    let menu = Element::new(key, Role::Menu)
        .layer(Layer::Popup)
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(at.1),
                left: Some(at.0),
                right: None,
                bottom: None,
            },
            // As wide as its longest item, and no narrower than a usual menu.
            min_size: Size {
                width: Dimension::Px(MIN_WIDTH),
                height: Dimension::Auto,
            },
            direction: FlexDirection::Column,
            padding: Edges::all(PADDING),
            // taller than the window, `kept_in_window` cuts it to the window and the items scroll
            overflow_y: Overflow::Scroll,
            ..LayoutStyle::default()
        })
        .style(style)
        // The items are the focus targets; the menu only hears what closes it.
        .keeps_focus()
        // Opened near an edge of the window, it moves in rather than out of sight.
        .kept_in_window()
        .with_children(rows);
    match reveal_focused(cx, key, items) {
        Some((request, y)) => menu.scroll_to(request, y),
        None => menu,
    }
}

/// The scroll offset at which the focused item shows whole, asked for again whenever the focus moves to another item,
/// so Up and Down reach items the window cut off; `None` while no item has focus or before the first layout.
fn reveal_focused(cx: &ViewCx, key: &str, items: &[MenuItem]) -> Option<(u64, f64)> {
    let focus = cx.focused()?.key;
    let index =
        (0..items.len()).find(|index| NodeKey::formatted(format_args!("{key}-item-{index}")).as_str() == focus)?;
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
    fn a_destructive_item_marks_its_node() {
        let cx = ViewCx::default();
        let items = [MenuItem::new("Rename"), MenuItem::new("Delete").destructive()];
        let built = context_menu(&cx, "m", (0.0, 0.0), items, |index| index, 99).build();
        let node = |key: &str| built.node.find(&NodeKey::new(key)).unwrap();
        assert!(!node("m-item-0").destructive);
        assert!(node("m-item-1").destructive);
    }
}
