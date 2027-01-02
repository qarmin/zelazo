mod carried;

use std::{fmt, sync::Arc};

use zelazo_ir::{EventKind, Role, Value, WritingDirection};

pub use self::carried::{Carried, CarriedOver, DRAG_REST_MS, DragOver, FileDrop, Offered};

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
    /// Alt pressed and let go with nothing else in between, which goes to the menu bar. It comes when Alt goes up and never
    /// on a Mac; Alt held with another key is in `Modifiers`.
    Alt,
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
    /// Ctrl, and Command on a Mac: the one shortcuts are made with.
    pub ctrl: bool,
    /// Alt (Option on a Mac).
    pub alt: bool,
    /// The logo key: Super on Linux, Windows on Windows; on a Mac it is Control, as Command is `ctrl`.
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
    pub const CTRL_SHIFT: Self = Self {
        shift: true,
        ..Self::CTRL
    };
    pub const ALT: Self = Self {
        alt: true,
        ..Self::NONE
    };
    pub const META: Self = Self {
        meta: true,
        ..Self::NONE
    };

    /// `alt` or `meta` is held, so a character key is a shortcut and types nothing.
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
    /// How many presses in a row began the drag, as in `PointerPress`: 2 when the button stayed down after a double
    /// click.
    pub clicks: u8,
    /// The button went down on the node's part marked with `Element::grip`, which belongs `way` from where it was then.
    pub on_grip: bool,
    /// `x` and `y` for a value that is to be set finely: what the pointer goes while Shift is held counts a tenth, and how
    /// far this fell behind the pointer stays until the release. Without Shift the same as `x` and `y`.
    pub slowed: (f32, f32),
    /// How far `slowed` is from where the button went down in the window: what a box scrolled meanwhile does not count.
    /// `x - way.0` of the first step is the place in the node the button went down on, and `x` less that is how far the
    /// drag went in what scrolls with the node.
    pub way: (f32, f32),
    /// The number the node showed (`State::value`) when the button went down.
    pub began: Option<f64>,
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
    /// As [`DragMove::on_grip`]: beside the part a slider brings its thumb to the pointer, on it the thumb stays.
    pub on_grip: bool,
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
    PressInside,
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
    /// Something carried has been over the node for a while (`Element::on_drag_rest`).
    DragRest,
    /// A screen reader or a script opens or closes the node (`Element::on_expand`).
    Expand,
    /// The pointer moving with no button down (`Element::on_pointer_move`).
    PointerMove(PointerMove),
    /// The wheel (`Element::on_wheel`).
    Wheel(Wheel),
    /// A drag ended without a release (`Element::on_drag_cancel`).
    DragCancel,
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
            Self::PressInside => EventKind::PressInside,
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
            Self::DragRest => EventKind::DragRest,
            Self::Expand => EventKind::Expand,
            Self::PointerMove(_) => EventKind::PointerMove,
            Self::Wheel(_) => EventKind::Wheel,
            Self::DragCancel => EventKind::DragCancel,
        }
    }
}

/// How an event becomes a message: a fixed one, or one computed from the event's payload.
pub enum Handler<Msg> {
    Fixed(Msg),
    Map(Arc<dyn Fn(&EventData) -> Option<Msg> + Send + Sync>),
    /// The second is asked where the first wants nothing of the event.
    Either(Box<(Self, Self)>),
}

impl<Msg> Handler<Msg> {
    /// This handler, and `other` for the events it wants nothing of.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        match self {
            Self::Fixed(_) => self,
            Self::Map(_) | Self::Either(_) => Self::Either(Box::new((self, other))),
        }
    }
}

impl<Msg: Clone> Handler<Msg> {
    /// `None` when the payload is not the kind this handler was written for; the runtime never dispatches such a pair.
    pub fn call(&self, data: &EventData) -> Option<Msg> {
        match self {
            Self::Fixed(msg) => Some(msg.clone()),
            Self::Map(map) => map(data),
            Self::Either(both) => both.0.call(data).or_else(|| both.1.call(data)),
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
            Self::Either(both) => {
                let (first, second) = *both;
                Handler::Either(Box::new((first.map(change), second.map(change))))
            }
        }
    }
}

impl<Msg: Clone> Clone for Handler<Msg> {
    fn clone(&self) -> Self {
        match self {
            Self::Fixed(msg) => Self::Fixed(msg.clone()),
            Self::Map(map) => Self::Map(Arc::clone(map)),
            Self::Either(both) => Self::Either(both.clone()),
        }
    }
}

impl<Msg: fmt::Debug> fmt::Debug for Handler<Msg> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed(msg) => f.debug_tuple("Fixed").field(msg).finish(),
            Self::Map(_) => f.write_str("Map(..)"),
            Self::Either(both) => f.debug_tuple("Either").field(&both.0).field(&both.1).finish(),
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
        | EventKind::PressInside
        | EventKind::Drop
        | EventKind::DragCancel
        | EventKind::Hold
        | EventKind::PointerUp
        | EventKind::Slide
        | EventKind::Shortcut
        | EventKind::KeyUp
        | EventKind::SetValue
        | EventKind::Expand => !passive,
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
        EventKind::TextMenu => role.holds_caret(),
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
#[path = "event_tests.rs"]
mod tests;
