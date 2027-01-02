//! The buttons of a mouse beside the main one, and the keys that ask for a context menu as the right one does.

use zelazo_app::{AnyMsg, EventData, Modifiers, PointerButton, PointerPress};
use zelazo_ir::{EventKind, NodeKey, Role};
use zelazo_layout::{Layout, Point, Rect};

use crate::{
    HarnessError,
    cause::Reason,
    harness::HarnessCore,
    input::{KeyOutcome, ancestors_and_self},
    selector::Selector,
};

pub(crate) type Wrap = fn(PointerPress) -> EventData;

/// What a click of the button is to a node.
pub(crate) fn click_of_button(button: PointerButton) -> (EventKind, Wrap) {
    match button {
        PointerButton::Middle => (EventKind::MiddlePress, EventData::MiddlePress),
        PointerButton::Back | PointerButton::Forward => (EventKind::NavPress, EventData::NavPress),
        PointerButton::Primary | PointerButton::Secondary => (EventKind::ContextMenu, EventData::ContextMenu),
    }
}

/// A focused node taller than this is a box of things: the menu of the menu key opens inside it, not under it.
const TALLEST_CONTROL: f32 = 64.0;
/// How far into a selected row the menu of the menu key opens, so that a click would hit the row there.
const INTO_ROW: f32 = 24.0;

impl HarnessCore {
    /// A right click: menus open elsewhere close first, then the nearest node at or above the point that wants a
    /// context menu gets one, with the position inside it. Returns the message, `None` when no node wants one.
    pub fn context_click(&mut self, selector: impl Into<Selector>) -> Result<Option<AnyMsg>, HarnessError> {
        self.click_of(selector.into(), PointerButton::Secondary)
    }

    /// A middle click: the nearest node at or above the point that listens for it gets the position inside it; where
    /// none does, a text field there takes the primary selection.
    pub fn middle_click(&mut self, selector: impl Into<Selector>) -> Result<Option<AnyMsg>, HarnessError> {
        self.click_of(selector.into(), PointerButton::Middle)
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
        self.side_press(selector.into(), button, Modifiers::NONE)
    }

    /// Puts another button than the main one down: a node that takes it for a click hears it now, one that asked for
    /// presses of it (`Element::pressed_by`) holds it until [`HarnessCore::button_up`], and `drag_to` drags it meanwhile.
    /// While a button is held on a node, another one starts nothing there.
    pub fn button_down(
        &mut self,
        selector: impl Into<Selector>,
        button: PointerButton,
        modifiers: Modifiers,
    ) -> Result<Option<AnyMsg>, HarnessError> {
        match button {
            PointerButton::Primary => self.press_at(selector, modifiers, 1).map(|()| None),
            _ => self.side_press(selector.into(), button, modifiers),
        }
    }

    /// Lets the button of [`HarnessCore::button_down`] go.
    pub fn button_up(
        &mut self,
        selector: impl Into<Selector>,
        button: PointerButton,
    ) -> Result<Option<AnyMsg>, HarnessError> {
        if button == PointerButton::Primary {
            return self.release(selector);
        }
        let steers = button == PointerButton::Middle && self.middle_scroll_held();
        if self.held_button() != Some(button) && !steers {
            return Ok(None);
        }
        let aim = self.aim(selector)?;
        let point = self.point_of(&aim)?;
        if steers {
            return self.release_middle_scroll(point).map(|()| None);
        }
        self.let_go(point)
    }

    fn click_of(&mut self, selector: Selector, button: PointerButton) -> Result<Option<AnyMsg>, HarnessError> {
        let pressed = self.side_press(selector, button, Modifiers::NONE)?;
        if self.middle_scroll_held() {
            self.release_middle_scroll(None)?;
        }
        if self.held_button() != Some(button) {
            return Ok(pressed);
        }
        Ok(self.let_go(None)?.or(pressed))
    }

    fn side_press(
        &mut self,
        selector: Selector,
        button: PointerButton,
        modifiers: Modifiers,
    ) -> Result<Option<AnyMsg>, HarnessError> {
        self.close_hints(Reason::Pointer);
        let (kind, wrap) = click_of_button(button);
        let aim = self.aim(selector)?;
        let point = self
            .point_of(&aim)?
            .ok_or_else(|| HarnessError::NoSuchNode("a point to click".to_owned()))?;
        if self.end_middle_scroll() {
            self.pointer = None;
            return self.hover((point.x, point.y)).map(|()| None);
        }
        self.ensure_frame()?;
        let wanting = match self.hit_layout() {
            Some(layout) => layout
                .hit_chain(point)
                .iter()
                .map(|placed| placed.key.clone())
                .find(|key| self.handles(key, kind) || self.takes_button(key, button)),
            None => None,
        };
        let target = wanting.as_ref().or(aim.target.as_ref());
        let landed = self.landed(target, Some(point));
        self.press_outside(target, landed.as_ref())?;
        self.press_inside(landed.as_ref())?;
        let Some(key) = wanting else {
            if button == PointerButton::Middle {
                let pasted = match &aim.target {
                    Some(field) => self.paste_selection(field, point)?,
                    None => false,
                };
                if !pasted {
                    self.start_middle_scroll(point);
                }
            }
            return Ok(None);
        };
        if self.takes_button(&key, button) {
            return self.hold_button(&key, point, button, modifiers);
        }
        self.send_side_press(&key, point, button, modifiers, wrap)
    }

    pub(crate) fn send_side_press(
        &mut self,
        key: &NodeKey,
        point: Point,
        button: PointerButton,
        modifiers: Modifiers,
        wrap: Wrap,
    ) -> Result<Option<AnyMsg>, HarnessError> {
        let (x, y, (width, height)) = self.local_and_size(key, point)?;
        let (window_x, window_y) = self.in_view(point);
        let press = PointerPress {
            button,
            x,
            y,
            window_x,
            window_y,
            modifiers,
            clicks: 1,
            long_press: false,
            on_grip: self.on_grip(key, point),
            width,
            height,
        };
        self.tell(key, &wrap(press))
    }

    /// The menu key and Shift+F10: the context menu of the focused node, or of the nearest one around it that has one,
    /// as a browser's, Qt's and GTK's, where the caret, the selected row or the control is.
    pub(crate) fn menu_key(&mut self) -> Result<KeyOutcome<AnyMsg>, HarnessError> {
        let Some(focus) = self.runtime.ui().focus.clone() else {
            return Ok(KeyOutcome::Ignored);
        };
        let wanting = ancestors_and_self(self.runtime.node(), &focus)
            .into_iter()
            .find(|key| self.handles(key, EventKind::ContextMenu));
        let Some(key) = wanting else {
            return Ok(KeyOutcome::Ignored);
        };
        self.ensure_frame()?;
        let (selected, on_title) = (self.selected_within(&focus), self.is_on_title());
        let Some(point) = self
            .hit_layout()
            .and_then(|layout| menu_point(layout, &focus, &selected, on_title))
        else {
            return Ok(KeyOutcome::Ignored);
        };
        self.send_side_press(
            &key,
            point,
            PointerButton::Secondary,
            Modifiers::NONE,
            EventData::ContextMenu,
        )
        .map(|sent| sent.map_or(KeyOutcome::Ignored, KeyOutcome::Message))
    }

    fn selected_within(&self, key: &NodeKey) -> Vec<NodeKey> {
        let mut selected = Vec::new();
        if let Some(node) = self.runtime.node().find(key) {
            node.visit_indexed(|inner, _| {
                // The title a table is sorted by is no row of it.
                if inner.state.selected && inner.role != Role::ColumnHeader {
                    selected.push(inner.key.clone());
                }
            });
        }
        selected
    }
}

/// Where the menu key asks for a menu: at the caret, on the selected row, in the middle of a large node or of a title, whose
/// bottom edge is the first row's, and else under the control.
fn menu_point(layout: &Layout, focus: &NodeKey, selected: &[NodeKey], on_title: bool) -> Option<Point> {
    let shown = |key: &NodeKey| -> Option<Rect> {
        let placed = layout.get(key).filter(|placed| placed.visible)?;
        placed
            .clip
            .map_or(Some(placed.rect), |clip| placed.rect.intersect(clip))
    };
    if let Some(caret) = shown(&NodeKey::joined(focus.as_str(), "-caret")) {
        return Some(Point {
            x: caret.x,
            y: caret.bottom(),
        });
    }
    if let Some(row) = selected.iter().filter(|key| *key != focus).find_map(shown) {
        return Some(Point {
            x: row.x + INTO_ROW.min(row.width / 2.0),
            y: row.y + row.height / 2.0,
        });
    }
    let control = shown(focus)?;
    Some(if on_title || control.height > TALLEST_CONTROL {
        Point {
            x: control.x + control.width / 2.0,
            y: control.y + control.height / 2.0,
        }
    } else {
        Point {
            x: control.x,
            y: control.bottom(),
        }
    })
}
