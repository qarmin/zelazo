//! The menu key and Shift+F10 on things that are not text: the menu opens at the selected row or under the control.

use zelazo_app::{App, Element, Key, Modifiers, PointerPress, Task, ViewCx};
use zelazo_ir::{FlexDirection, LayoutStyle};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{button, context_menu, select_list};

const FILES: [&str; 4] = ["one.txt", "two.txt", "three.txt", "four.txt"];

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Select(usize),
    Menu(f32, f32),
    Pick(usize),
    Close,
    Nothing,
}

#[derive(Default)]
struct Files {
    selected: usize,
    menu: Option<(f32, f32)>,
    picked: Vec<usize>,
}

fn column() -> LayoutStyle {
    LayoutStyle {
        direction: FlexDirection::Column,
        ..LayoutStyle::default()
    }
}

impl App for Files {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Select(row) => self.selected = row,
            Msg::Menu(x, y) => self.menu = Some((x, y)),
            Msg::Pick(item) => {
                self.picked.push(item);
                self.menu = None;
            }
            Msg::Close => self.menu = None,
            Msg::Nothing => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut board = Element::container("board")
            .layout(column())
            .on_context_menu(|press: PointerPress| Msg::Menu(press.x, press.y))
            .child(button(cx, "new", "New file").on_press(Msg::Nothing))
            .child(select_list(cx, "files", "Files", FILES, Some(self.selected)).on_select(Msg::Select));
        if let Some(at) = self.menu {
            board = board.child(context_menu(cx, "menu", at, ["Open", "Delete"], Msg::Pick, Msg::Close));
        }
        Element::container("root")
            .layout(column())
            .child(board)
            .child(button(cx, "plain", "No menu here").on_press(Msg::Nothing))
    }
}

#[test]
fn the_menu_key_opens_the_menu_at_the_selected_row_and_the_focus_comes_back_to_it() {
    let mut h = Harness::new(Files {
        selected: 2,
        ..Files::default()
    })
    .size(400, 400);
    h.focus("files-2").unwrap();
    h.press_key(Key::ContextMenu, Modifiers::NONE).unwrap();
    let (row, menu) = (h.rect("files-2").unwrap(), h.rect("menu").unwrap());
    assert!(menu.y > row.y && menu.y <= row.bottom(), "{menu:?} at {row:?}");
    h.key(Key::Up).unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!((h.app().picked.as_slice(), h.app().menu), (&[1][..], None));
    h.key(Key::Down).unwrap();
    assert_eq!(h.app().selected, 3, "the arrows go on from the row that had the focus");
}

#[test]
fn the_menu_key_on_a_button_opens_the_menu_under_it_and_does_nothing_where_there_is_none() {
    let mut h = Harness::new(Files::default()).size(400, 400);
    h.focus("new").unwrap();
    h.press_key(Key::F(10), Modifiers::SHIFT).unwrap();
    let (control, menu) = (h.rect("new").unwrap(), h.rect("menu").unwrap());
    assert_eq!((menu.x, menu.y), (control.x, control.bottom()));
    h.key(Key::Escape).unwrap();
    h.focus("plain").unwrap();
    let outcome = h.press_key(Key::ContextMenu, Modifiers::NONE).unwrap();
    assert!(matches!(outcome, KeyOutcome::Ignored));
    assert!(h.app().menu.is_none());
}
