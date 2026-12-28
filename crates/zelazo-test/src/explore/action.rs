use serde::{Deserialize, Serialize};
use zelazo_app::{AnyMsg, HOLD_MS, HOLD_REPEAT_AFTER_MS, Key, Modifiers};
use zelazo_ir::{EventKind, NodeKey};

use crate::{HarnessError, harness::HarnessCore, selector::Selector};

/// The keys an explorer presses, each as a person would.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Press {
    Tab,
    ShiftTab,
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
    Undo,
    Redo,
}

impl Press {
    pub(crate) const ON_FOCUSED: [Self; 15] = [
        Self::Enter,
        Self::Space,
        Self::Escape,
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::Home,
        Self::End,
        Self::PageUp,
        Self::PageDown,
        Self::Backspace,
        Self::Delete,
        Self::Undo,
        Self::Redo,
    ];

    fn key(self) -> (Key, Modifiers) {
        match self {
            Self::Tab => (Key::Tab, Modifiers::NONE),
            Self::ShiftTab => (Key::Tab, Modifiers::SHIFT),
            Self::Enter => (Key::Enter, Modifiers::NONE),
            Self::Space => (Key::Space, Modifiers::NONE),
            Self::Escape => (Key::Escape, Modifiers::NONE),
            Self::Up => (Key::Up, Modifiers::NONE),
            Self::Down => (Key::Down, Modifiers::NONE),
            Self::Left => (Key::Left, Modifiers::NONE),
            Self::Right => (Key::Right, Modifiers::NONE),
            Self::Home => (Key::Home, Modifiers::NONE),
            Self::End => (Key::End, Modifiers::NONE),
            Self::PageUp => (Key::PageUp, Modifiers::NONE),
            Self::PageDown => (Key::PageDown, Modifiers::NONE),
            Self::Backspace => (Key::Backspace, Modifiers::NONE),
            Self::Delete => (Key::Delete, Modifiers::NONE),
            Self::Undo => (Key::Char('z'), Modifiers::CTRL),
            Self::Redo => (Key::Char('y'), Modifiers::CTRL),
        }
    }
}

/// One thing the explorer did, by node key so a record outlives a change of layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Click {
        key: NodeKey,
    },
    DoubleClick {
        key: NodeKey,
    },
    ContextClick {
        key: NodeKey,
    },
    /// A press held until the node's hold began to repeat, then let go.
    Hold {
        key: NodeKey,
    },
    Hover {
        key: NodeKey,
    },
    Scroll {
        key: NodeKey,
        dx: f32,
        dy: f32,
    },
    Type {
        key: NodeKey,
        text: String,
    },
    /// Focuses `key` (when given) and presses `press`.
    Key {
        key: Option<NodeKey>,
        press: Press,
    },
    Drag {
        key: NodeKey,
        dx: f32,
        dy: f32,
    },
    /// One step of a zoom gesture around the node's middle, `scale` above 1 spreading the fingers.
    Pinch {
        key: NodeKey,
        scale: f32,
    },
    Wait {
        ms: u64,
    },
    /// Tab pressed `presses` times in a row, once on every new screen: whether the focus can go round.
    TabTour {
        presses: usize,
    },
    Theme {
        name: String,
    },
    /// The steps below act at a window point rather than on a node, as `Harness::monkey` does.
    ClickAt {
        x: f32,
        y: f32,
    },
    HoverAt {
        x: f32,
        y: f32,
    },
    WheelAt {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    },
    DragAt {
        x: f32,
        y: f32,
        to_x: f32,
        to_y: f32,
    },
}

/// What a node lets the explorer do, one entry per kind so coverage counts them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Kind {
    Click,
    DoubleClick,
    ContextClick,
    Hold,
    Hover,
    Scroll,
    Type,
    Key,
    Drag,
    Pinch,
}

impl Kind {
    pub(crate) fn of(listens: &[EventKind], scrollable: bool, text_field: bool) -> Vec<Self> {
        let mut kinds = Vec::new();
        let hears = |kind| listens.contains(&kind);
        if hears(EventKind::Press) || hears(EventKind::PointerDown) {
            kinds.push(Self::Click);
        }
        if hears(EventKind::Hold) || hears(EventKind::PointerUp) {
            kinds.push(Self::Hold);
        }
        if hears(EventKind::DoublePress) {
            kinds.push(Self::DoubleClick);
        }
        if hears(EventKind::ContextMenu) {
            kinds.push(Self::ContextClick);
        }
        if hears(EventKind::Hover) {
            kinds.push(Self::Hover);
        }
        if scrollable || hears(EventKind::Scroll) {
            kinds.push(Self::Scroll);
        }
        if text_field || hears(EventKind::Text) {
            kinds.push(Self::Type);
        }
        if hears(EventKind::Key) || hears(EventKind::Change) {
            kinds.push(Self::Key);
        }
        if [EventKind::Drag, EventKind::Drop, EventKind::Slide, EventKind::Carry]
            .into_iter()
            .any(hears)
        {
            kinds.push(Self::Drag);
        }
        if hears(EventKind::Pinch) {
            kinds.push(Self::Pinch);
        }
        kinds
    }
}

impl Action {
    /// The node the action is on; `None` for a key to the whole window, a wait, a theme or a window point.
    pub fn node(&self) -> Option<&NodeKey> {
        match self {
            Self::Click { key }
            | Self::DoubleClick { key }
            | Self::ContextClick { key }
            | Self::Hold { key }
            | Self::Hover { key }
            | Self::Scroll { key, .. }
            | Self::Type { key, .. }
            | Self::Drag { key, .. }
            | Self::Pinch { key, .. } => Some(key),
            Self::Key { key, .. } => key.as_ref(),
            Self::Wait { .. }
            | Self::TabTour { .. }
            | Self::Theme { .. }
            | Self::ClickAt { .. }
            | Self::HoverAt { .. }
            | Self::WheelAt { .. }
            | Self::DragAt { .. } => None,
        }
    }
}

/// What came of an action: whether the application heard a message from it, or why the harness refused it.
pub(crate) enum Done {
    Message,
    Silent,
    Refused(String),
}

impl HarnessCore {
    pub(crate) fn perform(&mut self, action: &Action) -> Done {
        let heard = |result: Result<Option<AnyMsg>, HarnessError>| match result {
            Ok(Some(_)) => Done::Message,
            Ok(None) => Done::Silent,
            Err(error) => Done::Refused(error.to_string()),
        };
        let done = |result: Result<(), HarnessError>| match result {
            Ok(()) => Done::Silent,
            Err(error) => Done::Refused(error.to_string()),
        };
        match action {
            Action::Click { key } => heard(self.click(Selector::Key(key.clone()))),
            Action::DoubleClick { key } => heard(self.double_click(Selector::Key(key.clone()))),
            Action::ContextClick { key } => heard(self.context_click(Selector::Key(key.clone()))),
            Action::Hold { key } => heard(self.press_and_hold(key)),
            Action::Hover { key } => done(self.hover(Selector::Key(key.clone()))),
            Action::Scroll { key, dx, dy } => done(self.scroll(Selector::Key(key.clone()), *dx, *dy)),
            Action::Type { key, text } => done(self.type_text(Selector::Key(key.clone()), text)),
            Action::Key { key, press } => {
                if let Some(key) = key
                    && let Err(error) = self.focus(Selector::Key(key.clone()))
                {
                    return Done::Refused(error.to_string());
                }
                let (key, modifiers) = press.key();
                match self.press_key(key, modifiers) {
                    Ok(_) => Done::Silent,
                    Err(error) => Done::Refused(error.to_string()),
                }
            }
            Action::Drag { key, dx, dy } => self.drag_by(key, *dx, *dy),
            Action::Pinch { key, scale } => heard(self.pinch(Selector::Key(key.clone()), *scale)),
            Action::TabTour { presses } => {
                self.tab_tour(*presses);
                Done::Silent
            }
            Action::Wait { ms } => {
                self.advance(*ms);
                Done::Silent
            }
            Action::ClickAt { x, y } => heard(self.click(Selector::Point(*x, *y))),
            Action::HoverAt { x, y } => done(self.hover(Selector::Point(*x, *y))),
            Action::WheelAt { x, y, dx, dy } => done(self.scroll_at(*x, *y, *dx, *dy).map(drop)),
            Action::DragAt { x, y, to_x, to_y } => {
                done(self.drag(Selector::Point(*x, *y), Selector::Point(*to_x, *to_y)))
            }
            Action::Theme { .. } => Done::Silent,
        }
    }

    fn press_and_hold(&mut self, key: &NodeKey) -> Result<Option<AnyMsg>, HarnessError> {
        let own = self.runtime.node().find(key).and_then(|node| node.hold_ms);
        let begins = own.map_or(HOLD_MS, |ms| u64::from(ms.get()));
        let aim = self.aim(Selector::Key(key.clone()))?;
        let at = self
            .point_of(&aim)?
            .ok_or_else(|| HarnessError::NoSuchNode(format!("a place to hold {key}")))?;
        self.press_down(Selector::Key(key.clone()))?;
        self.advance(begins + HOLD_REPEAT_AFTER_MS);
        // By the point: what was held may be gone by now, or lie elsewhere.
        self.release(Selector::Point(at.x, at.y))
    }

    fn drag_by(&mut self, key: &NodeKey, dx: f32, dy: f32) -> Done {
        let rect = match self.rect(Selector::Key(key.clone())) {
            Ok(rect) => rect,
            Err(error) => return Done::Refused(error.to_string()),
        };
        let (width, height) = self.window();
        let x = (rect.x + rect.width / 2.0 + dx).clamp(0.0, width as f32 - 1.0);
        let y = (rect.y + rect.height / 2.0 + dy).clamp(0.0, height as f32 - 1.0);
        match self.drag(Selector::Key(key.clone()), Selector::Point(x, y)) {
            Ok(()) => Done::Silent,
            Err(error) => Done::Refused(error.to_string()),
        }
    }
}
