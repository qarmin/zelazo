use std::{collections::BTreeMap, sync::Arc};

use rustc_hash::FxHashMap;
use zelazo_ir::{
    Code, Cursor, Diagnostic, Diagnostics, EventKind, Focusing, ImageSource, Layer, LayoutStyle, Node, NodeKey,
    Overflow, Polyline, Role, State, Style, TextContent, Token,
};

use crate::{
    event::{Handler, role_accepts},
    handlers::{Chunk, Handlers},
    memo::MemoMark,
};

mod events;
mod layout;
mod scope;
mod typing;

/// A scroll position a view asks for; `x` is left alone when `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollRequest {
    pub request: u64,
    pub x: Option<f64>,
    pub y: f64,
}

/// A node of the view together with the messages its events produce; `build` splits it into the plain IR and the handler map.
pub struct Element<Msg> {
    pub(crate) node: Node,
    pub(crate) handlers: Vec<(EventKind, Handler<Msg>)>,
    pub(crate) scroll_to: Option<ScrollRequest>,
    pub(crate) descendants: Descendants<Msg>,
}

/// What the children taken in so far carry besides their nodes, in the order a depth-first walk closes them.
pub(crate) struct Descendants<Msg> {
    pub(crate) handlers: Vec<(NodeKey, EventKind, Handler<Msg>)>,
    pub(crate) scroll_requests: Vec<(NodeKey, ScrollRequest)>,
    /// Some node may have a handler `check` would report.
    pub(crate) suspect: bool,
    /// How many nodes are under this one.
    pub(crate) nodes: usize,
    /// The remembered subtrees among them (see `ViewCx::memo`), by where they are under this node, each with the
    /// handlers under it.
    pub(crate) memos: Vec<(MemoMark, Chunk<Msg>)>,
}

impl<Msg> Default for Descendants<Msg> {
    fn default() -> Self {
        Self {
            handlers: Vec::new(),
            scroll_requests: Vec::new(),
            suspect: false,
            nodes: 0,
            memos: Vec::new(),
        }
    }
}

impl<Msg> Descendants<Msg> {
    /// Takes in what a child at `index` carries; the child's own node is the next one under this node.
    fn absorb(&mut self, mut other: Self, index: usize) {
        let base = self.nodes + 1;
        for (mark, _) in &mut other.memos {
            mark.offset += base;
            mark.path.push(u32::try_from(index).unwrap_or(u32::MAX));
        }
        self.nodes += other.nodes + 1;
        if self.memos.is_empty() {
            self.memos = other.memos;
        } else {
            self.memos.extend(other.memos);
        }
        if self.handlers.is_empty() {
            self.handlers = other.handlers;
        } else {
            self.handlers.extend(other.handlers);
        }
        if self.scroll_requests.is_empty() {
            self.scroll_requests = other.scroll_requests;
        } else {
            self.scroll_requests.extend(other.scroll_requests);
        }
        self.suspect |= other.suspect;
    }

    /// Adds a node closed after everything absorbed so far, with its own handlers and scroll request.
    fn close(&mut self, node: &Node, handlers: Vec<(EventKind, Handler<Msg>)>, scroll_to: Option<ScrollRequest>) {
        // With the node's own handlers at hand this is a cheap superset of what the whole-tree check reports.
        self.suspect |= node.listens.iter().filter(|kind| !kind.is_switch()).any(|kind| {
            !role_accepts(node.role, kind)
                || !handlers.iter().any(|(handled, _)| *handled == kind)
                || never_scrolled(node, kind)
        });
        if let Some(request) = scroll_to {
            self.scroll_requests.push((node.key.clone(), request));
        }
        self.handlers.extend(
            handlers
                .into_iter()
                .map(|(kind, handler)| (node.key.clone(), kind, handler)),
        );
    }
}

/// The IR tree the framework lays out and paints, the messages for its events, and what is wrong with the view.
#[derive(Debug)]
pub struct Built<Msg> {
    pub node: Node,
    pub handlers: Handlers<Msg>,
    /// Scroll positions the view asks for, by node: applied when the request number differs from the last applied one.
    pub scroll_requests: BTreeMap<NodeKey, ScrollRequest>,
    pub diagnostics: Diagnostics,
    /// How many nodes the tree has and where its remembered subtrees are.
    pub(crate) nodes: usize,
    pub(crate) memos: Vec<MemoMark>,
}

impl<Msg> Built<Msg> {
    /// What stands in for the view while the next one is built from it.
    pub(crate) fn hollow() -> Self {
        Self {
            node: crate::memo::hollow(),
            handlers: Handlers::default(),
            scroll_requests: BTreeMap::new(),
            diagnostics: Diagnostics::default(),
            nodes: 0,
            memos: Vec::new(),
        }
    }
}

impl<Msg> Element<Msg> {
    fn from_node(node: Node) -> Self {
        Self {
            node,
            handlers: Vec::new(),
            scroll_to: None,
            descendants: Descendants::default(),
        }
    }

    pub fn new(key: impl Into<NodeKey>, role: Role) -> Self {
        Self::from_node(Node::new(key, role))
    }

    pub fn container(key: impl Into<NodeKey>) -> Self {
        Self::from_node(Node::container(key))
    }

    pub fn text(key: impl Into<NodeKey>, text: impl Into<TextContent>) -> Self {
        Self::from_node(Node::text(key, text))
    }

    /// An image the renderer finds in its assets under `source`; give it a size with `layout`. A mask (an `SvgSource`
    /// without `.colors()`, `ImageSource::mask`) takes the text color of its place, unless its style names another.
    pub fn image(key: impl Into<NodeKey>, source: impl Into<ImageSource>) -> Self {
        Self::from_node(Node::image(key, source))
    }

    pub fn video(key: impl Into<NodeKey>, source: impl Into<String>) -> Self {
        Self::from_node(Node::video(key, source))
    }

    pub fn canvas(key: impl Into<NodeKey>, source: impl Into<String>) -> Self {
        Self::from_node(Node::canvas(key, source))
    }

    /// A line through `points` in this node's coordinates, `width` wide, in its foreground color (a theme token or a
    /// literal such as `#ff8000`): a series of a chart, an edge of a graph. One point is a dot.
    pub fn polyline(key: impl Into<NodeKey>, points: Vec<[f32; 2]>, width: f32) -> Self {
        Self::from_node(Node::polyline(key, points, width))
    }

    /// A line with dashes, square ends, or along an arc: `Polyline::new(points, 2.0).dashed(6.0, 4.0).butt()`,
    /// `Polyline::arc(centre, radius, start, sweep, width)`.
    pub fn line(key: impl Into<NodeKey>, line: Polyline) -> Self {
        Self::from_node(Node::line(key, line))
    }

    /// The box shading from `from` to `to` (color tokens or literals): left to right, or top to bottom.
    pub fn gradient(key: impl Into<NodeKey>, from: impl Into<Token>, to: impl Into<Token>, vertical: bool) -> Self {
        Self::from_node(Node::gradient(key, from, to, vertical))
    }

    /// The box shading through `stops` (two or more, evenly spaced) along `angle` degrees clockwise from left to right.
    pub fn gradient_through(key: impl Into<NodeKey>, stops: Vec<Token>, angle: f32) -> Self {
        Self::from_node(Node::gradient_through(key, stops, angle))
    }

    /// The box shading through `stops` (two or more, evenly spaced) from its centre out to its corners.
    pub fn radial_gradient(key: impl Into<NodeKey>, stops: Vec<Token>) -> Self {
        Self::from_node(Node::radial_gradient(key, stops))
    }

    /// The box shading through `stops` (two or more, evenly spaced) around its centre, clockwise from `angle`
    /// degrees (0 points right, 90 down): a color wheel, the dial of a gauge.
    pub fn conic_gradient(key: impl Into<NodeKey>, stops: Vec<Token>, angle: f32) -> Self {
        Self::from_node(Node::conic_gradient(key, stops, angle))
    }

    /// The view of a part of an application (a screen, a widget with messages of its own) as an element of the
    /// whole: `change` wraps every message its events produce, as `Task::map` wraps the messages of its tasks.
    /// A `ViewCx::memo` inside the part is built every time, since the last view holds its handlers as messages of
    /// the whole; put the memo around the mapped element instead.
    #[must_use]
    pub fn map<Other: 'static>(self, change: impl Fn(Msg) -> Other + Send + Sync + 'static) -> Element<Other>
    where
        Msg: 'static,
    {
        let change: Arc<dyn Fn(Msg) -> Other + Send + Sync> = Arc::new(change);
        let Descendants {
            handlers,
            scroll_requests,
            suspect,
            nodes,
            memos,
        } = self.descendants;
        Element {
            node: self.node,
            handlers: self
                .handlers
                .into_iter()
                .map(|(kind, handler)| (kind, handler.map(&change)))
                .collect(),
            scroll_to: self.scroll_to,
            descendants: Descendants {
                handlers: handlers
                    .into_iter()
                    .map(|(key, kind, handler)| (key, kind, handler.map(&change)))
                    .collect(),
                scroll_requests,
                suspect,
                nodes,
                memos: memos
                    .into_iter()
                    .map(|(mark, chunk)| {
                        let chunk = chunk.into_iter().map(|(at, handler)| (at, handler.map(&change)));
                        (mark, chunk.collect())
                    })
                    .collect(),
            },
        }
    }

    /// Escape hatch to every `Node` builder method that has no shortcut here.
    #[must_use]
    pub fn map_node(mut self, change: impl FnOnce(Node) -> Node) -> Self {
        let had_children = !self.node.children.is_empty();
        self.node = change(self.node);
        // The children may be others now: nothing is known about where the remembered subtrees went.
        if had_children || !self.node.children.is_empty() {
            self.descendants.nodes = self.node.count().saturating_sub(1);
            for (_, chunk) in self.descendants.memos.drain(..) {
                let handlers = chunk.into_iter().map(|((key, kind), handler)| (key, kind, handler));
                self.descendants.handlers.extend(handlers);
            }
        }
        self
    }

    /// The node as built so far, for a widget that wraps a finished element and needs its key or state.
    pub fn node(&self) -> &Node {
        &self.node
    }

    #[must_use]
    pub fn role(mut self, role: Role) -> Self {
        self.node.role = role;
        self
    }

    #[must_use]
    pub fn named(mut self, name: impl Into<TextContent>) -> Self {
        self.node.name = Some(name.into());
        self
    }

    #[must_use]
    pub fn state(mut self, state: State) -> Self {
        self.node.state = state;
        self
    }

    #[must_use]
    pub fn layout(mut self, layout: LayoutStyle) -> Self {
        self.node.layout = layout;
        self
    }

    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.node.style = style;
        self
    }

    /// Changes the style the element already has (a widget's typography and colors stay), where `style` replaces it.
    #[must_use]
    pub fn style_with(mut self, change: impl FnOnce(Style) -> Style) -> Self {
        self.node.style = change(std::mem::take(&mut self.node.style));
        self
    }

    /// The pointer's shape over this element and everything in it that does not choose its own.
    #[must_use]
    pub fn cursor(mut self, cursor: Cursor) -> Self {
        self.node.cursor = Some(cursor);
        self
    }

    /// A click on this node focuses `target` instead; see [`zelazo_ir::Ties::forward_focus`].
    #[must_use]
    pub fn forward_focus(mut self, target: impl Into<NodeKey>) -> Self {
        self.node.ties.get_or_insert_default().forward_focus = Some(target.into());
        self
    }

    /// This node was opened by `owner` and stands elsewhere in the tree: a list or a menu built at the root for a field in
    /// a popover. A press in it is then no `on_press_outside` of the popover. `owner` is the key in the window, with
    /// the scope of `ViewCx::scoped` (`ViewCx::key`).
    #[must_use]
    pub fn owned_by(mut self, owner: impl Into<NodeKey>) -> Self {
        self.node.ties.get_or_insert_default().owner = Some(owner.into());
        self
    }

    /// A press on this node leaves the keyboard focus where it is, and Tab passes it by; see [`Focusing::Kept`]. A press
    /// on it counts as one inside of the popup that holds the focused field: [`Self::skipped_by_tab`] only leaves the
    /// Tab order.
    #[must_use]
    pub fn keeps_focus(mut self) -> Self {
        self.node.focusing = Focusing::Kept;
        self
    }

    /// Tab passes this node by, and a press focuses it as any other; see [`Focusing::ByPress`].
    #[must_use]
    pub fn skipped_by_tab(mut self) -> Self {
        self.node.focusing = Focusing::ByPress;
        self
    }

    /// Layout moves this node the least it takes to lie inside the window; see [`zelazo_ir::Placement`].
    #[must_use]
    pub fn kept_in_window(mut self) -> Self {
        self.node.placement = zelazo_ir::Placement::KeptInWindow;
        self
    }

    /// This node covers the window whatever its parent is, out of the parent's flow (`Position::Fixed` with a zero
    /// inset on every side): the host of a dialog and its scrim, a bottom sheet or a snackbar.
    #[must_use]
    pub fn over_window(mut self) -> Self {
        self.node.layout.position = zelazo_ir::Position::Fixed;
        self.node.layout.inset = zelazo_ir::Edges {
            left: Some(0.0),
            top: Some(0.0),
            right: Some(0.0),
            bottom: Some(0.0),
        };
        self
    }

    /// This node floats against the box of its parent, out of the parent's flow; see [`zelazo_ir::Anchor`].
    #[must_use]
    pub fn anchored(mut self, anchor: zelazo_ir::Anchor) -> Self {
        self.node.placement = zelazo_ir::Placement::Anchored(anchor);
        // Fixed, not absolute: an absolute box would count in what the scrolling boxes around it scroll (a submenu
        // under a menu's item made the menu scroll), and the window is the room it is sized in anyway.
        self.node.layout.position = zelazo_ir::Position::Fixed;
        self
    }

    /// Acting on this node or anything in it destroys data or changes the device; see [`Node::destructive`].
    #[must_use]
    pub fn destructive(mut self) -> Self {
        self.node.destructive = true;
        self
    }

    /// This node is meant to stand out of the box it is in; see [`Node::overhangs`].
    #[must_use]
    pub fn overhangs(mut self) -> Self {
        self.node.overhangs = true;
        self
    }

    #[must_use]
    pub fn layer(mut self, layer: Layer) -> Self {
        self.node.layer = layer;
        self
    }

    /// Moves the node up by `ViewCx::keyboard_pan`, painting and pointer alike, so that the focused field in it
    /// clears the on-screen keyboard (Android `adjustPan`). Put it on the page that holds the fields, not on a node
    /// that holds the keyboard too. Set the node's layout before this, which changes its inset.
    #[must_use]
    pub fn pans_for_keyboard(mut self, cx: &crate::ViewCx) -> Self {
        let pan = cx.keyboard_pan();
        if pan > 0.0 {
            let inset = &mut self.node.layout.inset;
            match (inset.top, inset.bottom) {
                (None, Some(bottom)) => inset.bottom = Some(bottom + pan),
                (top, _) => inset.top = Some(top.unwrap_or(0.0) - pan),
            }
        }
        self
    }

    #[must_use]
    pub fn child(mut self, child: Self) -> Self {
        self.adopt(child);
        self
    }

    #[must_use]
    pub fn with_children(mut self, children: impl IntoIterator<Item = Self>) -> Self {
        let children = children.into_iter();
        // Exactly: a plain `reserve` rounds a few children up to four nodes.
        self.node.children.reserve_exact(children.size_hint().0);
        for child in children {
            self.adopt(child);
        }
        self
    }

    fn adopt(&mut self, child: Self) {
        // Field by field: taking the child apart first copies its node once more on the way to the list.
        self.descendants.absorb(child.descendants, self.node.children.len());
        self.descendants.close(&child.node, child.handlers, child.scroll_to);
        let children = &mut self.node.children;
        // Doubling from one, where a plain push would start at four: most nodes have one or two children.
        if children.len() == children.capacity() {
            children.reserve_exact(children.len().max(1));
        }
        children.push(child.node);
    }
}

impl<Msg: Clone> Element<Msg> {
    /// Splits the element into IR and handlers, then checks that they agree; the children were split as they came in.
    pub fn build(self) -> Built<Msg> {
        let Self {
            node,
            handlers: own,
            scroll_to,
            mut descendants,
        } = self;
        descendants.close(&node, own, scroll_to);
        let mut handlers = Handlers {
            own: Chunk::with_capacity_and_hasher(descendants.handlers.len(), Default::default()),
            kept: FxHashMap::with_capacity_and_hasher(descendants.memos.len(), Default::default()),
        };
        let mut memos = Vec::with_capacity(descendants.memos.len());
        for (mark, chunk) in descendants.memos {
            handlers.kept.insert(Arc::clone(&mark.key), chunk);
            memos.push(mark);
        }
        for (key, kind, handler) in descendants.handlers {
            handlers.own.entry((key, kind)).or_insert(handler);
        }
        let mut scroll_requests = BTreeMap::new();
        for (key, request) in descendants.scroll_requests {
            scroll_requests.insert(key, request);
        }
        let diagnostics = if descendants.suspect {
            check(&node, &handlers)
        } else {
            Diagnostics::default()
        };
        Built {
            node,
            handlers,
            scroll_requests,
            diagnostics,
            nodes: descendants.nodes + 1,
            memos,
        }
    }
}

fn never_scrolled(node: &Node, kind: EventKind) -> bool {
    kind == EventKind::Scroll
        && ![node.layout.overflow_x, node.layout.overflow_y]
            .into_iter()
            .any(|overflow| matches!(overflow, Overflow::Scroll | Overflow::ScrollHidden))
}

fn check<Msg>(root: &Node, handlers: &Handlers<Msg>) -> Diagnostics {
    let mut found = Diagnostics::default();
    root.visit(|node, path| {
        for kind in node.listens.iter().filter(|kind| !kind.is_switch()) {
            if !handlers.contains_key(&(node.key.clone(), kind)) {
                let message = format!("the node listens for {kind:?} but the view gives it no message for it");
                found.push(
                    Diagnostic::new(Code::ListensWithoutHandler, message)
                        .at(path)
                        .hint("attach the message with `on_press`, `on_change` and friends"),
                );
            } else if !role_accepts(node.role, kind) {
                let message = format!(
                    "a {} never produces {kind:?}, so this handler can never run",
                    node.role.as_str()
                );
                found.push(
                    Diagnostic::new(Code::EventNeverComes, message)
                        .at(path)
                        .hint(crate::event::accepting_roles_hint(kind)),
                );
            } else if never_scrolled(node, kind) {
                let message = "the node listens for where it is scrolled but does not scroll, so this handler can never run";
                found.push(
                    Diagnostic::new(Code::EventNeverComes, message)
                        .at(path)
                        .hint("set `overflow_x` or `overflow_y` to `Overflow::Scroll`, or take `on_wheel` for the turns of the wheel"),
                );
            }
        }
    });
    found
}

#[cfg(test)]
#[path = "element_tests.rs"]
mod tests;
