//! A field asks with every letter for its caret to be in sight (`Element::scroll_to_point`): where it is already, the
//! view is not built a second time for it.

use std::sync::atomic::{AtomicUsize, Ordering};

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_text_core::Editor;
use zelazo_widgets::{EditorInput, ElementExt, apply_input, code_editor, column, text_area};

#[derive(Clone, Debug)]
enum Msg {
    Note(String),
    Code(EditorInput),
}

struct Page {
    note: String,
    code: Editor,
    edits: u64,
    builds: AtomicUsize,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Note(text) => {
                self.note = text;
                Task::none()
            }
            Msg::Code(input) => {
                self.edits += 1;
                apply_input(&mut self.code, input).into_task()
            }
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        self.builds.fetch_add(1, Ordering::Relaxed);
        let note = text_area(cx, "note", "Note", self.note.clone()).build();
        let code = code_editor(cx, "code", "Code", &self.code)
            .height(120.0)
            .reveal_caret(self.edits);
        column(cx, "page", Space::Md, [note.on_input(Msg::Note), code.build(Msg::Code)])
    }
}

fn page() -> Harness<Page> {
    let lines = "a line of text\n".repeat(40);
    let page = Page {
        note: lines.clone(),
        code: Editor::new(&lines),
        edits: 0,
        builds: AtomicUsize::new(0),
    };
    Harness::new(page).size(400, 400)
}

fn offset(h: &Harness<Page>, key: &str) -> f64 {
    h.runtime().ui().scroll.get(&key.into()).map_or(0.0, |at| at.y)
}

fn builds_of(h: &mut Harness<Page>, act: impl FnOnce(&mut Harness<Page>)) -> usize {
    h.frame().expect("a frame");
    let before = h.app().builds.load(Ordering::Relaxed);
    act(h);
    h.frame().expect("a frame");
    h.app().builds.load(Ordering::Relaxed) - before
}

#[test]
fn a_letter_typed_in_sight_builds_the_view_once() {
    for key in ["note", "code"] {
        let mut h = page();
        h.focus(key).unwrap();
        h.press_key(Key::End, Modifiers::CTRL).unwrap();
        h.type_text(key, "a").unwrap();
        h.frame().unwrap();
        let at = offset(&h, key);
        assert!(at > 0.0, "{key} shows its end");
        assert_eq!(builds_of(&mut h, |h| h.type_text(key, "b").unwrap()), 1, "{key}");
        assert_eq!(offset(&h, key), at);
        h.assert_clean();
    }
}

#[test]
fn a_caret_out_of_sight_is_still_brought_into_it() {
    for key in ["note", "code"] {
        let mut h = page();
        h.focus(key).unwrap();
        h.press_key(Key::Home, Modifiers::CTRL).unwrap();
        h.scroll(key, 0.0, 300.0).unwrap();
        assert!(offset(&h, key) > 100.0, "{key}");
        h.type_text(key, "b").unwrap();
        h.frame().unwrap();
        assert!(offset(&h, key) < 1.0, "{key} went back to its first line");
        h.assert_clean();
    }
}
