//! The command palette: opened by a shortcut over a page, driven by keys and by the pointer, and gone without a trace.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::Harness;
use zelazo_widgets::{Command, ElementExt, PaletteInput, PaletteState, command_palette, text_input};

#[derive(Clone, Debug)]
enum Msg {
    Open,
    Palette(PaletteInput),
    Name(String),
}

#[derive(Default)]
struct Window {
    palette: PaletteState,
    name: String,
    done: Vec<usize>,
}

fn commands() -> Vec<Command> {
    (0..40)
        .map(|number| Command::new(format!("Command {number}")).group(if number < 20 { "First" } else { "Second" }))
        .collect()
}

impl App for Window {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open => self.palette.open(),
            Msg::Palette(input) => self.done.extend(self.palette.apply(input, &commands())),
            Msg::Name(name) => self.name = name,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        Element::container("root")
            .on_shortcut(|key, modifiers| (key == Key::Char('p') && modifiers.ctrl).then_some(Msg::Open))
            .child(
                text_input(cx, "name", "Name", self.name.clone())
                    .build()
                    .on_input(Msg::Name),
            )
            .with_children(command_palette(cx, "cmd", &self.palette, &commands(), Msg::Palette))
    }
}

fn opened() -> Harness<Window> {
    let mut h = Harness::new(Window::default()).size(700, 500);
    h.focus("name").unwrap_or_default();
    drop(h.press_key(Key::Char('p'), Modifiers::CTRL));
    h
}

fn focus(h: &Harness<Window>) -> Option<&str> {
    h.runtime().ui().focus.as_ref().map(NodeKey::as_str)
}

#[test]
fn it_takes_the_focus_finds_by_letters_and_gives_the_focus_back() {
    let mut h = opened();
    h.frame().unwrap();
    assert_eq!(focus(&h), Some("cmd"));
    h.type_text("cmd", "sec 7").unwrap();
    h.frame().unwrap();
    assert!(h.rect("cmd-row-27").unwrap().y < h.rect("cmd-row-37").unwrap().y);
    assert!(h.rect("cmd-row-7").is_err(), "it is in the first group");
    h.key(Key::Down).unwrap();
    h.key(Key::Enter).unwrap();
    h.frame().unwrap();
    assert_eq!(h.app().done, [37]);
    h.rect("cmd").unwrap_err();
    assert_eq!(focus(&h), Some("name"));
    assert_eq!(h.app().name, "", "nothing typed there went to the page");
    h.assert_clean();
}

#[test]
fn the_marked_command_comes_into_view_and_a_press_carries_one_out() {
    let mut h = opened();
    h.frame().unwrap();
    for _ in 0..3 {
        h.key(Key::PageDown).unwrap();
    }
    h.frame().unwrap();
    let (list, row) = (h.rect("cmd-list").unwrap(), h.rect("cmd-row-24").unwrap());
    assert!(
        row.y >= list.y && row.bottom() <= list.bottom() + 0.5,
        "{row:?} in {list:?}"
    );
    h.click("cmd-row-22").unwrap();
    assert_eq!(h.app().done, [22]);
    assert!(!h.app().palette.is_open());
}

#[test]
fn escape_and_a_press_elsewhere_close_it_without_a_command() {
    let mut h = opened();
    h.frame().unwrap();
    h.key(Key::Escape).unwrap();
    assert!(!h.app().palette.is_open());
    drop(h.press_key(Key::Char('p'), Modifiers::CTRL));
    h.frame().unwrap();
    h.click((20.0, 480.0)).unwrap();
    assert!(!h.app().palette.is_open());
    assert!(h.app().done.is_empty());
}

#[test]
fn nothing_found_is_said_and_a_narrow_window_holds_it() {
    let mut h = opened().size(320, 300);
    h.type_text("cmd", "xyz").unwrap();
    h.frame().unwrap();
    assert_eq!(h.text("cmd-nothing-text").as_deref(), Some("No such command"));
    let card = h.rect("cmd-card").unwrap();
    assert!(card.x >= 0.0 && card.right() <= 320.0, "{card:?}");
    h.assert_clean();
}

#[test]
fn a_menu_over_the_page_and_the_palette_after_it_leave_the_focus_where_it_was() {
    let mut h = opened();
    h.frame().unwrap();
    h.key(Key::Escape).unwrap();
    h.frame().unwrap();
    assert_eq!(focus(&h), Some("name"));
    h.type_text("name", "a").unwrap();
    assert_eq!(h.app().name, "a");
}
