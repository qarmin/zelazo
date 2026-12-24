//! What a code editor shares with the text fields: the menu under the right button and the primary selection.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_text_core::Editor;
use zelazo_widgets::{
    EditorInput, TextMenuInput, TextMenuState, apply_input, apply_read_only_input, code_editor, text_menu,
    with_editor_menu,
};

#[derive(Clone, Debug)]
enum Msg {
    Edit(EditorInput),
    Menu(TextMenuInput),
}

struct Page {
    editor: Editor,
    menu: TextMenuState,
    locked: bool,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Edit(input) if self.locked => apply_read_only_input(&mut self.editor, input).into_task(),
            Msg::Edit(input) => apply_input(&mut self.editor, input).into_task(),
            Msg::Menu(input) => self.menu.apply(input),
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let code = code_editor(cx, "code", "Code", &self.editor)
            .height(160.0)
            .read_only(self.locked)
            .build(Msg::Edit);
        Element::container("window")
            .fill()
            .child(with_editor_menu(cx, code, &self.editor, Msg::Menu))
            .with_children(text_menu(cx, "menu", &self.menu, Msg::Menu))
    }
}

fn harness(locked: bool) -> Harness<Page> {
    let page = Page {
        editor: Editor::new("one two\nthree"),
        menu: TextMenuState::default(),
        locked,
    };
    Harness::new(page).size(420, 320)
}

/// A point over the first line, `chars` characters into it.
fn over(h: &mut Harness<Page>, chars: f32) -> (f32, f32) {
    let line = h.rect("code-line-0").unwrap_or_else(|error| panic!("{error:?}"));
    (line.x + line.width * chars / 7.0, line.y + line.height / 2.0)
}

#[test]
fn the_menu_cuts_and_pastes_and_offers_what_can_be_done() {
    let mut h = harness(false);
    let (x, y) = over(&mut h, 1.5);
    h.context_click(Selector::Point(x, y)).unwrap();
    assert!(h.click("menu-item-1").is_err(), "nothing is selected to copy");
    h.key(Key::Escape).unwrap();
    h.click_times(Selector::Point(x, y), 2).unwrap();
    h.context_click(Selector::Point(x, y)).unwrap();
    h.assert_clean();
    h.click("menu-item-0").unwrap();
    assert_eq!(h.app().editor.text(), " two\nthree");
    assert_eq!(h.clipboard().as_deref(), Some("one"));
    h.press_key(Key::End, Modifiers::CTRL).unwrap();
    h.context_click(Selector::Point(x, y)).unwrap();
    h.click("menu-item-2").unwrap();
    assert_eq!(h.app().editor.text(), " two\nthreeone");
}

#[test]
fn text_selected_by_a_drag_is_offered_when_the_drag_ends() {
    let mut h = harness(false);
    let (from, y) = over(&mut h, 4.0);
    let (to, _) = over(&mut h, 7.0);
    h.press_down((from, y)).unwrap();
    h.drag_to(to, y).unwrap();
    assert_eq!(h.primary_selection(), None);
    h.release((to, y)).unwrap();
    assert_eq!(h.primary_selection().as_deref(), Some("two"));
    h.press_key(Key::Home, Modifiers::SHIFT).unwrap();
    assert_eq!(h.primary_selection().as_deref(), Some("one "));
    assert_eq!(h.clipboard(), None);
}

#[test]
fn a_middle_click_pastes_where_the_pointer_is_and_not_into_a_read_only_editor() {
    let mut h = harness(false);
    h.set_primary_selection("X\nY");
    let (x, y) = over(&mut h, 3.0);
    h.middle_click(Selector::Point(x, y)).unwrap();
    assert_eq!(h.app().editor.text(), "oneX\nY two\nthree");
    let mut locked = harness(true);
    locked.set_primary_selection("X");
    locked.middle_click(Selector::Point(x, y)).unwrap();
    assert_eq!(locked.app().editor.text(), "one two\nthree");
    locked.click_times(Selector::Point(x, y), 3).unwrap();
    assert_eq!(locked.primary_selection().as_deref(), Some("one two\n"));
}
