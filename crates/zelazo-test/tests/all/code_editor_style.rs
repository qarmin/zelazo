//! `CodeEditor::typography` with a size of the application's own, `CodeEditor::mark_caret_line`, and the keys an editor
//! leaves to a window with tabs.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::{Harness, KeyOutcome, Selector};
use zelazo_text_core::Editor;
use zelazo_theme::Theme;
use zelazo_widgets::{CODE_ROW_HEIGHT, EditorInput, apply_input, code_editor};

const DOCUMENT: &str = "type.document";
const SIZES: [f32; 4] = [0.75, 1.0, 1.5, 2.5];

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Edit(EditorInput),
    NextTab,
}

struct Page {
    editor: Editor,
    wrap: bool,
    reveal: u64,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Edit(input) = msg {
            apply_input(&mut self.editor, input);
            self.reveal += 1;
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        code_editor(cx, "ed", "Text", &self.editor)
            .typography(DOCUMENT)
            .mark_caret_line(true)
            .wrap(self.wrap)
            .reveal_caret(self.reveal)
            .height(240.0)
            .build(Msg::Edit)
    }
}

/// The theme with a text style of the application's own, `factor` times as large as `type.mono`.
fn theme(factor: f32) -> Theme {
    let mut theme = Theme::light();
    let mono = theme.typography.get("mono").expect("every theme has it");
    let document = mono.scaled(factor);
    theme.typography.insert("document".to_owned(), document);
    theme
}

fn page(factor: f32, text: &str, wrap: bool) -> Harness<Page> {
    let page = Page {
        editor: Editor::new(text),
        wrap,
        reveal: 0,
    };
    let mut h = Harness::new(page).size(480, 320).theme(theme(factor));
    h.focus("ed").expect("the editor takes focus");
    h
}

#[test]
fn the_rows_the_caret_and_the_numbers_follow_the_size_of_the_text() {
    for factor in SIZES {
        let mut h = page(factor, "first\nsecond\nthird\n", false);
        let row = (CODE_ROW_HEIGHT * factor).ceil();
        for line in 0..3 {
            assert_eq!(
                h.rect(format!("ed-row-{line}").as_str()).unwrap().height,
                row,
                "at {factor}"
            );
            let (number, text) = (
                h.rect(format!("ed-no-{line}").as_str()).unwrap(),
                h.rect(format!("ed-line-{line}").as_str()).unwrap(),
            );
            assert!(number.right() <= text.x, "at {factor}: {number:?} {text:?}");
            assert!(number.height <= row && text.height <= row, "at {factor}");
        }
        assert_eq!(h.rect("ed-caret").unwrap().height, row);
        let third = h.rect("ed-line-2").unwrap();
        h.click(Selector::Point(third.x + 1.0, third.y + row / 2.0)).unwrap();
        assert_eq!(
            h.app().editor.selections().primary().head,
            "first\nsecond\n".len(),
            "at {factor}"
        );
        h.assert_clean();
    }
}

#[test]
fn a_caret_far_down_and_far_right_comes_into_sight_in_every_size() {
    let line = "word ".repeat(60);
    let text = vec![line.trim_end(); 80].join("\n");
    for factor in SIZES {
        for wrap in [false, true] {
            let mut h = page(factor, &text, wrap);
            h.press_key(Key::End, Modifiers::CTRL).unwrap();
            let (editor, caret) = (h.rect("ed").unwrap(), h.rect("ed-caret").unwrap());
            assert!(
                caret.y >= editor.y && caret.bottom() <= editor.bottom() + 0.5,
                "at {factor}, wrapped {wrap}: {caret:?}"
            );
            assert!(
                caret.x > editor.x && caret.right() <= editor.right(),
                "at {factor}, wrapped {wrap}: {caret:?}"
            );
            h.assert_clean();
        }
    }
}

#[test]
fn another_size_keeps_the_first_line_in_sight() {
    let text = "a line\n".repeat(200);
    let mut h = page(1.0, &text, false);
    h.scroll("ed", 0.0, 50.0 * CODE_ROW_HEIGHT).unwrap();
    let top = |h: &mut Harness<Page>| {
        let editor = h.rect("ed").unwrap();
        h.rect("ed-line-50").unwrap().y - editor.y
    };
    let before = top(&mut h);
    h.set_theme(theme(2.0));
    let after = top(&mut h);
    assert!((before - after).abs() <= 2.0, "{before} {after}");
}

#[test]
fn the_tint_goes_with_the_caret_and_covers_all_rows_of_a_wrapped_line() {
    let text = format!("{}\nshort", "word ".repeat(40));
    let mut h = page(1.0, &text, true);
    let tinted = |h: &mut Harness<Page>| -> Vec<usize> {
        let root = h.runtime().node();
        let is_tinted = |line: &usize| {
            let row = root.find(&NodeKey::new(format!("ed-row-{line}")));
            row.is_some_and(|row| row.style.fill.is_some())
        };
        (0..2).filter(is_tinted).collect()
    };
    assert_eq!(tinted(&mut h), [0]);
    assert!(h.rect("ed-row-0").unwrap().height > 2.0 * CODE_ROW_HEIGHT);
    h.press_key(Key::End, Modifiers::CTRL).unwrap();
    assert_eq!(tinted(&mut h), [1]);
    h.assert_clean();
}

struct Tabbed(Page);

impl App for Tabbed {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.0.update(msg)
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        Element::container("window")
            .child(
                code_editor(cx, "ed", "Text", &self.0.editor)
                    .height(240.0)
                    .build(Msg::Edit),
            )
            .on_key(|key, modifiers| {
                let switches = matches!(key, Key::Tab | Key::PageUp | Key::PageDown) && modifiers.ctrl;
                switches.then_some(Msg::NextTab)
            })
    }
}

#[test]
fn the_keys_that_switch_tabs_are_left_to_the_window() {
    let mut h = Harness::new(Tabbed(Page {
        editor: Editor::new("a\nb"),
        wrap: false,
        reveal: 0,
    }))
    .size(480, 320);
    h.focus("ed").unwrap();
    for key in [Key::Tab, Key::PageUp, Key::PageDown] {
        assert_eq!(
            h.press_key(key, Modifiers::CTRL).unwrap(),
            KeyOutcome::Message(Msg::NextTab),
            "{key:?}"
        );
    }
    assert_eq!(h.app().0.editor.text(), "a\nb");
}
