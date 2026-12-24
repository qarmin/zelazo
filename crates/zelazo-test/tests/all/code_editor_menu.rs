//! What a code editor shares with the text fields: the menu under the right button and the primary selection.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::NodeKey;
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
fn the_menu_key_opens_the_menu_at_the_caret() {
    let mut h = harness(false);
    h.focus("code").unwrap();
    h.press_key(Key::ContextMenu, Modifiers::NONE).unwrap();
    let caret = h.rect("code-caret").unwrap();
    assert_eq!(
        h.app().menu.open.as_ref().map(|menu| menu.at),
        Some((caret.x, caret.bottom()))
    );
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

/// An editor of more lines than it shows, under a finger.
fn touched(text: &str) -> Harness<Page> {
    let page = Page {
        editor: Editor::new(text),
        menu: TextMenuState::default(),
        locked: false,
    };
    Harness::new(page).size(420, 320).drag_scrolls(true)
}

fn long_text() -> String {
    format!("one two{}", "\nthree four".repeat(40))
}

fn scrolled(h: &Harness<Page>) -> f64 {
    let offset = h.runtime().ui().scroll.get(&NodeKey::new("code"));
    offset.map_or(0.0, |offset| offset.y)
}

fn hold(h: &mut Harness<Page>, (x, y): (f32, f32)) {
    h.press_down(Selector::Point(x, y)).expect("a press on the editor");
    h.advance(700);
}

#[test]
fn a_finger_that_stays_on_a_word_selects_it_and_opens_the_menu() {
    for text in ["one two", &long_text()] {
        let mut h = touched(text);
        let word = over(&mut h, 5.5);
        hold(&mut h, word);
        assert_eq!(h.app().editor.selected_text(), "two");
        assert!(h.app().menu.open.is_some());
        h.drag_to(word.0 + 4.0, word.1).unwrap();
        h.release(word).unwrap();
        assert_eq!(h.app().editor.selected_text(), "two", "the lift changes nothing");
        h.click("menu-item-0").unwrap();
        assert_eq!(h.clipboard().as_deref(), Some("two"));
        assert!(h.app().editor.text().starts_with("one "));
        h.assert_clean();
    }
}

#[test]
fn a_finger_held_on_a_selection_keeps_it_and_right_of_a_line_selects_nothing() {
    let mut h = touched("one two\nthree");
    let (x, y) = over(&mut h, 5.5);
    h.focus("code").unwrap();
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    hold(&mut h, (x, y));
    h.drag_to(x + 4.0, y).unwrap();
    h.release((x, y)).unwrap();
    assert_eq!(h.app().editor.selected_text(), "one two\nthree");
    assert!(h.click("menu-item-1").is_ok(), "copy");
    h.press_key(Key::Home, Modifiers::NONE).unwrap();
    hold(&mut h, (300.0, y));
    h.release((300.0, y)).unwrap();
    assert_eq!(h.app().editor.selected_text(), "");
    assert!(h.app().menu.open.is_some());
}

#[test]
fn a_second_tap_on_the_caret_or_a_double_tap_opens_the_menu() {
    let mut h = touched(&long_text());
    let (x, y) = over(&mut h, 3.0);
    for opened in [false, true] {
        h.click(Selector::Point(x, y)).unwrap();
        assert_eq!(h.app().menu.open.is_some(), opened);
    }
    h.key(Key::Escape).unwrap();
    let (x, y) = over(&mut h, 5.5);
    h.click(Selector::Point(x, y)).unwrap();
    assert!(h.app().menu.open.is_none(), "the caret went elsewhere");
    h.click_times(Selector::Point(x, y), 2).unwrap();
    assert_eq!(h.app().editor.selected_text(), "two");
    assert!(h.app().menu.open.is_some());
}

#[test]
fn a_finger_scrolls_the_editor_and_after_a_double_tap_selects_by_words() {
    let mut h = touched(&long_text());
    let (x, y) = over(&mut h, 1.0);
    h.drag(Selector::Point(x, y + 90.0), Selector::Point(x, y)).unwrap();
    assert!(scrolled(&h) > 60.0);
    assert_eq!(h.app().editor.selected_text(), "");
    assert!(h.app().menu.open.is_none());

    let mut h = touched(&long_text());
    let (from, to) = (over(&mut h, 1.0), over(&mut h, 5.5));
    h.click(from).unwrap();
    h.press_at(from, Modifiers::NONE, 2).unwrap();
    h.drag_to(to.0, to.1).unwrap();
    h.release_at(to, 2).unwrap();
    assert_eq!(h.app().editor.selected_text(), "one two");
    h.assert_clean();
}

#[test]
fn a_mouse_that_waits_on_a_word_opens_nothing() {
    let mut h = harness(false);
    let word = over(&mut h, 5.5);
    hold(&mut h, word);
    h.release(word).unwrap();
    assert_eq!(h.app().editor.selected_text(), "");
    assert!(h.app().menu.open.is_none());
}
