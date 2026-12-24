//! A menu built at the root for a field in a popover, and buttons that Tab passes by.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome, Selector};
use zelazo_widgets::{ElementExt, TextMenuInput, TextMenuState, button, column, text_input, text_menu, with_text_menu};

#[derive(Clone, Debug)]
enum Msg {
    Name(String),
    Menu(TextMenuInput),
    Close,
    Row,
}

#[derive(Default)]
struct Page {
    name: String,
    menu: TextMenuState,
    closed: u32,
    scoped: bool,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(name) => self.name = name,
            Msg::Menu(input) => return self.menu.apply(input),
            Msg::Close => self.closed += 1,
            Msg::Row => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let popover = |cx: &ViewCx| {
            let field = text_input(cx, "name", "Name", self.name.clone())
                .build()
                .on_input(Msg::Name);
            column(cx, "popover", Space::Sm, [with_text_menu(cx, field, Msg::Menu)]).on_press_outside(Msg::Close)
        };
        let popover = if self.scoped {
            cx.scoped("side", popover)
        } else {
            popover(cx)
        };
        let rows = ["one", "two"].map(|key| button(cx, key, key).on_press(Msg::Row).skipped_by_tab());
        column(cx, "root", Space::Md, [popover])
            .with_children(rows)
            .child(button(cx, "last", "Last").on_press(Msg::Row))
            .with_children(text_menu(cx, "menu", &self.menu, Msg::Menu))
    }
}

fn page(scoped: bool) -> Harness<Page> {
    let app = Page {
        name: "Anna".to_owned(),
        scoped,
        ..Page::default()
    };
    Harness::new(app).size(400, 500)
}

#[test]
fn a_pick_in_the_menu_of_a_field_is_a_press_inside_of_the_popover_of_the_field() {
    for scoped in [false, true] {
        let mut h = page(scoped);
        let field = if scoped { "side:name" } else { "name" };
        h.context_click(field).unwrap();
        assert!(h.app().menu.open.is_some());
        h.click(Selector::from("menu-item-3")).unwrap();
        assert_eq!(h.app().closed, 0, "scoped: {scoped}");
        assert!(h.app().menu.open.is_none());
        h.click("last").unwrap();
        assert_eq!(h.app().closed, 1, "a press beside both closes it");
    }
}

#[test]
fn tab_passes_a_node_by_that_a_press_still_focuses() {
    let mut h = page(false);
    h.focus("name").unwrap();
    let next = h.key(Key::Tab).unwrap();
    assert!(matches!(next, KeyOutcome::FocusMoved(key) if key.as_str() == "last"));
    h.click("one").unwrap();
    assert_eq!(
        h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("one")
    );
    let next = h.key(Key::Tab).unwrap();
    assert!(
        matches!(next, KeyOutcome::FocusMoved(key) if key.as_str() == "last"),
        "Tab goes on from there"
    );
    h.click("two").unwrap();
    let back = h.press_key(Key::Tab, Modifiers::SHIFT).unwrap();
    assert!(matches!(back, KeyOutcome::FocusMoved(key) if key.as_str() == "name"));
}
