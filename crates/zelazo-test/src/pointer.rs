use zelazo_app::{AnyMsg, DispatchError, DragMove, EventData, Modifiers, PointerButton, PointerPress};
use zelazo_behavior::is_focusable;
use zelazo_ir::{Cursor, EventKind, Node, NodeKey, Primitive, Role, TextContent, Token};
use zelazo_layout::Point;

use crate::{HarnessError, harness::HarnessCore, selector::Selector};

/// What a selector points at: the interactive node, and the window point when the selector was one.
pub(crate) struct Aim {
    pub(crate) target: Option<NodeKey>,
    pub(crate) point: Option<Point>,
    /// The node a key or index named, when it is a part of `target` (a row of an open wheel, a label): it is
    /// touched in its own centre.
    pub(crate) part: Option<NodeKey>,
}

/// The first text leaf under a node, the typography token it is set in and what it shows.
pub(crate) fn first_text(node: &Node) -> Option<(NodeKey, Token, &str)> {
    let mut stack: Vec<&Node> = node.children.iter().rev().collect();
    while let Some(child) = stack.pop() {
        if let Primitive::Text(content) = &child.kind {
            let token = child
                .style
                .typography
                .clone()
                .unwrap_or_else(|| Token::new("type.body"));
            let shown = match content {
                TextContent::Literal(text) | TextContent::Message(text) => text.as_str(),
                _ => "",
            };
            return Some((child.key.clone(), token, shown));
        }
        stack.extend(child.children.iter().rev());
    }
    None
}

/// A press of a finger whose caret and focus wait for the lift (`Harness::late_focus`).
#[derive(Clone, Debug)]
pub(crate) struct LateFocus {
    pub key: NodeKey,
    pub point: Option<Point>,
    pub extend: bool,
    pub clicks: u8,
    /// The hold's own take of the focus and the word has been done; the lift of the finger leaves them be.
    pub done: bool,
}

impl HarnessCore {
    /// The pointer's shape where the harness last put it; see `cursor_at`.
    pub fn cursor(&self) -> Cursor {
        match self.pointer {
            Some(point) => self.cursor_at(point.x, point.y),
            None => Cursor::Arrow,
        }
    }

    /// The pointer's shape at a point of the last frame: the nearest node from there up that chooses a cursor or
    /// is a text field that can be edited. A node that is held pressed decides instead, wherever the pointer went.
    pub fn cursor_at(&self, x: f32, y: f32) -> Cursor {
        let chosen = |node: &Node| {
            let edited = matches!(node.role, Role::TextInput | Role::TextArea) && !node.state.disabled;
            node.cursor.or(edited.then_some(Cursor::Text))
        };
        let root = self.runtime.node();
        if let Some(pressed) = &self.runtime.ui().pressed {
            return root
                .lineage(pressed)
                .into_iter()
                .rev()
                .find_map(chosen)
                .unwrap_or_default();
        }
        // Only the topmost node and what it is inside of: a field under a dialog does not show through it.
        let topmost = self.hit_layout().and_then(|layout| layout.hit_test(Point { x, y }));
        match topmost {
            Some(placed) => {
                let idx = placed.path.idx();
                let upwards = (0..=idx.len()).rev().filter_map(|depth| root.at_idx(idx.get(..depth)?));
                upwards.into_iter().find_map(chosen).unwrap_or_default()
            }
            None => Cursor::Arrow,
        }
    }

    pub(crate) fn sync_pointer(&mut self) {
        // A finger that may still turn into a pan shows neither hover nor press: scrolling must not light rows up.
        let undecided = self.pan_undecided();
        let (hover, pressed) = if undecided {
            (None, None)
        } else {
            (self.tracker.hover().cloned(), self.tracker.pressed().cloned())
        };
        let now = self.runtime.clock().now_ms();
        let pointer = match (&hover, self.pointer) {
            (Some(key), Some(point)) if self.runtime.view_reads_pointer_over(key) => self.local(key, point).ok(),
            _ => None,
        };
        let ui = self.runtime.ui_mut();
        ui.pointer = pointer;
        if ui.hover != hover {
            ui.hover_since_ms = now;
        }
        ui.hover = hover.clone();
        ui.pressed = pressed;
        let under = self.under_pointer(hover);
        if under != self.under {
            self.under.clone_from(&under);
            self.tell_hover(under.as_ref());
        }
        // A view that shows something for the hovered node (a tooltip) is built again now, so every question asked
        // after the pointer moved sees it.
        self.runtime.sync_view();
        self.dirty = true;
    }

    /// A selector that is a point may land on nothing interactive; the other forms must exist.
    pub(crate) fn aim(&mut self, selector: impl Into<Selector>) -> Result<Aim, HarnessError> {
        Ok(match selector.into() {
            Selector::Point(x, y) => Aim {
                target: self.interactive_at(x, y)?,
                point: Some(Point { x, y }),
                part: None,
            },
            Selector::At(key, x, y) => {
                let (x, y) = self.point_in(&key, x, y)?;
                Aim {
                    target: self.interactive_at(x, y)?,
                    point: Some(Point { x, y }),
                    part: None,
                }
            }
            // A user pressing a node that listens for nothing (an icon, a label, a card) presses what it lies in.
            other => {
                let key = self.resolve(other)?;
                let target = self.listener_of(key.clone());
                Aim {
                    part: (target != key).then_some(key),
                    target: Some(target),
                    point: None,
                }
            }
        })
    }

    /// A node named by key or index is pressed in its centre: when a user's press there would land on something
    /// that is neither the node nor inside it (a dialog, a popup, a sibling drawn over it), the press is refused
    /// instead of going through what covers the node, whatever the layer (Playwright's rule). A disabled node is
    /// refused too, even when nothing listens on it: "nothing happened" would read as a press that the application
    /// ignored.
    pub(crate) fn ensure_reachable(&mut self, aim: &Aim) -> Result<(), HarnessError> {
        let (Some(key), None) = (&aim.target, aim.point) else {
            return Ok(());
        };
        if let Some(by) = self.covering(aim.part.as_ref().unwrap_or(key), key)? {
            return Err(HarnessError::Covered { node: key.clone(), by });
        }
        if self.runtime.node().find(key).is_some_and(|node| node.state.disabled) {
            return Err(HarnessError::Dispatch(DispatchError::Disabled(key.clone())));
        }
        Ok(())
    }

    /// What a press in the centre of `pressed` lands on when that is not `target` or inside it: the node that would
    /// hear it, or the topmost node there when none would.
    pub(crate) fn covering(&mut self, pressed: &NodeKey, target: &NodeKey) -> Result<Option<NodeKey>, HarnessError> {
        self.layout()?;
        let Some(layout) = self.hit_layout() else {
            return Ok(None);
        };
        let (Some(placed), Some(target)) = (layout.get(pressed), layout.get(target)) else {
            return Ok(None);
        };
        // An empty node is never hit, so what lies at its corner says nothing about what covers it.
        if placed.rect.is_empty() {
            return Ok(None);
        }
        let chain = layout.hit_chain(drawn_centre(layout, placed));
        let root = self.runtime.node();
        let hears =
            |hit: &&&zelazo_layout::NodeLayout| root.at_idx(hit.path.idx()).is_some_and(zelazo_ir::Node::hears_pointer);
        let landed = chain.iter().find(hears).or(chain.first());
        // An ancestor is hit where the target itself is not hit-tested (empty, clipped away): nothing covers it.
        let target = target.path.idx();
        Ok(landed
            .filter(|hit| !hit.path.idx().starts_with(target) && !target.starts_with(hit.path.idx()))
            .map(|hit| hit.key.clone()))
    }

    pub(crate) fn handles(&self, key: &NodeKey, event: EventKind) -> bool {
        self.runtime.handles(key, event)
    }

    /// The window point of an aim; a node named by key or index is touched in its centre.
    pub(crate) fn point_of(&mut self, aim: &Aim) -> Result<Option<Point>, HarnessError> {
        if aim.point.is_some() {
            return Ok(aim.point);
        }
        let Some(key) = aim.part.as_ref().or(aim.target.as_ref()) else {
            return Ok(None);
        };
        let layout = self.layout()?;
        Ok(layout.get(key).map(|placed| drawn_centre(layout, placed)))
    }

    fn local(&mut self, key: &NodeKey, point: Point) -> Result<(f32, f32), HarnessError> {
        self.local_and_size(key, point).map(|(x, y, _)| (x, y))
    }

    /// `point` relative to the node's top-left corner, and the node's size.
    pub(crate) fn local_and_size(
        &mut self,
        key: &NodeKey,
        point: Point,
    ) -> Result<(f32, f32, (f32, f32)), HarnessError> {
        let layout = self.layout()?;
        let placed = layout
            .get(key)
            .ok_or_else(|| HarnessError::NoSuchNode(format!("a layout for {key}")))?;
        let rect = placed.rect;
        let point = layout.drawn(placed.index).map_or(point, |drawn| drawn.back(point));
        Ok((point.x - rect.x, point.y - rect.y, (rect.width, rect.height)))
    }

    /// Tells every node that listens for presses outside it and does not hold `target`.
    fn press_outside(&mut self, target: Option<&NodeKey>) -> Result<(), HarnessError> {
        let mut outside = Vec::new();
        let root = self.runtime.node();
        // A key of an on-screen keyboard types into the focused field: for the popup that holds the field it is
        // inside, so typing a note does not close the card the note is written in.
        let typed_into = target
            .and_then(|key| root.find(key))
            .filter(|pressed| pressed.keeps_focus)
            .and(self.runtime.ui().focus.as_ref());
        root.visit_indexed(|node, _| {
            let holds = |key: &NodeKey| node.find(key).is_some();
            if node.listens.contains(EventKind::PressOutside)
                && !target.is_some_and(holds)
                && !typed_into.is_some_and(holds)
            {
                outside.push(node.key.clone());
            }
        });
        for key in outside {
            // A node an earlier message removed is not outside anything any more.
            if self.runtime.node().find(&key).is_some() {
                self.dispatch(&key, &EventData::PressOutside)?;
                self.dirty = true;
            }
        }
        Ok(())
    }

    /// A right click: menus open elsewhere close first, then the nearest node at or above the point that wants a
    /// context menu gets one, with the position inside it. Returns the message, `None` when no node wants one.
    pub fn context_click(&mut self, selector: impl Into<Selector>) -> Result<Option<AnyMsg>, HarnessError> {
        self.side_click(selector.into(), PointerButton::Secondary)
    }

    /// A middle click: the nearest node at or above the point that listens for it gets the position inside it; where
    /// none does, a text field there takes the primary selection.
    pub fn middle_click(&mut self, selector: impl Into<Selector>) -> Result<Option<AnyMsg>, HarnessError> {
        self.side_click(selector.into(), PointerButton::Middle)
    }

    /// The back or forward side button of a mouse (`PointerButton::Back` or `Forward`; any other button is taken as
    /// `Back`): the nearest node at or above the point with `on_nav_press` gets the position inside it.
    pub fn nav_click(
        &mut self,
        selector: impl Into<Selector>,
        button: PointerButton,
    ) -> Result<Option<AnyMsg>, HarnessError> {
        let button = if button == PointerButton::Forward {
            PointerButton::Forward
        } else {
            PointerButton::Back
        };
        self.side_click(selector.into(), button)
    }

    fn side_click(&mut self, selector: Selector, button: PointerButton) -> Result<Option<AnyMsg>, HarnessError> {
        let (kind, wrap): (EventKind, fn(PointerPress) -> EventData) = match button {
            PointerButton::Middle => (EventKind::MiddlePress, EventData::MiddlePress),
            PointerButton::Back | PointerButton::Forward => (EventKind::NavPress, EventData::NavPress),
            PointerButton::Primary | PointerButton::Secondary => (EventKind::ContextMenu, EventData::ContextMenu),
        };
        let aim = self.aim(selector)?;
        let point = self
            .point_of(&aim)?
            .ok_or_else(|| HarnessError::NoSuchNode("a point to click".to_owned()))?;
        self.ensure_frame()?;
        let wanting = match self.hit_layout() {
            Some(layout) => layout
                .hit_chain(point)
                .iter()
                .map(|placed| placed.key.clone())
                .find(|key| self.handles(key, kind)),
            None => None,
        };
        self.press_outside(wanting.as_ref().or(aim.target.as_ref()))?;
        let Some(key) = wanting else {
            if button == PointerButton::Middle
                && let Some(field) = &aim.target
            {
                self.paste_selection(field, point)?;
            }
            return Ok(None);
        };
        let (x, y, (width, height)) = self.local_and_size(&key, point)?;
        let (window_x, window_y) = self.in_view(point);
        let press = PointerPress {
            button,
            x,
            y,
            window_x,
            window_y,
            modifiers: Modifiers::NONE,
            clicks: 1,
            width,
            height,
        };
        let sent = self.dispatch(&key, &wrap(press));
        self.dirty = true;
        Ok(Some(sent?))
    }

    pub(crate) fn pointer_down(&mut self, aim: &Aim, modifiers: Modifiers, clicks: u8) -> Result<(), HarnessError> {
        self.commit_composition_on_press(aim.target.as_ref())?;
        let point = self.point_of(aim)?;
        if !self.lands_on_keyboard(point)? {
            self.press_outside(aim.target.as_ref())?;
        }
        if let Some(point) = aim.point
            && self.grab_scroll_bar(point)?
        {
            return Ok(());
        }
        self.dragged = false;
        self.text_drag = None;
        self.late_down = None;
        self.late_focus = None;
        self.press_modifiers = modifiers;
        self.held_modifiers = modifiers;
        if self.pan_start(aim.point, aim.target.as_ref())? {
            self.pointer = aim.point;
            return Ok(());
        }
        self.tracker.pointer_down(aim.target.as_ref());
        self.press_chain = aim.target.as_ref().map_or_else(Vec::new, |key| {
            let mut chain = crate::input::ancestors_and_self(self.runtime.node(), key);
            chain.retain(|ancestor| ancestor != key);
            chain
        });
        self.runtime.press_held(aim.target.as_ref());
        self.sync_pointer();
        self.pointer = aim.point;
        let Some(key) = &aim.target else {
            return Ok(());
        };
        let late = self.pan_undecided();
        if late {
            let late_focus = LateFocus {
                key: key.clone(),
                point: aim.point,
                extend: modifiers.shift,
                clicks,
                done: false,
            };
            let text = !self.handles(key, EventKind::PointerDown)
                && aim
                    .point
                    .is_some_and(|point| self.text_caret_at(key, point).ok().flatten().is_some());
            self.late_focus = Some(late_focus);
            if text {
                return Ok(());
            }
        } else {
            // A finger on a text field waits for its release: a hold must find the selection it was held on.
            if self.drag_scroll
                && !self.handles(key, EventKind::PointerDown)
                && aim
                    .point
                    .is_some_and(|point| self.text_caret_at(key, point).ok().flatten().is_some())
            {
                self.late_focus = Some(LateFocus {
                    key: key.clone(),
                    point: aim.point,
                    extend: modifiers.shift,
                    clicks,
                    done: false,
                });
                return Ok(());
            }
            if let (Some(point), false) = (aim.point, self.handles(key, EventKind::PointerDown))
                && self.place_text_caret(key, point, modifiers.shift, clicks)?
            {
                self.runtime.focus_by_pointer(key)?;
                return Ok(());
            }
            // Focus moves on press, as in browsers, Qt and Slint: a press dragged off the node still moved it.
            self.focus_pressed(key)?;
        }
        let wants_down = self.handles(key, EventKind::PointerDown);
        if !wants_down && !self.handles(key, EventKind::Drag) {
            return Ok(());
        }
        self.pointer = self.point_of(aim)?;
        let (true, Some(point)) = (wants_down, self.pointer) else {
            return Ok(());
        };
        let (x, y, (width, height)) = self.local_and_size(key, point)?;
        let (window_x, window_y) = self.in_view(point);
        let press = PointerPress {
            button: PointerButton::Primary,
            x,
            y,
            window_x,
            window_y,
            modifiers,
            clicks,
            width,
            height,
        };
        let down = EventData::PointerDown(press);
        if self.pan_undecided() {
            self.late_down = Some((key.clone(), down));
            return Ok(());
        }
        let sent = self.dispatch(key, &down);
        self.dirty = true;
        sent?;
        Ok(())
    }

    pub(crate) fn pointer_up(&mut self, aim: &Aim) -> Result<Option<AnyMsg>, HarnessError> {
        if self.release_scroll_bar() {
            return Ok(None);
        }
        self.keep_press_alive();
        let late_down = self.late_down.take();
        if self.pan_end()? {
            self.late_focus = None;
            if aim.point.is_some() {
                self.pointer = aim.point;
            }
            return Ok(None);
        }
        if let Some(late) = self.late_focus.take().filter(|late| !late.done) {
            if self.runtime.hold_started() {
                self.apply_hold_focus(&late)?;
            } else {
                self.apply_late_focus(&late)?;
            }
        }
        if self.tracker.pressed() == self.runtime.ui().focus.as_ref() {
            self.offer_selection();
        }
        if let Some((key, down)) = late_down {
            self.dispatch(&key, &down)?;
            self.dirty = true;
        }
        if self.runtime.release_held(false) {
            // A hold was told to the node: its end is not a click.
            self.tracker.pointer_leave();
            self.sync_pointer();
            if aim.point.is_some() {
                self.pointer = aim.point;
            }
            self.apply_typed()?;
            self.dirty = true;
            return Ok(None);
        }
        let dragged = std::mem::take(&mut self.dragged);
        let dropped = self
            .tracker
            .pressed()
            .filter(|key| dragged && self.handles(key, EventKind::Drop))
            .cloned();
        let clicked = self.tracker.pointer_up(aim.target.as_ref());
        self.sync_pointer();
        if aim.point.is_some() {
            self.pointer = aim.point;
        }
        if let (Some(key), Some(point)) = (dropped, self.pointer) {
            let (x, y, (width, height)) = self.local_and_size(&key, point)?;
            let drop = DragMove {
                x,
                y,
                width,
                height,
                modifiers: self.press_modifiers,
                held: self.held_modifiers,
                ..DragMove::default()
            };
            self.dirty = true;
            return Ok(Some(self.dispatch(&key, &EventData::Drop(drop))?));
        }
        match clicked {
            Some(key) => self.activate(&key),
            None => Ok(None),
        }
    }

    /// What the press of a finger that turned out to be a tap does to a text field and to the focus.
    fn apply_late_focus(&mut self, late: &LateFocus) -> Result<(), HarnessError> {
        if let Some(point) = late.point
            && !self.handles(&late.key, EventKind::PointerDown)
        {
            let stood = self.collapsed_caret(&late.key);
            if self.place_text_caret(&late.key, point, late.extend, late.clicks)? {
                self.runtime.focus_by_pointer(&late.key)?;
                // The menu of Android's insertion point: a second tap on the caret, or a double tap on a word.
                let again = stood.is_some() && stood == self.collapsed_caret(&late.key);
                if (again || late.clicks >= 2) && self.handles(&late.key, EventKind::TextMenu) {
                    self.dispatch(&late.key, &EventData::TextMenu)?;
                    self.dirty = true;
                }
                return Ok(());
            }
        }
        self.focus_pressed(&late.key)
    }

    /// A press takes the focus to what it lands on; a node that cannot hold it takes it from the field that has it,
    /// as clicking the page does in a browser (the soft keyboard goes with it), unless the node `keeps_focus`.
    fn focus_pressed(&mut self, key: &NodeKey) -> Result<(), HarnessError> {
        if let Some(target) = self.pointer_focus(key) {
            self.runtime.focus_by_pointer(&target)?;
        } else if !self.runtime.node().find(key).is_some_and(|node| node.keeps_focus) {
            self.runtime.blur();
        }
        Ok(())
    }

    /// Where the caret of the focused field `key` stands when nothing is selected.
    fn collapsed_caret(&self, key: &NodeKey) -> Option<usize> {
        (self.runtime.ui().focus.as_ref() == Some(key))
            .then(|| self.runtime.ui().text.get(key).copied())
            .flatten()
            .filter(|cursor| cursor.caret == cursor.anchor)
            .map(|cursor| cursor.caret)
    }

    /// What the press of a finger that turned out to be a hold does to a text field: it takes the focus and the word
    /// under it, and keeps a selection it was held on.
    pub(crate) fn apply_hold_focus(&mut self, late: &LateFocus) -> Result<(), HarnessError> {
        if let Some(point) = late.point
            && !self.handles(&late.key, EventKind::PointerDown)
            && self.hold_on_text(&late.key, point)?
        {
            self.runtime.focus_by_pointer(&late.key)?;
            return Ok(());
        }
        self.apply_late_focus(late)
    }

    /// The node a click on `key` focuses: its forwarding target, or itself, when focusable.
    fn pointer_focus(&self, key: &NodeKey) -> Option<NodeKey> {
        let root = self.runtime.node();
        let node = root.find(key)?;
        let target = node
            .forward_focus
            .as_ref()
            .map_or(Some(node), |target| root.find(target))?;
        is_focusable(target).then(|| target.key.clone())
    }

    /// A pressed node that left the tree (a row a virtual list scrolled away under a drag) hands the press to its
    /// nearest ancestor still there that listens for a drag, a drop or the release, so the drag goes on and ends.
    pub(crate) fn keep_press_alive(&mut self) {
        let Some(pressed) = self.tracker.pressed() else {
            return;
        };
        let root = self.runtime.node();
        if root.find(pressed).is_some() {
            return;
        }
        let listens = |key: &NodeKey| {
            [EventKind::Drag, EventKind::Drop, EventKind::PointerUp]
                .into_iter()
                .any(|event| self.runtime.handles(key, event))
        };
        let heir = self
            .press_chain
            .iter()
            .find(|key| root.find(key).is_some() && listens(key))
            .cloned();
        if let Some(heir) = heir {
            self.tracker.hand_over(heir.clone());
            self.runtime.hand_over_press(&heir);
        }
    }

    fn activate(&mut self, key: &NodeKey) -> Result<Option<AnyMsg>, HarnessError> {
        if let Some(target) = self.pointer_focus(key) {
            self.runtime.focus_by_pointer(&target)?;
        }
        self.dirty = true;
        if self.handles(key, EventKind::Press) {
            Ok(Some(self.dispatch(key, &EventData::Press)?))
        } else {
            Ok(None)
        }
    }
}

/// The middle of a node where it is drawn, where a press by its key lands.
fn drawn_centre(layout: &zelazo_layout::Layout, placed: &zelazo_layout::NodeLayout) -> Point {
    let centre = Point {
        x: placed.rect.x + placed.rect.width / 2.0,
        y: placed.rect.y + placed.rect.height / 2.0,
    };
    layout.drawn(placed.index).map_or(centre, |drawn| drawn.point(centre))
}

impl HarnessCore {
    /// A point of the window measured from the application's view: below and right of a `window_frame`'s title bar
    /// and border, where the view's own nodes start.
    fn in_view(&self, point: Point) -> (f32, f32) {
        let origin = self
            .hit_layout()
            .and_then(|layout| layout.get(&NodeKey::from(zelazo_app::FRAME_BODY_KEY)))
            .map_or((0.0, 0.0), |placed| (placed.rect.x, placed.rect.y));
        (point.x - origin.0, point.y - origin.1)
    }
}
