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
        Key::Escape | Key::F(_) | Key::ContextMenu | Key::PrintScreen => false,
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
    /// The button was let go after such a drag.
    DragDone,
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
            Self::SelectWord(_) | Self::SelectLine(_) | Self::LongPress { .. } | Self::DragDone => true,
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
        EditorInput::DragDone => {}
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
        Key::Tab | Key::Insert | Key::PrintScreen | Key::ContextMenu | Key::F(_) | Key::Char(_) => {}
    }
    EditorOutcome {
        changed: editor.revision() != before,
        copied,
        selected: None,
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

    #[test]
    fn home_goes_to_the_text_of_an_indented_line_and_then_to_its_start() {
        let mut editor = Editor::new("    one two");
        let mut home = |modifiers| {
            apply_key(&mut editor, Key::Home, modifiers);
            (editor.selections().primary().head, editor.selected_text())
        };
        assert_eq!(home(Modifiers::NONE), (4, String::new()));
        assert_eq!(home(Modifiers::NONE), (0, String::new()));
        assert_eq!(home(Modifiers::SHIFT), (4, "    ".to_owned()));
        assert_eq!(home(Modifiers::SHIFT), (0, String::new()));
    }

    #[test]
    fn only_what_was_selected_on_purpose_is_handed_over() {
        let mut editor = Editor::new("one two");
        let at = |column| Position { line: 0, column };
        let mut selected = |input| apply_input(&mut editor, input).selected;
        assert_eq!(selected(EditorInput::SelectWord(at(1))).as_deref(), Some("one"));
        assert_eq!(selected(EditorInput::Key(Key::Left, Modifiers::NONE)), None);
        let press = EditorInput::Pointer {
            position: at(0),
            extend: false,
        };
        assert_eq!(selected(press), None);
        assert_eq!(selected(EditorInput::Drag(at(2))), None, "not over yet");
        assert_eq!(selected(EditorInput::DragDone).as_deref(), Some("on"));
        assert_eq!(
            selected(EditorInput::Key(Key::Right, Modifiers::SHIFT)).as_deref(),
            Some("one")
        );
        assert_eq!(
            selected(EditorInput::Key(Key::Char('a'), Modifiers::CTRL)).as_deref(),
            Some("one two")
        );
        assert_eq!(
            selected(EditorInput::Key(Key::Char('c'), Modifiers::CTRL)),
            None,
            "that is the clipboard's"
        );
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
    fn insert_and_delete_are_the_clipboard_with_ctrl_and_shift_and_ctrl_delete_takes_a_word() {
        let mut editor = Editor::new("one two three");
        apply_key(&mut editor, Key::End, Modifiers::SHIFT);
        assert!(handles_key(Key::Insert, Modifiers::CTRL));
        assert!(!handles_key(Key::Insert, Modifiers::SHIFT), "paste arrives as text");
        let copied = apply_key(&mut editor, Key::Insert, Modifiers::CTRL);
        assert_eq!(
            (copied.copied.as_deref(), copied.changed),
            (Some("one two three"), false)
        );
        let looked = apply_read_only_input(&mut editor, EditorInput::Key(Key::Delete, Modifiers::SHIFT));
        assert_eq!(
            (looked.copied.as_deref(), looked.changed),
            (Some("one two three"), false)
        );
        let cut = apply_key(&mut editor, Key::Delete, Modifiers::SHIFT);
        assert_eq!((cut.copied.as_deref(), cut.changed), (Some("one two three"), true));
        let nothing = apply_key(&mut editor, Key::Delete, Modifiers::SHIFT);
        assert_eq!((nothing.copied, nothing.changed), (None, false));

        let mut editor = Editor::new("one two three");
        apply_key(&mut editor, Key::Delete, Modifiers::CTRL);
        assert_eq!(editor.text(), "two three");
    }

    #[test]
    fn tab_is_taken_but_shift_tab_and_unknown_chords_are_declined() {
        assert!(handles_key(Key::Tab, Modifiers::NONE));
        assert!(!handles_key(Key::Tab, Modifiers::SHIFT));
        for key in [Key::Tab, Key::PageUp, Key::PageDown] {
            assert!(!handles_key(key, Modifiers::CTRL), "{key:?} with Ctrl switches tabs");
        }
        assert!(!handles_key(Key::Char('q'), Modifiers::CTRL));
        for key in [Key::Escape, Key::F(10), Key::ContextMenu, Key::Insert] {
            assert!(!handles_key(key, Modifiers::NONE), "{key:?}");
        }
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
        assert_eq!(
            (word(3), word(21)),
            ("let".to_owned(), "compute".to_owned()),
            "and its end"
        );
        assert_eq!(word(22), "();");
        assert_eq!(word(99), "();", "past the end is the last run of the line");
        apply_input(&mut editor, EditorInput::SelectLine(at(5)));
        assert_eq!(editor.selected_text(), "let value_1 = compute();\n");
        apply_input(&mut editor, EditorInput::SelectLine(Position { line: 1, column: 0 }));
        assert_eq!(editor.selected_text(), "next");
    }

    #[test]
    fn a_long_press_takes_a_word_or_keeps_the_selection_it_is_on() {
        let mut editor = Editor::new("one  two");
        let mut selected = |column, on_text| {
            let position = Position { line: 0, column };
            apply_input(&mut editor, EditorInput::LongPress { position, on_text }).selected
        };
        assert_eq!(selected(1, true).as_deref(), Some("one"));
        assert_eq!(selected(4, true), None, "between two spaces is no word");
        assert_eq!(selected(8, false), None, "right of the end of the line");
        editor.select_all();
        let press = EditorInput::LongPress {
            position: Position { line: 0, column: 1 },
            on_text: true,
        };
        assert_eq!(
            apply_input(&mut editor, press.clone()).selected.as_deref(),
            Some("one  two")
        );
        assert_eq!(apply_input(&mut Editor::new(""), press).selected, None);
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
