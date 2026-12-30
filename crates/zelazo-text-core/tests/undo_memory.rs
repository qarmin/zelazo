use zelazo_text_core::{Editor, Selection, Selections, WrapGrid};

const MB: usize = 1024 * 1024;
const GRID: WrapGrid = WrapGrid { columns: 20, tab: 4 };

fn lines(bytes: usize) -> String {
    "a line of the text\n".chars().cycle().take(bytes).collect()
}

/// Numbers that repeat with every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (self.0 >> 33) as usize % sides
    }
}

#[test]
fn small_and_large_steps_undone_and_done_again_give_every_text_and_its_wrapped_rows() {
    let mut dice = Dice(7);
    let mut editor = Editor::new("one\r\ntwo\n");
    editor.wraps(GRID);
    let mut states = vec![(editor.text(), editor.selections().clone())];
    for step in 0..60 {
        let length = editor.buffer().len_chars();
        let (a, b) = (dice.roll(length + 1), dice.roll(length + 1));
        let near = (a + dice.roll(9)).min(length);
        let selection = Selection::new(a, if dice.roll(3) == 0 { b } else { near });
        editor.set_selections(Selections::single(selection));
        match dice.roll(5) {
            0 => editor.insert(&lines(70_000 + dice.roll(30_000))),
            1 => editor.insert("\r\u{17c}\n"),
            2 => editor.backspace(),
            3 => editor.indent_lines("    "),
            _ => editor.duplicate_lines(true),
        }
        if editor.history().undo_steps() + 1 > states.len() {
            states.push((editor.text(), editor.selections().clone()));
        }
        assert_eq!(states.len(), editor.history().undo_steps() + 1, "step {step}");
    }
    let rows = |editor: &Editor| editor.wraps(GRID).rows();
    assert!(states.len() > 40);
    for (text, _) in states.iter().rev().skip(1) {
        assert!(editor.undo());
        assert_eq!(editor.text(), *text);
        assert_eq!(rows(&editor), rows(&Editor::new(text)));
    }
    assert!(!editor.undo());
    for (text, selections) in states.iter().skip(1) {
        assert!(editor.redo());
        assert_eq!(editor.text(), *text);
        assert_eq!(editor.selections(), selections);
        assert_eq!(rows(&editor), rows(&Editor::new(text)));
    }
    assert!(!editor.redo());
}

#[test]
fn the_undo_log_holds_only_what_the_text_no_longer_does() {
    let mut editor = Editor::new("");
    for _ in 0..10 {
        editor.insert(&lines(MB));
    }
    assert_eq!(editor.history().held_bytes(), 0, "pasted text is in the text");
    editor.select_all();
    editor.delete_selected();
    assert_eq!(editor.history().held_bytes(), 10 * MB);
    editor.undo();
    assert_eq!(editor.history().held_bytes(), 0);
    editor.redo();
    assert_eq!(editor.history().held_bytes(), 10 * MB);
}

#[test]
fn past_the_limit_the_oldest_steps_go_and_the_newest_stays() {
    let mut editor = Editor::new(&lines(3 * MB));
    editor.set_undo_limit(2 * MB);
    let cut = |editor: &mut Editor, bytes: usize| {
        editor.set_selections(Selections::single(Selection::new(0, bytes)));
        editor.delete_selected();
    };
    cut(&mut editor, MB / 2);
    cut(&mut editor, MB);
    assert_eq!(editor.history().undo_steps(), 2);
    cut(&mut editor, MB);
    assert_eq!(editor.history().undo_steps(), 2);
    assert_eq!(editor.history().held_bytes(), 2 * MB);
    editor.undo();
    editor.undo();
    assert!(!editor.undo());
    assert_eq!(editor.buffer().len_bytes(), 5 * MB / 2);

    let mut editor = Editor::new(&lines(5 * MB));
    editor.set_undo_limit(MB);
    cut(&mut editor, 4 * MB);
    assert!(editor.undo(), "one step larger than the limit");
    assert_eq!(editor.buffer().len_bytes(), 5 * MB);
    editor.set_text("new");
    assert_eq!(editor.history().limit(), MB);
}
