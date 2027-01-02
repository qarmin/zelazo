use std::{collections::BTreeMap, ops::Range};

use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};
use zelazo_ir::{FocusPlace, Interaction, Node, NodeKey, Value};

use crate::{runtime::ToldInView, scroll_request::AppliedScroll};

pub const UI_FORMAT: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
/// Offsets are f64: a list of millions of rows is scrolled by whole pixels hundreds of millions of pixels down.
pub struct ScrollOffset {
    pub x: f64,
    pub y: f64,
}

/// Caret and selection anchor as byte offsets; the selection is the range between them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextCursor {
    pub caret: usize,
    pub anchor: usize,
}

/// Text an input method is composing in the focused text field: shown at the caret, not yet part of the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composition {
    pub key: NodeKey,
    pub text: String,
    /// The input method's own cursor as byte offsets into `text`: a caret where empty, else the active segment.
    pub cursor: Range<usize>,
}

/// What had the focus before it went into a menu or a modal, and whether its ring showed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Borrowed {
    pub(crate) key: NodeKey,
    pub(crate) visible: bool,
    /// The menu or modal that has it now.
    pub(crate) by: NodeKey,
    pub(crate) menu: bool,
}

/// State the framework keeps for the UI (focus, hover, scroll, carets) by node key, so it survives every rebuild
/// of the view and every hot patch. The application's own state never holds any of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiStore {
    pub format: u32,
    pub focus: Option<NodeKey>,
    /// Whether the focus ring shows; a click focuses without it (see `Runtime::focus_by_pointer`).
    #[serde(default)]
    pub focus_visible: bool,
    pub hover: Option<NodeKey>,
    /// The innermost node with a scroll bar the pointer is in (`Interaction::scroller`).
    #[serde(skip)]
    pub scroller: Option<NodeKey>,
    pub pressed: Option<NodeKey>,
    pub scroll: BTreeMap<NodeKey, ScrollOffset>,
    pub text: BTreeMap<NodeKey, TextCursor>,
    /// The last scroll request applied per node (see `Element::scroll_to`); not part of the saved format.
    #[serde(skip)]
    pub(crate) scroll_requests: BTreeMap<NodeKey, AppliedScroll>,
    /// How many times the focus went to another node or to none: a change of focus between two frames shows here
    /// even when it came back to the same node. Also counted when the safe area changes while a node has the focus.
    #[serde(skip)]
    pub focus_moves: u64,
    /// Where Tab goes on from while nothing has the focus: where it was when its node was disabled, hidden or gone, or
    /// what was pressed and could not take it.
    #[serde(skip)]
    pub lost_focus: Option<FocusPlace>,
    /// Nodes a view asked to bring into sight (`ViewCx::reveal_on_show`), until the next frame does.
    #[serde(skip)]
    pub reveals: Vec<NodeKey>,
    /// Where the nodes with a named content were in each (`ViewCx::scroll_place`).
    #[serde(default)]
    pub(crate) places: crate::scroll_places::ScrollPlaces,
    /// The nodes a view keeps at their end (`ViewCx::keep_at_end`).
    #[serde(skip)]
    pub(crate) ends: crate::ends::Ends,
    /// The rows of the lists that hold them in view (`ViewCx::hold_rows`).
    #[serde(skip)]
    pub(crate) held_rows: std::sync::Arc<BTreeMap<NodeKey, crate::held_rows::Held>>,
    /// The nodes that start at their right or bottom end (`ViewCx::scrolls_with_text`, a reversed row or column).
    #[serde(skip)]
    pub(crate) far_starts: crate::far_start::FarStarts,
    /// The text field whose caret stands where typing or deleting left it (`ViewCx::is_typing_in`).
    #[serde(skip)]
    pub typed_in: Option<NodeKey>,
    /// The text field whose whole text is selected by Ctrl+A, which moves no text out of sight (`ViewCx::is_all_selected`).
    #[serde(skip)]
    pub selected_all: Option<NodeKey>,
    /// Where selected text dragged over the window would go: the field and the byte of its value.
    #[serde(skip)]
    pub text_drop: Option<(NodeKey, usize)>,
    /// Gone with the next key press of the input method, so not part of the saved format either.
    #[serde(skip)]
    pub composition: Option<Composition>,
    /// When (on the application's clock) the pointer came to the hovered node.
    #[serde(skip)]
    pub hover_since_ms: u64,
    #[serde(skip)]
    pub(crate) hints: crate::hints::Hints,
    /// Where the pointer is over the hovered node, in that node's coordinates.
    #[serde(skip)]
    pub pointer: Option<(f32, f32)>,
    /// The node dragged over the window (`Element::carries`).
    #[serde(skip)]
    pub carried: Option<crate::Carried>,
    /// How far content that pans for the on-screen keyboard moves up (`ViewCx::keyboard_pan`).
    #[serde(skip)]
    pub keyboard_pan: f32,
    #[serde(skip)]
    pub(crate) borrowed: Vec<Borrowed>,
    /// The nodes that were told they are in view (`Element::on_in_view`).
    #[serde(skip)]
    pub(crate) in_view: ToldInView,
}

impl Default for UiStore {
    fn default() -> Self {
        Self {
            format: UI_FORMAT,
            focus: None,
            focus_visible: false,
            hover: None,
            scroller: None,
            pressed: None,
            scroll: BTreeMap::new(),
            text: BTreeMap::new(),
            scroll_requests: BTreeMap::new(),
            focus_moves: 0,
            lost_focus: None,
            reveals: Vec::new(),
            places: crate::scroll_places::ScrollPlaces::default(),
            ends: BTreeMap::new(),
            held_rows: std::sync::Arc::default(),
            far_starts: crate::far_start::FarStarts::default(),
            typed_in: None,
            selected_all: None,
            text_drop: None,
            composition: None,
            borrowed: Vec::new(),
            in_view: ToldInView::default(),
            hover_since_ms: 0,
            hints: crate::hints::Hints::default(),
            pointer: None,
            carried: None,
            keyboard_pan: 0.0,
        }
    }
}

impl ScrollOffset {
    /// This offset in a node that scrolls no further than `range`.
    pub fn within(self, range: Self) -> Self {
        let fit = |value: f64, end: f64| {
            if value.is_finite() {
                value.clamp(0.0, end.max(0.0))
            } else {
                0.0
            }
        };
        Self {
            x: fit(self.x, range.x),
            y: fit(self.y, range.y),
        }
    }
}

impl UiStore {
    pub(crate) fn menu_opener(&self) -> Option<&NodeKey> {
        self.borrowed
            .last()
            .filter(|borrowed| borrowed.menu)
            .map(|borrowed| &borrowed.key)
    }

    /// The part of the store that changes how nodes look, in the form the scene builder takes.
    pub fn interaction(&self) -> Interaction {
        Interaction {
            hover: self.hover.clone(),
            scroller: self.scroller.clone(),
            pressed: self.pressed.clone(),
            focus: self.focus.clone(),
            focus_visible: self.focus_visible,
        }
    }

    /// Where Tab goes on from.
    pub fn focus_place(&self) -> Option<FocusPlace> {
        let focused = self.focus.clone().map(FocusPlace::At);
        focused.or_else(|| self.lost_focus.clone())
    }

    pub fn scroll_by(&mut self, key: &NodeKey, dx: f32, dy: f32) -> ScrollOffset {
        let offset = self.scroll.entry(key.clone()).or_default();
        offset.x += f64::from(dx);
        offset.y += f64::from(dy);
        *offset
    }

    pub fn set_caret(&mut self, key: &NodeKey, caret: usize, anchor: usize) {
        let cursor = TextCursor { caret, anchor };
        let moved = self.text.insert(key.clone(), cursor) != Some(cursor);
        if moved && self.typed_in.as_ref() == Some(key) {
            self.typed_in = None;
        }
        if self.selected_all.as_ref() == Some(key) {
            self.selected_all = None;
        }
    }

    /// Forgets everything about nodes that are no longer in the tree, and the carets of nodes that hold no text any more
    /// (a number that was typed over and shows as a value again), and returns how many entries went.
    pub fn retain_existing(&mut self, root: &Node) -> usize {
        let mut tracked: Vec<&NodeKey> = self
            .scroll
            .keys()
            .chain(self.scroll_requests.keys())
            .chain(self.text.keys())
            .chain(self.focus.iter())
            .chain(self.hover.iter())
            .chain(self.pressed.iter())
            .chain(self.composition.iter().map(|composition| &composition.key))
            .collect();
        if tracked.is_empty() {
            return 0;
        }
        tracked.sort_unstable();
        tracked.dedup();
        let mut alive: FxHashSet<NodeKey> = FxHashSet::default();
        let mut with_text: FxHashSet<NodeKey> = FxHashSet::default();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            // Few keys against every node of every view: lengths first, which mostly settles it.
            let length = node.key.len();
            if tracked.iter().any(|key| key.len() == length && **key == node.key) {
                alive.insert(node.key.clone());
                if matches!(node.state.value, Some(Value::Text(_))) {
                    with_text.insert(node.key.clone());
                }
                // All of them are there: the rest of the tree has nothing to say.
                if alive.len() == tracked.len() {
                    break;
                }
            }
            // In tree order: what a pointer is over or a caret is in tends to be what the window shows first.
            stack.extend(node.children.iter().rev());
        }
        let before = self.entry_count();
        self.scroll.retain(|key, _| alive.contains(key));
        self.forget_requests_of_gone(&alive);
        self.text.retain(|key, _| with_text.contains(key));
        self.focus = self.focus.take().filter(|key| alive.contains(key));
        self.hover = self.hover.take().filter(|key| alive.contains(key));
        self.pressed = self.pressed.take().filter(|key| alive.contains(key));
        self.composition = self
            .composition
            .take()
            .filter(|composition| alive.contains(&composition.key));
        before - self.entry_count()
    }

    fn entry_count(&self) -> usize {
        self.scroll.len()
            + self.scroll_requests.len()
            + self.text.len()
            + usize::from(self.focus.is_some())
            + usize::from(self.hover.is_some())
            + usize::from(self.pressed.is_some())
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Node {
        let mut input = Node::container("input");
        input.state.value = Some(Value::Text("text".to_owned()));
        Node::container("root").with_children([Node::container("list"), input])
    }

    #[test]
    fn scrolling_accumulates_per_key() {
        let mut store = UiStore::default();
        store.scroll_by(&NodeKey::new("list"), 0.0, 10.0);
        let offset = store.scroll_by(&NodeKey::new("list"), 5.0, 2.5);
        assert_eq!(offset, ScrollOffset { x: 5.0, y: 12.5 });
        assert_eq!(store.scroll.len(), 1);
    }

    #[test]
    fn entries_of_removed_nodes_are_dropped_and_the_rest_kept() {
        let mut store = UiStore::default();
        store.scroll_by(&NodeKey::new("list"), 0.0, 1.0);
        store.scroll_by(&NodeKey::new("gone"), 0.0, 1.0);
        store.set_caret(&NodeKey::new("input"), 3, 1);
        store.set_caret(&NodeKey::new("also_gone"), 0, 0);
        store.set_caret(&NodeKey::new("list"), 2, 2);
        store.focus = Some(NodeKey::new("gone"));
        store.hover = Some(NodeKey::new("list"));
        assert_eq!(
            store.retain_existing(&tree()),
            4,
            "a list holds no text, so no caret either"
        );
        assert_eq!(store.scroll.keys().map(NodeKey::as_str).collect::<Vec<_>>(), ["list"]);
        assert_eq!(store.text[&NodeKey::new("input")], TextCursor { caret: 3, anchor: 1 });
        assert_eq!((store.focus.is_none(), store.hover.is_some()), (true, true));
    }

    #[test]
    fn the_store_survives_a_json_round_trip_for_a_restart() {
        let mut store = UiStore::default();
        store.scroll_by(&NodeKey::new("list"), 1.5, 2.0);
        store.focus = Some(NodeKey::new("input"));
        let json = store.to_json().unwrap();
        assert_eq!(UiStore::from_json(&json).unwrap(), store);
        UiStore::from_json(
            "{\"format\": 1, \"focus\": null, \"hover\": null, \"scroll\": {}, \"text\": {}, \"typo\": 1}",
        )
        .unwrap_err();
    }
}
