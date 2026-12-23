use zelazo_app::{Key, Modifiers, Task};
use zelazo_text_core::{Editor, Motion, Position};

/// Rows a Page Up or Page Down moves; the widget is not asked how tall it is, so this is a fixed, usable step.
const PAGE_ROWS: usize = 20;

/// Whether the code editor takes this key. Keys it declines (Shift+Tab, Ctrl chords it has no meaning for) keep their
/// usual job, such as moving focus. Ctrl+V is declined on purpose: the framework reads the clipboard and sends the
/// text as `EditorInput::Text`, so what was pasted is in the message log.
pub fn handles_key(key: Key, modifiers: Modifiers) -> bool {
    match key {
        Key::Tab => !modifiers.shift,
        Key::Escape => false,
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
    /// The pointer moved with the button down to a text position: by chars, or after a double or triple click by
    /// whole words or lines.
    Drag(Position),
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

/// What an input did to the editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorOutcome {
    pub changed: bool,
    /// Text that Ctrl+C or Ctrl+X took; hand it to the framework with `into_task`.
    pub copied: Option<String>,
}

impl EditorOutcome {
    /// The task an `update` returns so that copied text reaches the clipboard.
    pub fn into_task<Msg: Send + 'static>(self) -> Task<Msg> {
        self.copied.map_or_else(Task::none, Task::copy_to_clipboard)
    }
}

/// Applies an input to the editor.
pub fn apply_input(editor: &mut Editor, input: EditorInput) -> EditorOutcome {
    let before = editor.revision();
    match input {
        EditorInput::Key(key, modifiers) => return apply_key(editor, key, modifiers),
        EditorInput::Text(text) => editor.insert(&text),
        EditorInput::Pointer { position, extend } => editor.place_caret(position, extend),
        EditorInput::Drag(position) => editor.drag_caret(position),
        EditorInput::Row { position, extend, x } => editor.place_caret_aiming(position, extend, x),
        EditorInput::SelectWord(position) => editor.select_word_at(position),
        EditorInput::SelectLine(position) => editor.select_line_at(position),
        EditorInput::IndentLines(unit) => editor.indent_lines(&unit),
        EditorInput::UnindentLines(width) => editor.unindent_lines(width),
        EditorInput::ToggleComment(mark) => editor.toggle_comment(&mark),
    }
    EditorOutcome {
        changed: editor.revision() != before,
        copied: None,
    }
}

/// Applies an input to an editor whose text is read-only: the caret moves, text is selected and copied (Ctrl+X only
/// copies), nothing is typed or deleted.
pub fn apply_read_only_input(editor: &mut Editor, input: EditorInput) -> EditorOutcome {
    match input {
        EditorInput::Text(_)
        | EditorInput::IndentLines(_)
        | EditorInput::UnindentLines(_)
        | EditorInput::ToggleComment(_) => EditorOutcome::default(),
        EditorInput::Key(Key::Char('x'), modifiers) if modifiers.ctrl => apply_key(editor, Key::Char('c'), modifiers),
        EditorInput::Key(key, modifiers) => {
            let moves = !modifiers.alt
                && matches!(
                    key,
                    Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown
                );
            let selects_or_copies = modifiers.ctrl && matches!(key, Key::Char('a' | 'c'));
            if moves || selects_or_copies {
                apply_key(editor, key, modifiers)
            } else {
                EditorOutcome::default()
            }
        }
        other => apply_input(editor, other),
    }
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
        Key::Home => editor.move_caret(Motion::LineStart, extend),
        Key::End => editor.move_caret(Motion::LineEnd, extend),
        Key::PageUp => editor.move_caret(Motion::PageUp(PAGE_ROWS), extend),
        Key::PageDown => editor.move_caret(Motion::PageDown(PAGE_ROWS), extend),
        Key::Backspace if ctrl => editor.delete_word_back(),
        Key::Backspace => editor.backspace(),
        Key::Delete => editor.delete_forward(),
        Key::Enter => editor.insert_line_break(),
        Key::Space => editor.insert(" "),
        Key::Char('k') if ctrl && extend => editor.delete_lines(),
        Key::Char('a') if ctrl => editor.select_all(),
        Key::Char('c' | 'x') if ctrl => {
            copied = Some(editor.selected_text()).filter(|text| !text.is_empty());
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
        Key::Tab | Key::Escape | Key::Insert | Key::PrintScreen | Key::ContextMenu | Key::F(_) | Key::Char(_) => {}
    }
    EditorOutcome {
        changed: editor.revision() != before,
        copied,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_only_editor_selects_and_copies_but_keeps_its_text() {
        let mut editor = Editor::new("line one\nline two");
        for input in [
            EditorInput::Text("x".to_owned()),
            EditorInput::Key(Key::Backspace, Modifiers::NONE),
            EditorInput::Key(Key::Enter, Modifiers::NONE),
        ] {
            assert!(!apply_read_only_input(&mut editor, input).changed);
        }
        apply_read_only_input(&mut editor, EditorInput::Key(Key::End, Modifiers::SHIFT));
        let cut = apply_read_only_input(&mut editor, EditorInput::Key(Key::Char('x'), Modifiers::CTRL));
        assert_eq!(cut.copied.as_deref(), Some("line one"));
        assert_eq!(editor.buffer().text(), "line one\nline two");
    }

    fn press(editor: &mut Editor, key: Key) {
        apply_key(editor, key, Modifiers::NONE);
    }

    #[test]
    fn typing_enter_and_backspace_edit_the_text() {
        let mut editor = Editor::new("");
        for key in [
            Key::Char('h'),
            Key::Char('i'),
            Key::Enter,
            Key::Char('x'),
            Key::Backspace,
        ] {
            press(&mut editor, key);
        }
        assert_eq!(editor.text(), "hi\n");
    }

    #[test]
    fn ctrl_z_undoes_and_ctrl_shift_z_redoes() {
        let mut editor = Editor::new("");
        press(&mut editor, Key::Char('a'));
        apply_key(&mut editor, Key::Char('z'), Modifiers::CTRL);
        assert_eq!(editor.text(), "");
        apply_key(
            &mut editor,
            Key::Char('z'),
            Modifiers {
                shift: true,
                ctrl: true,
                ..Modifiers::NONE
            },
        );
        assert_eq!(editor.text(), "a");
    }

    #[test]
    fn shift_arrows_select_and_ctrl_a_selects_everything() {
        let mut editor = Editor::new("one two");
        apply_key(&mut editor, Key::Right, Modifiers::SHIFT);
        apply_key(&mut editor, Key::Right, Modifiers::SHIFT);
        assert_eq!(editor.selected_text(), "on");
        apply_key(&mut editor, Key::Char('a'), Modifiers::CTRL);
        assert_eq!(editor.selected_text(), "one two");
    }

    #[test]
    fn tab_is_taken_but_shift_tab_and_unknown_chords_are_declined() {
        assert!(handles_key(Key::Tab, Modifiers::NONE));
        assert!(!handles_key(Key::Tab, Modifiers::SHIFT));
        assert!(!handles_key(Key::Char('q'), Modifiers::CTRL));
        assert!(!handles_key(Key::Escape, Modifiers::NONE));
    }

    #[test]
    fn pointer_input_places_the_caret_and_extends_the_selection() {
        let mut editor = Editor::new("one\ntwo three");
        let at = |line, column| Position { line, column };
        let placed = apply_input(
            &mut editor,
            EditorInput::Pointer {
                position: at(1, 4),
                extend: false,
            },
        );
        assert!(!placed.changed);
        apply_input(
            &mut editor,
            EditorInput::Pointer {
                position: at(1, 99),
                extend: true,
            },
        );
        assert_eq!(
            editor.selected_text(),
            "three",
            "a column past the end is the end of the line"
        );
        apply_input(
            &mut editor,
            EditorInput::Pointer {
                position: at(99, 0),
                extend: false,
            },
        );
        assert!(apply_input(&mut editor, EditorInput::Text("!".to_owned())).changed);
        assert_eq!(editor.text(), "one\n!two three", "a line past the end is the last line");
    }

    #[test]
    fn double_and_triple_clicks_select_the_word_and_the_line() {
        let mut editor = Editor::new("let value_1 = compute();\nnext");
        let at = |column| Position { line: 0, column };
        let mut word = |column| {
            apply_input(&mut editor, EditorInput::SelectWord(at(column)));
            editor.selected_text()
        };
        assert_eq!(word(6), "value_1");
        assert_eq!(word(4), "value_1", "the start of a word belongs to it");
        assert_eq!(word(3), " ");
        assert_eq!(word(21), "();");
        assert_eq!(word(99), "();", "past the end is the last run of the line");
        apply_input(&mut editor, EditorInput::SelectLine(at(5)));
        assert_eq!(editor.selected_text(), "let value_1 = compute();\n");
        apply_input(&mut editor, EditorInput::SelectLine(Position { line: 1, column: 0 }));
        assert_eq!(editor.selected_text(), "next");
    }

    #[test]
    fn the_return_value_says_whether_the_text_changed() {
        let mut editor = Editor::new("ab");
        assert!(!apply_key(&mut editor, Key::Right, Modifiers::NONE).changed);
        assert!(apply_key(&mut editor, Key::Char('c'), Modifiers::NONE).changed);
    }

    #[test]
    fn ctrl_c_copies_the_selection_and_ctrl_x_also_removes_it_as_one_undo_step() {
        let mut editor = Editor::new("one two");
        assert_eq!(
            apply_key(&mut editor, Key::Char('c'), Modifiers::CTRL),
            EditorOutcome::default()
        );
        apply_key(
            &mut editor,
            Key::Right,
            Modifiers {
                shift: true,
                ctrl: true,
                ..Modifiers::NONE
            },
        );
        let copy = apply_key(&mut editor, Key::Char('c'), Modifiers::CTRL);
        assert_eq!((copy.changed, copy.copied.as_deref()), (false, Some("one ")));
        let cut = apply_key(&mut editor, Key::Char('x'), Modifiers::CTRL);
        assert_eq!((cut.changed, cut.copied.as_deref()), (true, Some("one ")));
        assert_eq!(editor.text(), "two");
        apply_key(&mut editor, Key::Char('z'), Modifiers::CTRL);
        assert_eq!(editor.text(), "one two");
        assert!(!handles_key(Key::Char('v'), Modifiers::CTRL), "paste arrives as text");
        assert!(handles_key(Key::Char('x'), Modifiers::CTRL));
    }
}
