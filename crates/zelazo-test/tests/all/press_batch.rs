//! A press, a move and the release that came in one batch, with no frame between them, and presses at the edge of a control.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, checkbox, column, label, text_input, virtual_list};

#[derive(Default)]
struct Page {
    saved: u32,
    agreed: bool,
    behind: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Save,
    Agree(bool),
    Typed(String),
    Behind,
}

const ROWS: usize = 60;

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Save => self.saved += 1,
            Msg::Agree(agreed) => self.agreed = agreed,
            Msg::Behind => self.behind += 1,
            Msg::Typed(_) => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let rows = virtual_list(cx, "rows", "Rows", ROWS, 30.0)
            .height(120.0)
            .build(|row| button(cx, format!("go-{row}"), format!("Go {row}")).on_press(Msg::Save));
        column(
            cx,
            "page",
            Space::Md,
            [
                text_input(cx, "name", "Name", "").build().on_input(Msg::Typed),
                checkbox(cx, "agree", "Agree", self.agreed).on_toggle(Msg::Agree),
                button(cx, "save", "Save").on_press(Msg::Save),
                label("words", "Words"),
                rows,
            ],
        )
        .on_press(Msg::Behind)
        .skipped_by_tab()
    }
}

fn focus(h: &Harness<Page>) -> Option<&str> {
    h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str)
}

#[test]
fn a_press_with_a_move_before_its_release_in_one_batch_is_a_click() {
    let mut h = Harness::new(Page::default()).size(300, 320);
    let at = h.rect("save").unwrap().center();
    h.press_at((at.x, at.y), Modifiers::NONE, 1).unwrap();
    h.drag_to(at.x + 1.0, at.y + 1.0).unwrap();
    h.release((at.x + 1.0, at.y + 1.0)).unwrap();
    assert_eq!(h.app().saved, 1);
}

#[test]
fn a_press_in_the_padding_of_a_control_is_its_own() {
    let mut h = Harness::new(Page::default()).size(300, 320);
    for key in ["name", "agree"] {
        let rect = h.rect(key).unwrap();
        for (x, y) in [
            (rect.x + 1.0, rect.y + 1.0),
            (rect.right() - 1.0, rect.y + 1.0),
            (rect.x + 1.0, rect.bottom() - 1.0),
            (rect.right() - 1.0, rect.bottom() - 1.0),
        ] {
            h.runtime_mut().blur();
            h.click((x, y)).unwrap();
            assert_eq!(focus(&h), Some(key), "at {x}, {y}");
        }
    }
    assert_eq!(
        (h.app().behind, h.app().agreed),
        (0, false),
        "four toggles, none for the page"
    );
}

#[test]
fn tab_goes_through_the_rows_of_a_list_that_are_not_built_yet_and_back() {
    let mut h = Harness::new(Page::default()).size(300, 320);
    h.focus("go-0").unwrap();
    for row in 1..ROWS {
        h.key(Key::Tab).unwrap();
        assert_eq!(focus(&h), Some(format!("go-{row}").as_str()));
    }
    let shift = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };
    for row in (0..ROWS - 1).rev() {
        h.press_key(Key::Tab, shift).unwrap();
        assert_eq!(focus(&h), Some(format!("go-{row}").as_str()));
    }
    h.press_key(Key::Tab, shift).unwrap();
    assert_eq!(focus(&h), Some("save"));
}
