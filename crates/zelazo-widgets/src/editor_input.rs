use zelazo_app::{Key, Modifiers, Task};
use zelazo_text_core::{Editor, Motion, Position};

/// Rows a Page Up or Page Down moves; the widget is not asked how tall it is, so this is a fixed, usable step.
const PAGE_ROWS: usize = 20;
/// Characters.
const MOST_SELECTED: usize = 1_000_000;

/// Whether the code editor takes this key. Keys it declines (Shift+Tab, Ctrl+Page Down, Ctrl chords it has no meaning for) keep their
/// usual job, such as moving focus. Ctrl+V and Shift+Insert are declined on purpose: the framework reads the clipboard
/// and sends the text as `EditorInput::Text`, so what was pasted is in the message log.
pub fn handles_key(key: Key, modifiers: Modifiers) -> bool {
    match key {
        Key::Tab => !modifiers.shift && !modifiers.ctrl,
        // Ctrl+Tab and these switch the tabs of a window.
        Key::PageUp | Key::PageDown => !modifiers.ctrl,
        Key::Insert => modifiers == Modifiers::CTRL,
        Key::Escape | Key::F(_) | Key::ContextMenu | Key::PrintScreen | Key::Alt => false,
        // Alt and the logo key make it a shortcut of the window (a menu's letter), not text.
        Key::Char(_) if modifiers.is_command() => false,
        Key::Char('k') if modifiers.ctrl && modifiers.shift => true,
        Key::Char(character) => !modifiers.ctrl || matches!(character, 'a' | 'z' | 'y' | 'c' | 'x'),
        _ => true,
    }
}

/// What the user did to a code editor: the one message an application forwards to `apply_input`.
#[derive(Clone, Debug, PartialEq)]
pub enum EditorInput {
    Key(Key, Modifiers),
    /// Typed or pasted text, and what the Tab key inserts (`CodeEditor::indent`).
    Text(String),
    /// The pointer was pressed at a text position; `extend` keeps the anchor, as Shift+click does.
    Pointer {
        position: Position,
        extend: bool,
    },
    /// Up or Down through wrapped rows: the caret goes to `position` and keeps aiming for `x`, the x it had before
    /// the first of such steps.
    Row {
        position: Position,
        extend: bool,
        x: f32,
    },
    /// Left or Right on a line with right-to-left letters, where the place beside the caret on the screen need not be
    /// the one before or behind it in the text.
    Sideways {
        position: Position,
        extend: bool,
    },
    /// A finger stayed down: the word at the position, unless it lies in the selection already, which stays; without
    /// `on_text`, right of the end of a line, the caret goes there.
    LongPress {
        position: Position,
        on_text: bool,
    },
    /// The pointer moved with the button down to a text position: by chars, or after a double or triple click by
    /// whole words or lines.
    Drag(Position),
    /// The pointer was pressed on the selected text: what follows drags it to another place, and a press that stays puts
    /// the caret there.
    HoldSelected(Position),
    /// The button was let go after such a drag, or after a press on the selected text; `copies` leaves the text it dragged
    /// in its old place too.
    DragDone {
        copies: bool,
    },
    /// Escape, or the system, took back a drag of the selected text.
    DragCancelled,
    /// A double click: the word at the position.
    SelectWord(Position),
    /// A triple click: the line of the position.
    SelectLine(Position),
    /// Tab while the selection reaches over several lines: each of them gets this before it.
    IndentLines(String),
    /// Shift+Tab then: a tab, or up to this many spaces, goes from the start of each.
    UnindentLines(usize),
    /// Ctrl+/ in an editor with a `CodeEditor::comment_mark`: puts it before the selected lines or takes it away.
    ToggleComment(String),
}

impl EditorInput {
    /// Whether it leaves text selected on purpose. A step of a drag does not: its end does.
    fn selects(&self) -> bool {
        match self {
            Self::SelectWord(_) | Self::SelectLine(_) | Self::LongPress { .. } | Self::DragDone { .. } => true,
            Self::Row { extend, .. } | Self::Pointer { extend, .. } | Self::Sideways { extend, .. } => *extend,
            Self::Key(Key::Char(letter), modifiers) => *letter == 'a' && modifiers.ctrl,
            Self::Key(key, modifiers) => modifiers.shift && !modifiers.alt && moves_caret(*key),
            _ => false,
        }
    }
}

fn moves_caret(key: Key) -> bool {
    matches!(
        key,
        Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown
    )
}

/// What an input did to the editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorOutcome {
    pub changed: bool,
    /// Text that Ctrl+C or Ctrl+X took; hand it to the framework with `into_task`.
    pub copied: Option<String>,
    /// Text the user selected just now, for the primary selection of X11 and Wayland, which `into_task` hands over. A
    /// selection of over a million characters is not: it would be copied again for every key that makes it longer.
    pub selected: Option<String>,
}

impl EditorOutcome {
    /// The task an `update` returns so that copied text reaches the clipboard and selected text a middle click.
    pub fn into_task<Msg: Send + 'static>(self) -> Task<Msg> {
        let copied = self.copied.map(Task::copy_to_clipboard);
        let selected = self.selected.map(Task::set_primary_selection);
        Task::batch(copied.into_iter().chain(selected))
    }

    fn with_selected(mut self, editor: &Editor, selects: bool) -> Self {
        let length = editor.selections().primary().range().len();
        self.selected = (selects && (1..=MOST_SELECTED).contains(&length)).then(|| editor.selected_text());
        self
    }
}

/// Applies an input to the editor.
pub fn apply_input(editor: &mut Editor, input: EditorInput) -> EditorOutcome {
    let selects = input.selects();
    edit(editor, input).with_selected(editor, selects)
}

fn edit(editor: &mut Editor, input: EditorInput) -> EditorOutcome {
    let before = editor.revision();
    match input {
        EditorInput::Key(key, modifiers) => return apply_key(editor, key, modifiers),
        EditorInput::Text(text) => editor.insert(&text),
        EditorInput::Pointer { position, extend } | EditorInput::Sideways { position, extend } => {
            editor.place_caret(position, extend);
        }
        EditorInput::LongPress { position, on_text } => long_press(editor, position, on_text),
        EditorInput::Drag(position) => editor.drag_caret(position),
        EditorInput::HoldSelected(position) => editor.hold_selected(position),
        EditorInput::DragDone { copies } => editor.drop_held(copies),
        EditorInput::DragCancelled => editor.let_go_of_held(),
        EditorInput::Row { position, extend, x } => editor.place_caret_aiming(position, extend, x),
        EditorInput::SelectWord(position) => editor.select_word_at(position),
        EditorInput::SelectLine(position) => editor.select_line_at(position),
        EditorInput::IndentLines(unit) => editor.indent_lines(&unit),
        EditorInput::UnindentLines(width) => editor.unindent_lines(width),
        EditorInput::ToggleComment(mark) => editor.toggle_comment(&mark),
    }
    EditorOutcome {
        changed: editor.revision() != before,
        ..EditorOutcome::default()
    }
}

fn long_press(editor: &mut Editor, position: Position, on_text: bool) {
    let at = editor.buffer().index(position);
    let selected = editor.selections().primary();
    let range = selected.range();
    if !selected.is_caret() && (range.start..=range.end).contains(&at) {
        return;
    }
    if on_text {
        editor.select_word_at(position);
    }
    if !on_text || editor.selected_text().trim().is_empty() {
        editor.place_caret(position, false);
    }
}

/// Applies an input to an editor whose text is read-only: the caret moves, text is selected and copied (Ctrl+X only
/// copies), nothing is typed or deleted.
pub fn apply_read_only_input(editor: &mut Editor, input: EditorInput) -> EditorOutcome {
    let selects = input.selects();
    look(editor, input).with_selected(editor, selects)
}

fn look(editor: &mut Editor, input: EditorInput) -> EditorOutcome {
    match input {
        EditorInput::Text(_)
        | EditorInput::IndentLines(_)
        | EditorInput::UnindentLines(_)
        | EditorInput::ToggleComment(_) => EditorOutcome::default(),
        EditorInput::Key(Key::Char('x'), modifiers) if modifiers.ctrl => apply_key(editor, Key::Char('c'), modifiers),
        EditorInput::Key(Key::Delete, Modifiers::SHIFT) => apply_key(editor, Key::Insert, Modifiers::CTRL),
        EditorInput::Key(key, modifiers) => {
            let moves = !modifiers.alt && moves_caret(key);
            let selects_or_copies = modifiers.ctrl && matches!(key, Key::Char('a' | 'c') | Key::Insert);
            if moves || selects_or_copies || key == Key::Escape {
                apply_key(editor, key, modifiers)
            } else {
                EditorOutcome::default()
            }
        }
        EditorInput::HoldSelected(position) => {
            editor.place_caret(position, false);
            EditorOutcome::default()
        }
        other => edit(editor, other),
    }
}

fn selected_text(editor: &Editor) -> Option<String> {
    Some(editor.selected_text()).filter(|text| !text.is_empty())
}

/// Applies a key to the editor the way a code editor does.
pub fn apply_key(editor: &mut Editor, key: Key, modifiers: Modifiers) -> EditorOutcome {
    let before = editor.revision();
    let (extend, ctrl) = (modifiers.shift, modifiers.ctrl);
    let mut copied = None;
    match key {
        Key::Left if ctrl => editor.move_caret(Motion::WordLeft, extend),
        Key::Right if ctrl => editor.move_caret(Motion::WordRight, extend),
        Key::Left => editor.move_caret(Motion::Left, extend),
        Key::Right => editor.move_caret(Motion::Right, extend),
        Key::Up | Key::Down if modifiers.alt && extend => editor.duplicate_lines(key == Key::Up),
        Key::Up | Key::Down if modifiers.alt => editor.move_lines(key == Key::Up),
        Key::Up => editor.move_caret(Motion::Up, extend),
        Key::Down => editor.move_caret(Motion::Down, extend),
        Key::Home if ctrl => editor.move_caret(Motion::DocumentStart, extend),
        Key::End if ctrl => editor.move_caret(Motion::DocumentEnd, extend),
        Key::Home => editor.move_caret(Motion::TextStart, extend),
        Key::End => editor.move_caret(Motion::LineEnd, extend),
        Key::PageUp => editor.move_caret(Motion::PageUp(PAGE_ROWS), extend),
        Key::PageDown => editor.move_caret(Motion::PageDown(PAGE_ROWS), extend),
        Key::Backspace if ctrl && extend => editor.delete_to_line_start(),
        Key::Backspace if ctrl => editor.delete_word_back(),
        Key::Backspace => editor.backspace(),
        Key::Delete if modifiers == Modifiers::SHIFT => {
            copied = selected_text(editor);
            editor.delete_selected();
        }
        Key::Delete if ctrl && extend => editor.delete_to_line_end(),
        Key::Delete if ctrl => editor.delete_word_forward(),
        Key::Delete => editor.delete_forward(),
        Key::Enter => editor.insert_line_break(),
        Key::Space => editor.insert(" "),
        Key::Char('k') if ctrl && extend => editor.delete_lines(),
        Key::Char('a') if ctrl => editor.select_all(),
        Key::Insert if ctrl => copied = selected_text(editor),
        Key::Char('c' | 'x') if ctrl => {
            copied = selected_text(editor);
            if key == Key::Char('x') {
                editor.delete_selected();
            }
        }
        Key::Char('z') if ctrl && extend => {
            editor.redo();
        }
        Key::Char('z') if ctrl => {
            editor.undo();
        }
        Key::Char('y') if ctrl => {
            editor.redo();
        }
        Key::Char(character) if !ctrl => editor.insert(&character.to_string()),
        Key::Escape => editor.release(),
        Key::Tab | Key::Insert | Key::PrintScreen | Key::ContextMenu | Key::Alt | Key::F(_) | Key::Char(_) => {}
    }
    EditorOutcome {
        changed: editor.revision() != before,
        copied,
        selected: None,
    }
}

#[cfg(test)]
mod tests;
