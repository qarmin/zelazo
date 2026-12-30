//! Texts of hundreds of millions of lines or characters, as one paste after another makes them.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_text_core::Editor;
use zelazo_widgets::{EditorInput, apply_input, code_editor};

struct Huge {
    editor: Editor,
    reveal: u64,
    wrap: bool,
}

impl App for Huge {
    type Msg = EditorInput;

    fn update(&mut self, input: EditorInput) -> Task<EditorInput> {
        apply_input(&mut self.editor, input);
        self.reveal += 1;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<EditorInput> {
        code_editor(cx, "ed", "Huge", &self.editor)
            .height(300.0)
            .reveal_caret(self.reveal)
            .wrap(self.wrap)
            .build(|input| input)
    }
}

fn harness(text: &str, wrap: bool) -> Harness<Huge> {
    let app = Huge {
        editor: Editor::new(text),
        reveal: 0,
        wrap,
    };
    Harness::new(app).size(600, 300)
}

#[test]
fn the_end_of_hundreds_of_millions_of_lines_is_reached_by_key_wheel_and_scroll_bar() {
    const LINES: usize = 300_000_000;
    let mut text = "\n".repeat(LINES);
    text.push_str("the end");
    let mut harness = harness(&text, false);
    let end = format!("ed-row-{LINES}");
    let at_the_end = |harness: &mut Harness<Huge>, how: &str| {
        let field = harness.rect("ed").unwrap();
        let line = harness
            .rect(end.as_str())
            .unwrap_or_else(|_| panic!("not built after {how}"));
        let above = harness.rect(format!("ed-row-{}", LINES - 1).as_str()).unwrap();
        assert!(
            (above.y + above.height - line.y).abs() < 0.01,
            "{how}: {above:?} {line:?}"
        );
        let gap = field.y + field.height - (line.y + line.height);
        assert!((0.0..=1.0).contains(&gap), "{how}: {line:?} in {field:?}");
    };
    harness.focus("ed").unwrap();
    harness.press_key(Key::End, Modifiers::CTRL).unwrap();
    at_the_end(&mut harness, "Ctrl+End");
    harness.scroll("ed", 0.0, -5000.0).unwrap();
    harness.rect(end.as_str()).unwrap_err();
    harness.scroll("ed", 0.0, 1e9).unwrap();
    at_the_end(&mut harness, "the wheel");
    harness.scroll("ed", 0.0, -1e11).unwrap();
    harness.rect("ed-row-0").unwrap();
    harness.press_at((593.0, 5.0), Modifiers::NONE, 1).unwrap();
    harness.drag_to(593.0, 299.0).unwrap();
    at_the_end(&mut harness, "the scroll bar");
}
