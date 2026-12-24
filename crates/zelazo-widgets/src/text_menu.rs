//! The menu of a text field: cut, copy, paste and select all, as every desktop's fields have.
//! A window has one, drawn by its root over everything else; each field says that it opens it.

use zelazo_app::{Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{InputMode, Layer, Node, NodeKey};
use zelazo_text_core::Editor;

use crate::menu::{MenuItem, context_menu_in};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

impl TextAction {
    pub const ALL: [Self; 4] = [Self::Cut, Self::Copy, Self::Paste, Self::SelectAll];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Cut => "Cut",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::SelectAll => "Select all",
        }
    }

    /// The letter that does the same with Ctrl.
    const fn letter(self) -> char {
        match self {
            Self::Cut => 'x',
            Self::Copy => 'c',
            Self::Paste => 'v',
            Self::SelectAll => 'a',
        }
    }
}

/// The field a menu is open for, and where in the window.
#[derive(Clone, Debug, PartialEq)]
pub struct TextMenuTarget {
    /// Its key in the window, the scope of `ViewCx::scoped` included.
    pub field: NodeKey,
    pub at: (f32, f32),
    pub empty: bool,
    pub read_only: bool,
    /// A password is not taken out of its field.
    pub secret: bool,
    /// Whether text is selected in a field that keeps its own selection (a `code_editor`); `None` for the others,
    /// which are asked while the menu is open.
    pub selected: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TextMenuInput {
    Open(TextMenuTarget),
    /// A finger on the field with the focus asked for the menu: it opens at the caret, as by the menu key.
    Ask,
    Pick(TextAction),
    /// Escape, or a press outside the menu.
    Close,
}

/// The open menu of the window's text fields, if any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextMenuState {
    pub open: Option<TextMenuTarget>,
}

impl TextMenuState {
    /// The task an `update` returns: the field takes the focus when the menu opens and gets the keys of what was
    /// picked, so the application hears a change of its text the usual way.
    pub fn apply<Msg: Send + 'static>(&mut self, input: TextMenuInput) -> Task<Msg> {
        match input {
            TextMenuInput::Open(target) => {
                let field = target.field.clone();
                self.open = Some(target);
                Task::focus(field)
            }
            TextMenuInput::Ask => Task::press_key(Key::ContextMenu, Modifiers::NONE),
            TextMenuInput::Pick(action) => self.open.take().map_or_else(Task::none, |target| {
                Task::batch([
                    Task::focus(target.field),
                    Task::press_key(Key::Char(action.letter()), Modifiers::CTRL),
                ])
            }),
            TextMenuInput::Close => {
                self.open = None;
                Task::none()
            }
        }
    }
}

/// Makes a text field (`text_input`, `text_area`) open the menu under the right button, by the menu key and for a finger
/// that stays on it, taps twice or taps the caret.
pub fn with_text_menu<Msg: 'static>(
    cx: &ViewCx,
    field: Element<Msg>,
    on_input: impl Fn(TextMenuInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let node = field.node();
    let (key, empty, read_only) = (cx.key(node.key.as_str()), is_empty(node), node.state.read_only);
    let secret = node.input_mode == InputMode::Password;
    let target = TextMenuTarget {
        field: key,
        at: (0.0, 0.0),
        empty,
        read_only,
        secret,
        selected: None,
    };
    let ask = on_input(TextMenuInput::Ask);
    opening(field, target, on_input).on_text_menu(ask)
}

/// [`with_text_menu`] for a `code_editor` that shows `editor`.
pub fn with_editor_menu<Msg: 'static>(
    cx: &ViewCx,
    field: Element<Msg>,
    editor: &Editor,
    on_input: impl Fn(TextMenuInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let target = TextMenuTarget {
        field: cx.key(field.node().key.as_str()),
        at: (0.0, 0.0),
        empty: editor.buffer().is_empty(),
        read_only: field.node().state.read_only,
        secret: false,
        selected: Some(!editor.selections().primary().is_caret()),
    };
    let ask = on_input(TextMenuInput::Ask);
    opening(field, target, on_input).on_text_menu(ask)
}

fn opening<Msg: 'static>(
    field: Element<Msg>,
    target: TextMenuTarget,
    on_input: impl Fn(TextMenuInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    field.on_context_menu(move |press| {
        on_input(TextMenuInput::Open(TextMenuTarget {
            at: (press.window_x, press.window_y),
            ..target.clone()
        }))
    })
}

fn is_empty(field: &Node) -> bool {
    matches!(&field.state.value, Some(zelazo_ir::Value::Text(text)) if text.is_empty())
}

/// The open menu, `None` while there is none: the last child of the window's root, which lies in the window's corner. It
/// lies over a dialog too, so a field in one opens it as any other does.
pub fn text_menu<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    state: &TextMenuState,
    on_input: impl Fn(TextMenuInput) -> Msg + Send + Sync + 'static,
) -> Option<Element<Msg>> {
    text_menu_labeled(cx, key, state, |action| action.label().to_owned(), on_input)
}

/// [`text_menu`] with the labels of another language.
pub fn text_menu_labeled<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    state: &TextMenuState,
    label: impl Fn(TextAction) -> String,
    on_input: impl Fn(TextMenuInput) -> Msg + Send + Sync + 'static,
) -> Option<Element<Msg>> {
    let target = state.open.as_ref()?;
    let selected = target
        .selected
        .unwrap_or_else(|| cx.selection(target.field.as_str()).is_some());
    let items = TextAction::ALL.map(|action| {
        let item = MenuItem::new(label(action))
            .shortcut(format!("Ctrl+{}", action.letter().to_ascii_uppercase()))
            .disabled(!target.allows(action, selected));
        if action == TextAction::SelectAll {
            item.divided()
        } else {
            item
        }
    });
    let close = on_input(TextMenuInput::Close);
    let pick = move |index: usize| {
        on_input(
            TextAction::ALL
                .get(index)
                .map_or(TextMenuInput::Close, |action| TextMenuInput::Pick(*action)),
        )
    };
    // The field may stand in a dialog, whose backdrop covers what is on the popup layer.
    let menu = context_menu_in(cx, key, (target.at, Layer::Modal), items, pick, close);
    Some(menu.owned_by(target.field.clone()))
}

impl TextMenuTarget {
    fn allows(&self, action: TextAction, selected: bool) -> bool {
        match action {
            TextAction::Cut => selected && !self.secret && !self.read_only && !self.empty,
            TextAction::Copy => selected && !self.secret && !self.empty,
            TextAction::Paste => !self.read_only,
            TextAction::SelectAll => !self.empty,
        }
    }
}
