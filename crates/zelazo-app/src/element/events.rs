//! What a node answers: its event handlers, the scroll positions it asks for and how a drag moves it.

use std::{num::NonZeroU16, sync::Arc};

use zelazo_ir::{EventKind, NodeMark, Pan, PanAxis, PanValue, Value};

use super::{Element, ScrollRequest};
use crate::event::{
    DragMove, DragOver, EventData, FileDrop, Handler, Hold, Key, Modifiers, Pinch, PointerButton, PointerMove,
    PointerPress, Slide, Wheel,
};

impl<Msg> Element<Msg> {
    /// Attaches a handler and makes the node listen for the event, so the two can never disagree. A node that has one
    /// for the event already asks the new one first and the old one where that wants nothing of it, so an application can
    /// add a key to a list that has its own.
    #[must_use]
    pub fn on_event(mut self, handler: Handler<Msg>, kind: EventKind) -> Self {
        self.node.listens.insert(kind);
        let earlier = self.handlers.iter().position(|(heard, _)| *heard == kind);
        let handler = match earlier.map(|at| self.handlers.swap_remove(at).1) {
            Some(earlier) => handler.or(earlier),
            None => handler,
        };
        self.handlers.push((kind, handler));
        self
    }

    #[must_use]
    pub fn on_press(self, msg: Msg) -> Self {
        self.on_event(Handler::Fixed(msg), EventKind::Press)
    }

    /// `msg` when the pointer button goes down anywhere outside this node and its children (empty space included),
    /// before that press does anything else: how a popup closes. Also when a popup in this node ([`Element::anchored`]), or
    /// this node itself, went out of sight because its anchor was scrolled away.
    #[must_use]
    pub fn on_press_outside(self, msg: Msg) -> Self {
        self.on_event(Handler::Fixed(msg), EventKind::PressOutside)
    }

    /// `msg` when any pointer button goes down on this node or anything inside it, before that press does anything
    /// else and whatever hears the press itself: how a card among others comes to the top.
    #[must_use]
    pub fn on_press_inside(self, msg: Msg) -> Self {
        self.on_event(Handler::Fixed(msg), EventKind::PressInside)
    }

    /// `true` when the pointer comes onto this node or anything inside it, `false` when it leaves them all: moving
    /// between its children says nothing. The node becomes a pointer target, so a bare surface (a snackbar) hears
    /// it too. What pauses a snackbar's `Task::timer` while the pointer is over it.
    #[must_use]
    pub fn on_hover(self, map: impl Fn(bool) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data| match data {
            EventData::Hover(over) => Some(map(*over)),
            _ => None,
        }));
        self.on_event(handler, EventKind::Hover)
    }

    /// Files dragged from another application over this node (or inside it), dropped on it, or taken away: a drop
    /// zone. A window with no such node under the pointer gives them to the first one in the tree.
    #[must_use]
    pub fn on_files(self, map: impl Fn(&FileDrop) -> Option<Msg> + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data| match data {
            EventData::Files(drop) => map(drop),
            _ => None,
        }));
        self.on_event(handler, EventKind::Files)
    }

    /// Dragging this node carries it over the window: the nodes under the pointer that listen with
    /// [`Element::on_drag_over`] hear of it, and [`crate::ViewCx::carried`] says where it is, for a picture beside the
    /// pointer. A press that stays where it was is still a click. Escape gives the drag up. `on_drag` and `on_drop` of
    /// this node work as without it, the node it was dropped on hears first. A node that hears the press
    /// (`on_event` with `PointerDown`) and has no message for it carries nothing from there, as a list pressed beside its rows.
    #[must_use]
    pub fn carries(mut self) -> Self {
        self.node.listens.insert(EventKind::Carry);
        self
    }

    /// As [`Element::carries`], and what is dragged can also be let go on this node itself and on the nodes in it: a list
    /// of files whose rows go into a folder of the same list. Without it they hear nothing of what comes from here.
    #[must_use]
    pub fn carries_within(mut self) -> Self {
        self.node.marks.insert(NodeMark::CarriesWithin);
        self.carries()
    }

    /// Another node of the window that [`Element::carries`] dragged over this one or something inside it, let go on it,
    /// or taken away. Of nested ones the innermost hears it; `None` for what this node does not take, which the pointer then shows
    /// ([`zelazo_ir::Cursor::NotAllowed`]).
    #[must_use]
    pub fn on_drag_over(self, map: impl Fn(&DragOver) -> Option<Msg> + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data| match data {
            EventData::DragOver(drag) => map(drag),
            _ => None,
        }));
        self.on_event(handler, EventKind::DragOver)
    }

    /// `msg` once, when something of the window that [`Element::carries`] has been over this node or something inside it
    /// for [`crate::DRAG_REST_MS`]: what is closed opens, so that the thing can be let go inside. Of nested ones the innermost
    /// hears it. It says nothing about where the thing can be dropped, so [`Element::on_drag_over`] of this node or of one
    /// around it goes on as without it. `collapsing`, `tabs` and `tree_view` do this by themselves.
    #[must_use]
    pub fn on_drag_rest(self, msg: Msg) -> Self {
        self.on_event(Handler::Fixed(msg), EventKind::DragRest)
    }

    #[must_use]
    pub fn on_double_press(self, msg: Msg) -> Self {
        self.on_event(Handler::Fixed(msg), EventKind::DoublePress)
    }

    /// A right click on this node or inside it, with the position relative to this node (and in the window, `window_x`
    /// and `window_y`): where its menu opens.
    #[must_use]
    pub fn on_context_menu(self, map: impl Fn(PointerPress) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::ContextMenu(press) => Some(map(*press)),
            _ => None,
        }));
        self.on_event(handler, EventKind::ContextMenu)
    }

    /// A finger asks for the touch menu of this text field: it stayed on the field (which takes the word under it), tapped
    /// the caret of the focused field where it already stood, or tapped twice and took a word. With an `on_hold` of the
    /// field's own a hold is only told there.
    #[must_use]
    pub fn on_text_menu(self, msg: Msg) -> Self {
        self.on_event(Handler::Fixed(msg), EventKind::TextMenu)
    }

    /// A number given to this node outright, by a screen reader or a script (`Harness::set_value`, `set_value` of the
    /// control protocol), which know no pointer position for it. It may lie outside `State::limits`. A node that shows a
    /// number (`State::value`) also gets it back this way when Escape or a lost finger ends the drag that changed it,
    /// unless it listens for [`Self::on_drag_cancel`].
    #[must_use]
    pub fn on_set_value(self, map: impl Fn(f64) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::SetValue(value) => Some(map(*value)),
            _ => None,
        }));
        self.on_event(handler, EventKind::SetValue)
    }

    /// `msg` when a screen reader or a script opens this closed node, or closes the open one (`Harness::set_expanded`). A
    /// node that says whether it is open (`State::expanded`) needs it only when a press in its middle does not do that:
    /// a row of a tree, which a press selects.
    #[must_use]
    pub fn on_expand(self, msg: Msg) -> Self {
        self.on_event(Handler::Fixed(msg), EventKind::Expand)
    }

    /// A click of the middle button on this node or inside it, with the position as for `on_context_menu`.
    #[must_use]
    pub fn on_middle_press(self, map: impl Fn(PointerPress) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::MiddlePress(press) => Some(map(*press)),
            _ => None,
        }));
        self.on_event(handler, EventKind::MiddlePress)
    }

    /// A press of `button` (`Secondary` or `Middle`) on this node lasts, as one of the main button does: the node hears
    /// `on_pointer_down`, `on_drag`, `on_drop` and `on_pointer_up` for it, and `PointerPress::button` and
    /// `DragMove::button` say which button it is. A canvas dragged by the middle button, a hint shown while the right one
    /// is down. A node inside that answers the button (`on_context_menu`, `on_middle_press`) goes first; on this node
    /// itself the menu or the middle click then waits for a release where the button went down. A click (`on_press`), the
    /// focus and the selection stay the main button's.
    #[must_use]
    pub fn pressed_by(mut self, button: PointerButton) -> Self {
        match button {
            PointerButton::Secondary => self.node.listens.insert(EventKind::PressedBySecondary),
            PointerButton::Middle => self.node.listens.insert(EventKind::PressedByMiddle),
            PointerButton::Primary | PointerButton::Back | PointerButton::Forward => false,
        };
        self
    }

    /// The pointer moving over this node or inside it with no button down, at most once a frame; `None` for a move that
    /// changes nothing. Of nested listeners the innermost hears it. A view that only draws something at the pointer reads
    /// `ViewCx::pointer_over` instead and needs no message.
    #[must_use]
    pub fn on_pointer_move(self, map: impl Fn(PointerMove) -> Option<Msg> + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::PointerMove(moved) => map(*moved),
            _ => None,
        }));
        self.on_event(handler, EventKind::PointerMove)
    }

    /// The wheel turned over this node or inside it, summed over a frame: a number, a zoom slider or a row of tabs that
    /// steps by it. What scrolls inside the node goes first; `None` lets the wheel through to what is around it.
    #[must_use]
    pub fn on_wheel(self, map: impl Fn(Wheel) -> Option<Msg> + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Wheel(wheel) => map(*wheel),
            _ => None,
        }));
        self.on_event(handler, EventKind::Wheel)
    }

    /// The back or forward side button of a mouse on this node or inside it (`PointerPress::button` is
    /// `PointerButton::Back` or `Forward`), with the position as for `on_context_menu`: a file manager or a browser
    /// goes back or forward in the pane under the pointer.
    #[must_use]
    pub fn on_nav_press(self, map: impl Fn(PointerPress) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::NavPress(press) => Some(map(*press)),
            _ => None,
        }));
        self.on_event(handler, EventKind::NavPress)
    }

    #[must_use]
    pub fn on_focus(self, msg: Msg) -> Self {
        self.on_event(Handler::Fixed(msg), EventKind::Focus)
    }

    #[must_use]
    pub fn on_blur(self, msg: Msg) -> Self {
        self.on_event(Handler::Fixed(msg), EventKind::Blur)
    }

    #[must_use]
    pub fn on_change(self, map: impl Fn(Value) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Change(value) => Some(map(value.clone())),
            _ => None,
        }));
        self.on_event(handler, EventKind::Change)
    }

    #[must_use]
    pub fn on_submit(self, map: impl Fn(&str) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Submit(text) => Some(map(text)),
            _ => None,
        }));
        self.on_event(handler, EventKind::Submit)
    }

    /// Asks the framework to scroll this node to `y` (clamped to its content) whenever `request` differs from the last
    /// request it applied; a changing number is how a view says "reveal this again" without fighting the user's wheel.
    /// A node that was gone and comes back goes there again, unless its content has a place (`ViewCx::scroll_place`).
    #[must_use]
    pub fn scroll_to(mut self, request: u64, y: f64) -> Self {
        self.scroll_to = Some(ScrollRequest { request, x: None, y });
        self
    }

    /// Like `scroll_to`, on both axes.
    #[must_use]
    pub fn scroll_to_point(mut self, request: u64, x: f64, y: f64) -> Self {
        self.scroll_to = Some(ScrollRequest { request, x: Some(x), y });
        self
    }

    /// A shortcut of the window: every key pressed, whatever has focus, is offered to `map` before the focused node
    /// hears it, and a key `map` gives a message for goes no further. Of several such nodes the last in the tree is
    /// asked first. Return `None` for plain characters, or nothing can be typed.
    #[must_use]
    pub fn on_shortcut(self, map: impl Fn(Key, Modifiers) -> Option<Msg> + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Shortcut { key, modifiers } => map(*key, *modifiers),
            _ => None,
        }));
        self.on_event(handler, EventKind::Shortcut)
    }

    /// Takes over keyboard input: every key pressed while this node has focus becomes `map(key, modifiers)`, or nothing.
    /// The keys the focused node leaves go to the nearest node around it that wants them, except Enter, Space and Tab
    /// without Ctrl or Alt, and what a focused text field edits with (letters, Backspace, Delete, Left and Right, Ctrl+Z, ...): so a page
    /// can have plain letters as its shortcuts. Tab stops at a container that hears only keys when nothing in it is a Tab stop.
    #[must_use]
    pub fn on_key(self, map: impl Fn(Key, Modifiers) -> Option<Msg> + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Key { key, modifiers } => map(*key, *modifiers),
            _ => None,
        }));
        self.on_event(handler, EventKind::Key)
    }

    /// [`Element::on_key`] asked before the handler for keys the element already has, which gets the keys `map` leaves: how
    /// a wrapper of a field takes a few of its keys.
    #[must_use]
    pub fn on_key_first(mut self, map: impl Fn(Key, Modifiers) -> Option<Msg> + Send + Sync + 'static) -> Self
    where
        Msg: Clone + Send + Sync + 'static,
    {
        let place = self.handlers.iter().position(|(kind, _)| *kind == EventKind::Key);
        let Some(then) = place.map(|place| self.handlers.remove(place).1) else {
            return self.on_key(map);
        };
        let handler = Handler::Map(Arc::new(move |data: &EventData| {
            let first = match data {
                EventData::Key { key, modifiers } => map(*key, *modifiers),
                _ => None,
            };
            first.or_else(|| then.call(data))
        }));
        self.on_event(handler, EventKind::Key)
    }

    /// A key let go after its press went to this node (its own `on_key`, a key it took as the focused node or a
    /// shortcut it mapped): a momentary action held while the key is down. Shortcuts never hear releases.
    #[must_use]
    pub fn on_key_up(self, map: impl Fn(Key, Modifiers) -> Option<Msg> + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::KeyUp { key, modifiers } => map(*key, *modifiers),
            _ => None,
        }));
        self.on_event(handler, EventKind::KeyUp)
    }

    /// Text typed while this node has focus, including what an input method composed.
    #[must_use]
    pub fn on_text(self, map: impl Fn(&str) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Text(text) => Some(map(text)),
            _ => None,
        }));
        self.on_event(handler, EventKind::Text)
    }

    /// The pointer button going down on this node, with the position inside it: what a text view needs to place a
    /// caret. The click that may follow is still reported through `on_press`.
    #[must_use]
    pub fn on_pointer_down(self, map: impl Fn(PointerPress) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::PointerDown(press) => Some(map(*press)),
            _ => None,
        }));
        self.on_event(handler, EventKind::PointerDown)
    }

    /// The release that ends a drag started on this node, with where the pointer is (relative to this node, so it
    /// may lie outside it): a dragged tab, card or file lands there. The button has to move while held, else
    /// the release is a press; a node that wants to follow the moves too listens with [`Self::on_drag`].
    #[must_use]
    pub fn on_drop(self, map: impl Fn(DragMove) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Drop(drop) => Some(map(*drop)),
            _ => None,
        }));
        self.on_event(handler, EventKind::Drop)
    }

    /// `msg` when a drag of this node ends without a release, instead of `on_drop`: Escape was pressed, or the finger was
    /// taken away by the system or by a second one that began a zoom. What the drag changed goes back to where it was.
    /// Escape takes a drag back only from a node that listens for this; the release after it is told to nobody.
    #[must_use]
    pub fn on_drag_cancel(self, msg: Msg) -> Self {
        self.on_event(Handler::Fixed(msg), EventKind::DragCancel)
    }

    /// The button staying down on this node (see [`Hold`]): `map` picks what it wants to hear of, e.g. only
    /// `Hold::Started` to open something, or `Hold::Repeat` for a key that repeats. Once a hold has started the
    /// release is not a press.
    #[must_use]
    pub fn on_hold(self, map: impl Fn(Hold) -> Option<Msg> + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Hold(hold) => map(*hold),
            _ => None,
        }));
        self.on_event(handler, EventKind::Hold)
    }

    /// [`Element::on_hold`] with the hold starting `ms` after the press instead of [`crate::HOLD_MS`]: a release before
    /// that is still a click (a tumbler whose wheel opens after 800 ms). The repeats keep their distance from the start.
    #[must_use]
    pub fn on_hold_after(mut self, ms: u16, map: impl Fn(Hold) -> Option<Msg> + Send + Sync + 'static) -> Self {
        self.node.hold_ms = NonZeroU16::new(ms).or(Some(NonZeroU16::MIN));
        self.on_hold(map)
    }

    /// `msg` when the button that went down on this node goes up, wherever the pointer is then, or when the press is
    /// lost (the pointer leaves the window, the finger starts to scroll). With `on_pointer_down` this is a momentary
    /// control: a jog button moves while it is held and stops however the press ends. A click still follows.
    /// A finger in a box that scrolls starts it once it rests, lifts or drags; one that swipes on starts and stops nothing.
    #[must_use]
    pub fn on_pointer_up(self, msg: Msg) -> Self {
        self.on_event(Handler::Fixed(msg), EventKind::PointerUp)
    }

    /// The part a node around this one is dragged by, a thumb on its track: see [`crate::DragMove::on_grip`].
    #[must_use]
    pub fn grip(mut self) -> Self {
        self.node.pan = Pan::Grip;
        self
    }

    /// The drag of this node (`on_drag`) means something along `axis` only, as that of a slider: a finger that starts
    /// here and moves mostly across it scrolls the page around the node, which then hears neither the press nor a drag.
    #[must_use]
    pub fn drags_along(mut self, axis: PanAxis) -> Self {
        self.node.pan = Pan::Along(axis);
        self
    }

    /// The drag of this node (`on_drag`) is a mouse's: a finger that moves over it scrolls the page or the list, which a
    /// drag that means something everywhere on it, a rubber band, would make impossible. Where nothing scrolls under the
    /// finger it drags as a mouse does.
    #[must_use]
    pub fn drag_yields_to_scroll(mut self) -> Self {
        self.node.pan = Pan::Yields;
        self
    }

    /// Pointer movement while the button that went down on this node is still held. The node stays in the view under its
    /// key until the release: when it is gone, or came back under another key, the nearest node around it that hears drags
    /// gets the rest. What is shown at the place the drag has reached is therefore another node, drawn beside this one.
    #[must_use]
    pub fn on_drag(self, map: impl Fn(DragMove) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Drag(drag) => Some(map(*drag)),
            _ => None,
        }));
        self.on_event(handler, EventKind::Drag)
    }

    /// A drag from this node held near the edge of the box that scrolls it (or, without one, of the first scrolling box
    /// inside it), or past it, scrolls that box, faster the further it is, and the node hears `on_drag` as it moves under the pointer: a row carried to a place that is not
    /// in view. Selecting text does it by itself. What is [carried](Self::carries) over another box that takes it scrolls that
    /// one, asked for or not. A node beside the rows of a table (its header) scrolls them sideways, once
    /// it is dragged towards that side.
    #[must_use]
    pub fn drag_scrolls_at_edges(mut self) -> Self {
        self.node.listens.insert(EventKind::DragScroll);
        self
    }

    /// Scrolling this node follows a dragging pointer, mouse or finger, and a release at speed glides on with
    /// deceleration on the application's clock (Qt `Flickable`); a press that moved further than a tap clicks nothing
    /// under it. `rows` makes it rest on multiples of that many units. The node must scroll (`Overflow::Scroll` or
    /// `ScrollHidden`); desktop lists leave this out and scroll by the wheel.
    #[must_use]
    pub fn drag_scrolls(mut self, rows: Option<f32>) -> Self {
        self.node.pan = rows.map_or(Pan::Scroll, Pan::ScrollRows);
        self
    }

    /// As `drag_scrolls`, turning pages of `page` units: a quick release goes on to the next page the way it moves, a
    /// slow one back to the nearest page (Qt `SwipeView`). The wheel moves it too, and once it rests the page turns on. Pages as wide as the box make a pager of a row of screens.
    #[must_use]
    pub fn drag_pages(mut self, page: f32) -> Self {
        self.node.pan = Pan::ScrollPages(page);
        self
    }

    /// As `drag_scrolls`, and a drag past an end pulls the content on at half the finger's speed, springing back
    /// when let go (`Pan::ElasticScroll`); the scroll offset, the scroll bar and the `Scroll` events stay at the end.
    #[must_use]
    pub fn drag_scrolls_elastic(mut self, rows: Option<f32>) -> Self {
        self.node.pan = Pan::ElasticScroll { rows };
        self
    }

    /// When the focus moves to a node inside this scrolling node that it hides (below an on-screen keyboard that made
    /// it shorter, or scrolled away), it scrolls by itself as `reveal` says; without this call only for the focus the
    /// keyboard or the application moved. A user who scrolls the focused node away again is left alone until the next key
    /// that types or moves a caret in it, and with `RevealFocus::End` until the focus moves.
    #[must_use]
    pub fn reveals_focus(mut self, reveal: zelazo_ir::RevealFocus) -> Self {
        self.node.reveal_focus = reveal;
        self
    }

    /// A value moved by dragging along `value.axis` (`value.unit` units of layout per unit of value), gliding on
    /// after a release at speed and resting on a whole number when `value.whole`: the wheel of a tumbler. `map` hears
    /// every step ([`Slide`]); the application keeps the value and hands it back in `value.value`. A tap is still a
    /// press and a long press still a hold.
    #[must_use]
    pub fn on_slide(mut self, value: PanValue, map: impl Fn(Slide) -> Msg + Send + Sync + 'static) -> Self {
        self.node.pan = Pan::Value(Box::new(value));
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Slide(slide) => Some(map(*slide)),
            _ => None,
        }));
        self.on_event(handler, EventKind::Slide)
    }

    /// Steps of a zoom gesture over this node or inside it ([`Pinch`]): two fingers on a touch screen, a touchpad pinch,
    /// or the wheel turned with Ctrl, which then scrolls nothing.
    #[must_use]
    pub fn on_pinch(self, map: impl Fn(Pinch) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Pinch(pinch) => Some(map(*pinch)),
            _ => None,
        }));
        self.on_event(handler, EventKind::Pinch)
    }

    /// The plain wheel over this node zooms its pinch listener ([`Self::on_pinch`]) and the wheel with Ctrl scrolls,
    /// the other way round than by default: an image viewer. Needs `on_pinch` on this node or above it.
    #[must_use]
    pub fn wheel_zooms(mut self) -> Self {
        self.node.listens.insert(EventKind::WheelZoom);
        self
    }

    #[must_use]
    pub fn on_scroll(self, map: impl Fn(f64, f64) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Scroll { x, y } => Some(map(*x, *y)),
            _ => None,
        }));
        self.on_event(handler, EventKind::Scroll)
    }

    /// The rows of a virtual list that are in view changed: when the list is first built, when it is scrolled, and
    /// when it is resized (`VirtualList`); the range runs from the first visible row to one past the last, without
    /// the overscan.
    #[must_use]
    pub fn on_visible(self, map: impl Fn(std::ops::Range<usize>) -> Msg + Send + Sync + 'static) -> Self {
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::Visible { start, end } => Some(map(*start..*end)),
            _ => None,
        }));
        self.on_event(handler, EventKind::Visible)
    }

    /// Hears `true` when this node comes into view and `false` when it goes out of it again, after the frame that shows
    /// it; `map` picks what it wants to know, e.g. only `true` to load what the node is to show. In view is any part of
    /// its box that the window and the boxes that clip it leave, or that `ahead` units more of each would: with 400
    /// the next page of a feed can be there before its reader. A box without a size counts by where it is.
    ///
    /// A node is told once while it stays in view, by its key: a row at the end of a feed that asks for more needs
    /// another key per page (`more-3`), or a page too short to push it out of view would be the last. A node taken
    /// out of the view is not told that it went. The rows of a `virtual_list` are only built when in sight, so
    /// there [`Self::on_visible`] of the list is what to use.
    #[must_use]
    pub fn on_in_view(mut self, ahead: f32, map: impl Fn(bool) -> Option<Msg> + Send + Sync + 'static) -> Self {
        // The cast takes a negative number and NaN for 0 and stops at the most a `u16` holds.
        self.node.view_margin = ahead.ceil() as u16;
        let handler = Handler::Map(Arc::new(move |data: &EventData| match data {
            EventData::InView(in_view) => map(*in_view),
            _ => None,
        }));
        self.on_event(handler, EventKind::InView)
    }
}
