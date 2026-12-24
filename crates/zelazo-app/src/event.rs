use std::{fmt, sync::Arc};

use zelazo_ir::{EventKind, NodeKey, Role, Value, WritingDirection};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Tab,
    Enter,
    Space,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    Insert,
    PrintScreen,
    /// The Menu key (between the right Alt and Ctrl), which opens the context menu of the focused item like Shift+F10.
    ContextMenu,
    /// A function key, `F(1)` to `F(24)`.
    F(u8),
    Char(char),
}

impl Key {
    /// The key for what counts its places the way the text runs (a calendar, a grid of tiles): where it runs from the
    /// right, the left arrow goes on to the next one, so Left and Right change places.
    #[must_use]
    pub fn along_text(self, direction: WritingDirection) -> Self {
        match (direction, self) {
            (WritingDirection::Rtl, Self::Left) => Self::Right,
            (WritingDirection::Rtl, Self::Right) => Self::Left,
            _ => self,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    /// Alt (Option on a Mac).
    pub alt: bool,
    /// The logo key: Super on Linux, Windows on Windows, Command on a Mac.
    pub meta: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        shift: false,
        ctrl: false,
        alt: false,
        meta: false,
    };
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
    pub const ALT: Self = Self {
        alt: true,
        ..Self::NONE
    };
    pub const META: Self = Self {
        meta: true,
        ..Self::NONE
    };

    /// Alt or the logo key is held, so a character key is a shortcut and types nothing.
    pub fn is_command(self) -> bool {
        self.alt || self.meta
    }
}

/// The pointer over a node with no button down. `x` and `y` are relative to the node's top-left corner, `width` and
/// `height` are its size, as in [`PointerPress`]; `modifiers` are held now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerMove {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub modifiers: Modifiers,
}

/// The wheel or a touchpad turned over a node: `dx` and `dy` are how far content would scroll by it, in units of layout
/// (down and to the right positive), the rest is as in [`PointerMove`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub dx: f32,
    pub dy: f32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub modifiers: Modifiers,
}

/// A pointer movement with the button held, delivered to the node the press started on even when the pointer has
/// left it. `x` and `y` are relative to that node's top-left corner, `dx` and `dy` are the step since the last event;
/// `width` and `height` are the node's size, what a stretched slider maps the pointer along. A drag ends with
/// `Element::on_drop`, which carries the same fields.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DragMove {
    /// The button held: `Primary`, or another one the node asked for with `Element::pressed_by`.
    pub button: PointerButton,
    pub x: f32,
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
    pub width: f32,
    pub height: f32,
    /// The modifiers held when the button went down (Ctrl at the start of a rubber band adds to the selection).
    pub modifiers: Modifiers,
    /// The modifiers held at this step or at the release (Ctrl pressed during a drag of files copies on the drop).
    pub held: Modifiers,
    /// The first step of this drag: where the pointer went down is a step back by `dx` and `dy`.
    pub started: bool,
}

/// The value of a node with `Pan::Value` after a step of a drag or of the glide that follows a release at speed;
/// `settled` comes once, when it stopped (on a whole number for `PanValue::whole`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slide {
    pub value: f64,
    pub settled: bool,
}

/// A button of the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerButton {
    #[default]
    Primary,
    Secondary,
    Middle,
    /// The side button that goes back (button 8, the thumb button nearer the wrist).
    Back,
    /// The side button that goes forward (button 9).
    Forward,
}

/// The pointer button going down on a node. `x` and `y` are relative to the node's top-left corner; `clicks` is 1
/// for a single press, 2 for the second press of a double click, 3 for a triple click; `width` and `height` are the
/// node's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerPress {
    /// The button that went down: `Primary` for `on_pointer_down` (or the one the node asked
    /// for with `Element::pressed_by`), `Secondary` for `on_context_menu`, `Middle` for
    /// `on_middle_press`, `Back` or `Forward` for `on_nav_press`.
    pub button: PointerButton,
    pub x: f32,
    pub y: f32,
    /// Where the pointer is in the window, for what is not placed relative to the node (a menu that opens at the
    /// click and is a child of the root); measured from the application's view, below the title bar a
    /// `window_frame` draws.
    pub window_x: f32,
    pub window_y: f32,
    pub modifiers: Modifiers,
    pub clicks: u8,
    /// A finger stayed down on a text field that takes its presses itself (`Element::on_text_menu` or `on_hold` beside
    /// `on_pointer_down`): it asks for the word under it, or for the selection it is on, and the press was not told
    /// before.
    pub long_press: bool,
    pub width: f32,
    pub height: f32,
}

/// A step of a zoom gesture: two fingers spread (`scale` above 1) or pinched since the last step, a touchpad pinch, or
/// the wheel turned with Ctrl. `x` and `y` are the point it zooms around, relative to the node's top-left corner, as
/// in [`PointerPress`]. `rotation` is how far the two fingers or a touchpad turned since the last step, in radians,
/// positive clockwise on the screen (0 for the wheel and for a step that only zoomed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pinch {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotation: f32,
    pub width: f32,
    pub height: f32,
}

/// How long the button may stay down on a node before that is a hold, and when a held node is told again.
pub const HOLD_MS: u64 = 500;
pub const HOLD_REPEAT_AFTER_MS: u64 = 600;
pub const HOLD_REPEAT_EVERY_MS: u64 = 50;

/// A press that stays: what a node that listens for it (`Element::on_hold`) is told while the button is down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The button has been down for [`HOLD_MS`] (or what `Element::on_hold_after` asked for): the release will not be
    /// a click any more.
    Started,
    /// Still down: the first comes [`HOLD_REPEAT_AFTER_MS`] after the press (as much later as the hold starts later),
    /// the next ones every [`HOLD_REPEAT_EVERY_MS`]; the number counts them from 1. What a key that repeats acts on.
    Repeat(u32),
    /// The button went up after the hold had started.
    Released,
}

/// What happened to a node, with its payload; each variant belongs to exactly one [`EventKind`].
#[derive(Clone, Debug, PartialEq)]
pub enum EventData {
    Press,
    DoublePress,
    /// The secondary button (right click): where on the node, so a menu can open there.
    ContextMenu(PointerPress),
    Change(Value),
    Submit(String),
    Focus,
    Blur,
    Scroll {
        x: f64,
        y: f64,
    },
    Drag(DragMove),
    Key {
        key: Key,
        modifiers: Modifiers,
    },
    Text(String),
    PointerDown(PointerPress),
    PressOutside,
    /// Where the pointer was released after a drag, in the pressed node's coordinates (`dx`, `dy` are 0).
    Drop(DragMove),
    Hold(Hold),
    PointerUp,
    Slide(Slide),
    /// A key offered to a node that listens for shortcuts (`Element::on_shortcut`), before the focused node hears it.
    Shortcut {
        key: Key,
        modifiers: Modifiers,
    },
    /// A key let go, sent only to the node that got its press (`Element::on_key_up`).
    KeyUp {
        key: Key,
        modifiers: Modifiers,
    },
    /// Whether the pointer is now on the node or inside it (`Element::on_hover`).
    Hover(bool),
    /// Files from another application over the node or dropped on it (`Element::on_files`).
    Files(FileDrop),
    /// A step of a zoom gesture over the node (`Element::on_pinch`).
    Pinch(Pinch),
    /// The rows of a virtual list in view, from the first to one past the last (`VirtualList::on_visible`).
    Visible {
        start: usize,
        end: usize,
    },
    /// Whether the node is in view now (`Element::on_in_view`).
    InView(bool),
    /// The middle button (`Element::on_middle_press`).
    MiddlePress(PointerPress),
    /// The back or forward side button (`Element::on_nav_press`).
    NavPress(PointerPress),
    /// A finger asked for the touch menu of a text field (`Element::on_text_menu`).
    TextMenu,
    /// The number a screen reader or a script gives the node (`Element::on_set_value`).
    SetValue(f64),
    /// Something carried from another node over this one (`Element::on_drag_over`).
    DragOver(DragOver),
    /// The pointer moving with no button down (`Element::on_pointer_move`).
    PointerMove(PointerMove),
    /// The wheel (`Element::on_wheel`).
    Wheel(Wheel),
}

/// Files dragged from another application (a file manager) onto a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileDrop {
    /// Dragged over the node, not let go yet: every file so far.
    Hovered(Vec<std::path::PathBuf>),
    /// Let go over the node.
    Dropped(Vec<std::path::PathBuf>),
    /// Taken away again, or over another node now.
    Left,
}

/// What is dragged from a node that [`crate::Element::carries`], where it is over a node that listens for it. What it stands
/// for the application knows by the key: a node names its content already.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    /// The node it is dragged from, by its key in the window.
    pub from: NodeKey,
    /// Where the pointer is on this node.
    pub x: f32,
    pub y: f32,
    /// The size of this node.
    pub width: f32,
    pub height: f32,
    /// The modifiers held now (Ctrl to copy instead of moving).
    pub held: Modifiers,
}

/// Another node of the window dragged over this one.
#[derive(Clone, Debug, PartialEq)]
pub enum DragOver {
    /// Over the node, not let go yet: told at every step.
    Over(Offered),
    /// Let go over the node.
    Dropped(Offered),
    /// Taken away again, over another node now, or given up.
    Left,
}

/// What is dragged now, for a view that draws it beside the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    /// The node it is dragged from, by its key in the window.
    pub from: NodeKey,
    /// Where the pointer is in the window, below the title bar a `window_frame` draws.
    pub x: f32,
    pub y: f32,
}

impl EventData {
    pub fn kind(&self) -> EventKind {
        match self {
            Self::Press => EventKind::Press,
            Self::DoublePress => EventKind::DoublePress,
            Self::ContextMenu(_) => EventKind::ContextMenu,
            Self::Change(_) => EventKind::Change,
            Self::Submit(_) => EventKind::Submit,
            Self::Focus => EventKind::Focus,
            Self::Blur => EventKind::Blur,
            Self::Scroll { .. } => EventKind::Scroll,
            Self::Drag(_) => EventKind::Drag,
            Self::Key { .. } => EventKind::Key,
            Self::Text(_) => EventKind::Text,
            Self::PointerDown(_) => EventKind::PointerDown,
            Self::PressOutside => EventKind::PressOutside,
            Self::Drop(_) => EventKind::Drop,
            Self::Hold(_) => EventKind::Hold,
            Self::PointerUp => EventKind::PointerUp,
            Self::Slide(_) => EventKind::Slide,
            Self::Shortcut { .. } => EventKind::Shortcut,
            Self::KeyUp { .. } => EventKind::KeyUp,
            Self::Hover(_) => EventKind::Hover,
            Self::Files(_) => EventKind::Files,
            Self::Pinch(_) => EventKind::Pinch,
            Self::Visible { .. } => EventKind::Visible,
            Self::InView(_) => EventKind::InView,
            Self::MiddlePress(_) => EventKind::MiddlePress,
            Self::NavPress(_) => EventKind::NavPress,
            Self::TextMenu => EventKind::TextMenu,
            Self::SetValue(_) => EventKind::SetValue,
            Self::DragOver(_) => EventKind::DragOver,
            Self::PointerMove(_) => EventKind::PointerMove,
            Self::Wheel(_) => EventKind::Wheel,
        }
    }
}

/// How an event becomes a message: a fixed one, or one computed from the event's payload.
pub enum Handler<Msg> {
    Fixed(Msg),
    Map(Arc<dyn Fn(&EventData) -> Option<Msg> + Send + Sync>),
}

impl<Msg: Clone> Handler<Msg> {
    /// `None` when the payload is not the kind this handler was written for; the runtime never dispatches such a pair.
    pub fn call(&self, data: &EventData) -> Option<Msg> {
        match self {
            Self::Fixed(msg) => Some(msg.clone()),
            Self::Map(map) => map(data),
        }
    }
}

impl<Msg: 'static> Handler<Msg> {
    /// The handler of a part of an application as a handler of the whole: `change` wraps each of its messages.
    pub fn map<Other: 'static>(self, change: &Arc<dyn Fn(Msg) -> Other + Send + Sync>) -> Handler<Other> {
        match self {
            Self::Fixed(msg) => Handler::Fixed(change(msg)),
            Self::Map(map) => {
                let change = Arc::clone(change);
                Handler::Map(Arc::new(move |data| map(data).map(|msg| change(msg))))
            }
        }
    }
}

impl<Msg: Clone> Clone for Handler<Msg> {
    fn clone(&self) -> Self {
        match self {
            Self::Fixed(msg) => Self::Fixed(msg.clone()),
            Self::Map(map) => Self::Map(Arc::clone(map)),
        }
    }
}

impl<Msg: fmt::Debug> fmt::Debug for Handler<Msg> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed(msg) => f.debug_tuple("Fixed").field(msg).finish(),
            Self::Map(_) => f.write_str("Map(..)"),
        }
    }
}

/// Whether a node with this role can ever produce the event; a handler for one that cannot is a bug in the view.
pub fn role_accepts(role: Role, event: EventKind) -> bool {
    let passive = matches!(
        role,
        Role::Label | Role::Heading | Role::Separator | Role::ProgressBar | Role::Tooltip | Role::Caret
    );
    match event {
        EventKind::Press
        | EventKind::DoublePress
        | EventKind::ContextMenu
        | EventKind::MiddlePress
        | EventKind::NavPress
        | EventKind::Focus
        | EventKind::Blur
        | EventKind::Drag
        | EventKind::Key
        | EventKind::Text
        | EventKind::PointerDown
        | EventKind::PressOutside
        | EventKind::Drop
        | EventKind::Hold
        | EventKind::PointerUp
        | EventKind::Slide
        | EventKind::Shortcut
        | EventKind::KeyUp
        | EventKind::SetValue => !passive,
        EventKind::Change => matches!(
            role,
            Role::Checkbox
                | Role::RadioButton
                | Role::Switch
                | Role::TextInput
                | Role::TextArea
                | Role::Slider
                | Role::ComboBox
                | Role::List
                | Role::Tree
                | Role::TabList
                | Role::Tab
        ),
        EventKind::Submit => matches!(role, Role::TextInput | Role::TextArea | Role::ComboBox),
        EventKind::Scroll => matches!(
            role,
            Role::ScrollView
                | Role::List
                | Role::Table
                | Role::Tree
                | Role::TextArea
                | Role::Canvas
                | Role::TabList
                | Role::Slider
        ),
        EventKind::Visible => matches!(role, Role::List | Role::Table),
        EventKind::TextMenu => matches!(role, Role::TextInput | Role::TextArea),
        _ => true,
    }
}

const HINT_ROLES: usize = 8;

/// Names the roles that produce `kind`, so the fix is in the message and not in a search of the source.
pub(crate) fn accepting_roles_hint(kind: EventKind) -> String {
    let accepting: Vec<&str> = Role::ALL
        .iter()
        .filter(|role| role_accepts(**role, kind))
        .map(|role| role.as_str())
        .collect();
    let shown = accepting
        .iter()
        .take(HINT_ROLES)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    let more = accepting.len().saturating_sub(HINT_ROLES);
    let rest = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    format!("give the node a role that produces this event ({shown}{rest}), or remove the handler")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_payload_maps_to_its_kind() {
        assert_eq!(EventData::Press.kind(), EventKind::Press);
        assert_eq!(EventData::Change(Value::Number(1.0)).kind(), EventKind::Change);
        assert_eq!(EventData::Submit(String::new()).kind(), EventKind::Submit);
        assert_eq!(EventData::Scroll { x: 0.0, y: 1.0 }.kind(), EventKind::Scroll);
        assert_eq!(EventData::Drag(DragMove::default()).kind(), EventKind::Drag);
    }

    #[test]
    fn handlers_call_through_to_a_message() {
        let fixed = Handler::Fixed(7);
        assert_eq!(fixed.call(&EventData::Press), Some(7));
        let mapped: Handler<String> = Handler::Map(Arc::new(|data| Some(format!("{:?}", data.kind()))));
        assert_eq!(mapped.call(&EventData::Blur), Some("Blur".to_owned()));
        let picky: Handler<u8> = Handler::Map(Arc::new(|data| matches!(data, EventData::Press).then_some(1)));
        assert_eq!(picky.call(&EventData::Blur), None);
    }

    #[test]
    fn roles_accept_only_the_events_they_can_produce() {
        assert!(role_accepts(Role::Button, EventKind::Press));
        assert!(!role_accepts(Role::Label, EventKind::Press));
        assert!(role_accepts(Role::Slider, EventKind::Change));
        assert!(!role_accepts(Role::Button, EventKind::Change));
        assert!(role_accepts(Role::TextInput, EventKind::Submit));
        assert!(!role_accepts(Role::Checkbox, EventKind::Submit));
        assert!(role_accepts(Role::ScrollView, EventKind::Scroll));
        assert!(
            role_accepts(Role::Slider, EventKind::Scroll),
            "a scrub bar takes the wheel"
        );
        assert!(!role_accepts(Role::Button, EventKind::Scroll));
    }
}
