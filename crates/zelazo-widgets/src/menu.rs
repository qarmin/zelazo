use std::sync::Arc;

use zelazo_app::{Element, Handler, Key, KeyChord, Modifiers, Os, Space, ViewCx};
use zelazo_behavior::ensure_visible;
use zelazo_ir::{
    Align, CheckState, Dimension, Edges, EventKind, FlexDirection, ImageSource, Justify, Layer, LayoutStyle, NodeKey,
    Overflow, Position, Role, Size, State, Style, WritingDirection,
    tokens::{color, elevation, motion, radius},
};

use crate::{
    access_key::{plain_letter, position_of},
    icons::{Glyph, blank, glyph},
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
    pub icon: Option<ImageSource>,
    /// The letter that picks it while its menu is open.
    pub access_key: Option<char>,
    /// Whether what it turns on and off is on (a shown column, the key a list is sorted by); `None` for an item that
    /// only does something.
    pub checked: Option<bool>,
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
            access_key: None,
            checked: None,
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
    pub fn icon(mut self, source: impl Into<ImageSource>) -> Self {
        self.icon = Some(source.into());
        self
    }

    /// Turns something on and off: a mark before the label while it is on, told to a screen reader too. The items of
    /// the same menu keep an empty space of that size. Picking it only sends its message, the state is the application's.
    #[must_use]
    pub fn checked(mut self, on: bool) -> Self {
        self.checked = Some(on);
        self
    }

    /// The letter, underlined in the label, that picks the item (or opens its submenu) while its menu is open.
    #[must_use]
    pub fn access_key(mut self, letter: char) -> Self {
        self.access_key = Some(letter);
        self
    }

    /// The keys shown at the right end of the item, such as `Ctrl+S` (on a Mac it reads `Cmd+S`, see
    /// `KeyChord::label`); listening for them is the application's.
    #[must_use]
    pub fn shortcut(mut self, keys: impl Into<String>) -> Self {
        let keys = keys.into();
        self.shortcut = Some(match keys.parse::<KeyChord>() {
            Ok(chord) if Os::current() == Os::MacOs => chord.label(),
            _ => keys,
        });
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
/// focus among the items and a letter picks the item with that access key; a press anywhere outside or Escape sends `on_close`. The items fill with the theme's ghost
/// veil, clear at rest, so the one under the pointer or pressed shows on the menu's own fill.
pub fn context_menu<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    at: (f32, f32),
    items: impl IntoIterator<Item = impl Into<MenuItem>>,
    on_pick: impl Fn(usize) -> Msg + Send + Sync + 'static,
    on_close: Msg,
) -> Element<Msg> {
    context_menu_in(cx, key, (at, Layer::Popup), items, on_pick, on_close)
}

/// [`context_menu`] in the layer it is given.
pub(crate) fn context_menu_in<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    (at, layer): ((f32, f32), Layer),
    items: impl IntoIterator<Item = impl Into<MenuItem>>,
    on_pick: impl Fn(usize) -> Msg + Send + Sync + 'static,
    on_close: Msg,
) -> Element<Msg> {
    let escape = on_close.clone();
    let on_pick: Arc<dyn Fn(usize) -> Msg + Send + Sync> = Arc::new(on_pick);
    let items: Vec<MenuItem> = items.into_iter().map(Into::into).collect();
    let access_keys = access_keys(&items);
    let by_letter = Arc::clone(&on_pick);
    let place = |layout: &mut LayoutStyle| {
        layout.position = Position::Absolute;
        layout.inset = corner_at(cx, at);
    };
    let menu = menu_list(cx, key, &items, place, &on_pick)
        // Opened near an edge of the window, it moves in rather than out of sight.
        .kept_in_window()
        .layer(layer)
        .on_press_outside(on_close)
        .on_key(move |key, modifiers| {
            if key == Key::Escape {
                return Some(escape.clone());
            }
            picked_by(&access_keys, key, modifiers).map(|index| by_letter(index))
        });
    hung_at(cx, key, at, menu)
}

/// Where the corner a menu opens from is: at `at`, or in the box of [`hung_at`] where the text runs from the right.
pub(crate) fn corner_at(cx: &ViewCx, (x, y): (f32, f32)) -> Edges<Option<f32>> {
    let (top, left, right) = match cx.direction() {
        WritingDirection::Ltr => (y, Some(x), None),
        WritingDirection::Rtl => (0.0, None, Some(0.0)),
    };
    Edges {
        top: Some(top),
        left,
        right,
        bottom: None,
    }
}

/// Where the text runs from the right a menu opens to the left of `at`: it hangs on the end of a box of no height that
/// reaches there, because how wide the menu will be is not known here.
pub(crate) fn hung_at<Msg: 'static>(cx: &ViewCx, key: &str, (x, y): (f32, f32), menu: Element<Msg>) -> Element<Msg> {
    if cx.direction() == WritingDirection::Ltr {
        return menu;
    }
    Element::container(NodeKey::joined(key, "-hook"))
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(y),
                left: Some(0.0),
                right: None,
                bottom: None,
            },
            size: Size {
                width: Dimension::Px(x.max(0.0)),
                height: Dimension::Px(0.0),
            },
            ..LayoutStyle::default()
        })
        .child(menu)
}

/// The access keys of the items that can be picked now.
pub(crate) fn access_keys(items: &[MenuItem]) -> Vec<Option<char>> {
    items
        .iter()
        .map(|item| item.access_key.filter(|_| !item.disabled))
        .collect()
}

/// The item of an open menu a key picks by its letter.
pub(crate) fn picked_by(access_keys: &[Option<char>], key: Key, modifiers: Modifiers) -> Option<usize> {
    position_of(access_keys, plain_letter(key, modifiers)?)
}

/// The menu itself, neither placed nor with what closes it: a press outside means another thing for a menu bar's title.
pub(crate) fn menu_list<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    items: &[MenuItem],
    place: impl FnOnce(&mut LayoutStyle),
    on_pick: &Arc<dyn Fn(usize) -> Msg + Send + Sync>,
) -> Element<Msg> {
    panel(cx, &PanelKeys::top(key), items, place, &mut |index, _, row| {
        let pick = Arc::clone(on_pick);
        row.on_event(Handler::Map(Arc::new(move |_| Some(pick(index)))), EventKind::Press)
    })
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
    let columns = LeadColumns::of(items);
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
                checked: item.checked.map(CheckState::from),
                ..State::default()
            })
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(cx.line_box(ITEM_HEIGHT)),
                },
                direction: cx.row_direction(),
                padding: Edges::symmetric(0.0, cx.space(Space::Md)),
                align_items: Align::Center,
                justify: Justify::SpaceBetween,
                gap: cx.space(Space::Lg),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(style)
            .child(label_with_lead(cx, item_key.as_str(), item, columns))
            .with_children(item.shortcut.as_ref().map(|shortcut| {
                Element::text(NodeKey::joined(item_key.as_str(), "-shortcut"), shortcut.clone())
                    .style(colored(None, Some(color::ON_SURFACE_MUTED)))
            }));
        let row = if item.destructive { row.destructive() } else { row };
        let row = row.access_key(item.access_key.filter(|_| !item.disabled));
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

/// What stands before the labels of a menu, in every item when one of them has it.
#[derive(Clone, Copy)]
struct LeadColumns {
    marks: bool,
    icons: bool,
}

impl LeadColumns {
    fn of(items: &[MenuItem]) -> Self {
        Self {
            marks: items.iter().any(|item| item.checked.is_some()),
            icons: items.iter().any(|item| item.icon.is_some()),
        }
    }
}

/// The label of an item, after its mark and its icon (or, when another item of the menu has one, after an empty space as
/// large); they stay together at the start of the row.
fn label_with_lead<Msg: 'static>(cx: &ViewCx, item_key: &str, item: &MenuItem, columns: LeadColumns) -> Element<Msg> {
    let label = Element::text(NodeKey::joined(item_key, "-label"), item.label.clone());
    if !columns.marks && !columns.icons {
        return label;
    }
    let part = |name: &str| NodeKey::joined(item_key, name);
    let space = |name: &str| blank(part(name).as_str(), ICON_SIZE);
    let mark = columns.marks.then(|| match item.checked {
        Some(true) => glyph(part("-mark").as_str(), Glyph::Check, ICON_SIZE),
        _ => space("-mark-space"),
    });
    let icon = columns.icons.then(|| match &item.icon {
        Some(source) => Element::image(part("-icon"), source.clone()).layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(ICON_SIZE),
                height: Dimension::Px(ICON_SIZE),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        }),
        None => space("-icon-space"),
    });
    Element::new(part("-lead"), Role::Group)
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            align_items: Align::Center,
            gap: cx.space(Space::Sm),
            ..LayoutStyle::default()
        })
        .with_children(mark)
        .with_children(icon)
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
    let item_height = cx.line_box(ITEM_HEIGHT);
    let start = DIVIDER_SPAN * dividers as f32 + item_height * index as f32;
    let y = ensure_visible(
        cx.scroll(key).y,
        f64::from(start),
        f64::from(item_height),
        f64::from(content.height - 2.0 * PADDING),
        f64::from(shown.height - 2.0 * PADDING),
    );
    Some((index as u64, y))
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
