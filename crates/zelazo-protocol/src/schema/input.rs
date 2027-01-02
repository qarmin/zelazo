use serde::{Deserialize, Serialize};
use zelazo_test::Pose;

use super::SelectorDto;

const fn no_zoom() -> f32 {
    1.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyDto {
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
    ContextMenu,
    /// Alt pressed and let go alone.
    Alt,
    F(u8),
    Char(char),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModifiersDto {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonDto {
    #[default]
    Primary,
    Secondary,
    Middle,
}

impl ButtonDto {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if passes a reference"
    )]
    fn is_primary(&self) -> bool {
        *self == Self::Primary
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ValueDto {
    Number(f64),
    Text(String),
}

/// One scripted input, chosen by `action`: `{"action": "click", "target": {"key": "save"}}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum InputDto {
    Click {
        target: SelectorDto,
        /// Keys held during the click, such as Shift to extend a selection.
        #[serde(default)]
        modifiers: ModifiersDto,
        /// 2 for a double click, 3 for a triple click; modifiers apply to single clicks only.
        #[serde(default)]
        clicks: Option<u8>,
    },
    /// Press at `from`, move to `to` with the button held, release there. With `ms` the move takes that long on the
    /// application's clock, a step a frame, and the release keeps its speed: a flick, which glides on.
    Drag {
        from: SelectorDto,
        to: SelectorDto,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ms: Option<u64>,
        /// Another button than the main one needs a node that takes it (`Element::pressed_by`).
        #[serde(default, skip_serializing_if = "ButtonDto::is_primary")]
        button: ButtonDto,
    },
    /// A finger put down at `from`, moved to `to` and lifted: what lies under it scrolls with it, and nothing is
    /// clicked unless the finger barely moved. With `ms` a flick, as for `Drag`.
    Swipe {
        from: SelectorDto,
        to: SelectorDto,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ms: Option<u64>,
    },
    /// The button put down on `target`, the application's clock moved on by `ms` (600 when left out) and the button
    /// let go: a long press, with every repeat that falls into that time.
    Hold {
        target: SelectorDto,
        #[serde(default)]
        ms: Option<u64>,
    },
    Hover {
        target: SelectorDto,
    },
    PressDown {
        target: SelectorDto,
        /// Another button than the main one needs a node that takes it (`Element::pressed_by`).
        #[serde(default, skip_serializing_if = "ButtonDto::is_primary")]
        button: ButtonDto,
    },
    /// The pointer moved over the target with the button of `PressDown` still held, so that what is dragged can be
    /// looked at half way; `Release` over the target lets go.
    DragOver {
        target: SelectorDto,
    },
    /// The target hovered, held down in its middle or focused as Tab focuses it; it stays so until `pointer_leave`
    /// or the next input.
    Pose {
        target: SelectorDto,
        pose: Pose,
    },
    /// Files dragged from another application over the target (its middle, or a point), not let go: the nearest
    /// node there that listens for files hears them (`Element::on_files`), or the first such node in the tree.
    HoverFiles {
        target: SelectorDto,
        paths: Vec<String>,
    },
    /// Files dragged from another application and let go over the target.
    DropFiles {
        target: SelectorDto,
        paths: Vec<String>,
    },
    /// A step of a zoom gesture by `scale` around the target (its middle, or a point): two fingers spread (above 1) or
    /// pinched (below 1), and turned by `rotation` radians (clockwise, default 0). The nearest node there that listens
    /// for pinches hears it (`Element::on_pinch`).
    Pinch {
        target: SelectorDto,
        #[serde(default = "no_zoom")]
        scale: f32,
        #[serde(default)]
        rotation: f32,
    },
    /// A right click: the nearest node at or above the target that wants a context menu gets one.
    ContextClick {
        target: SelectorDto,
    },
    /// A middle click: the nearest node at or above the target that listens for it (`Element::on_middle_press`).
    MiddleClick {
        target: SelectorDto,
    },
    /// The back side button of a mouse: the nearest node at or above the target with `Element::on_nav_press`.
    BackClick {
        target: SelectorDto,
    },
    /// The forward side button of a mouse, as `BackClick`.
    ForwardClick {
        target: SelectorDto,
    },
    Release {
        target: SelectorDto,
        #[serde(default, skip_serializing_if = "ButtonDto::is_primary")]
        button: ButtonDto,
    },
    Focus {
        target: SelectorDto,
    },
    /// Text typed into the target, or without one into what has the focus, as a keyboard does.
    TypeText {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<SelectorDto>,
        text: String,
    },
    /// A number for a slider, a number box or a spin box, or a text for a text field in place of the one it holds.
    SetValue {
        target: SelectorDto,
        value: ValueDto,
    },
    Key {
        key: KeyDto,
        #[serde(default)]
        modifiers: ModifiersDto,
    },
    /// The key let go: only the node that got its press hears it (`Element::on_key_up`), never a shortcut.
    KeyUp {
        key: KeyDto,
        #[serde(default)]
        modifiers: ModifiersDto,
    },
    Scroll {
        target: SelectorDto,
        dx: f32,
        dy: f32,
    },
    PointerLeave,
    /// An input method shows `text` as being composed in the focused text field; an empty text cancels it.
    ImePreedit {
        text: String,
        /// Byte offset of the input method's cursor in `text`; at its end when left out.
        #[serde(default)]
        cursor: Option<usize>,
        /// Byte offset in `text` where the active segment (the clause being converted) that starts at `cursor` ends;
        /// a caret when left out.
        #[serde(default)]
        cursor_end: Option<usize>,
    },
    /// The input method types `text` into the focused text field and the composition ends.
    ImeCommit {
        text: String,
    },
}
