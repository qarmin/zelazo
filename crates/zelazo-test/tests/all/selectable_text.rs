//! `selectable_text`: a text that is only read, whose letters the pointer selects and Ctrl+C copies.
use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_layout::Rect;
use zelazo_scene::Part;
use zelazo_test::{DesignRules, Harness};
use zelazo_widgets::{Span, button, column, selectable_text};

const TITLE: &str = "Large title";
const FIRST: &str = "One line with ";
const LINK: &str = "a link in it";
const LAST: &str = "\nand a short line";

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Followed,
    Pressed,
    Letter(char),
}

#[derive(Default)]
struct Page(Vec<Msg>);

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.0.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let spans = [
            Span::plain(TITLE).typography("type.heading"),
            Span::plain("\n"),
            Span::plain(FIRST),
            Span::link(LINK, Msg::Followed),
            Span::plain(LAST),
        ];
        let parts = [
            selectable_text(cx, "said", &spans),
            button(cx, "next", "Next").on_press(Msg::Pressed),
        ];
        column(cx, "page", zelazo_app::Space::Md, parts)
            .map_node(|mut node| {
                node.layout = LayoutStyle {
                    size: Size {
                        width: Dimension::Px(360.0),
                        height: Dimension::Auto,
                    },
                    ..node.layout
                };
                node
            })
            .on_key(|key, _| match key {
                Key::Char(letter) => Some(Msg::Letter(letter)),
                _ => None,
            })
            .skipped_by_tab()
    }
}

fn page() -> Harness<Page> {
    let mut ui = Harness::new(Page::default()).size(400, 300);
    ui.assert_clean();
    ui
}

fn drag(ui: &mut Harness<Page>, from: (f32, f32), to: (f32, f32)) {
    ui.press_at(from, Modifiers::NONE, 1).expect("the harness takes it");
    ui.drag_to(to.0, to.1).expect("the harness takes it");
    ui.release(to).expect("the harness takes it");
}

fn copied(ui: &mut Harness<Page>) -> Option<String> {
    ui.press_key(Key::Char('c'), Modifiers::CTRL)
        .expect("the harness takes it");
    ui.clipboard()
}

fn focus(ui: &mut Harness<Page>) -> Option<String> {
    let tree = ui.tree().expect("the harness takes it");
    tree.nodes
        .iter()
        .find(|node| node.focused)
        .map(|node| node.key.to_string())
}

fn text_rect(ui: &mut Harness<Page>) -> Rect {
    ui.rect("said-text").expect("the harness takes it")
}

#[test]
fn a_drag_over_lines_of_different_heights_selects_what_is_under_it() {
    let mut ui = page();
    let text = text_rect(&mut ui);
    assert_eq!(text.height, 28.0 + 20.0 + 20.0);
    // From the middle of the high first line to the start of the last one.
    drag(&mut ui, (text.x, text.y + 20.0), (text.x, text.y + 28.0 + 20.0 + 2.0));
    assert_eq!(copied(&mut ui), Some(format!("{TITLE}\n{FIRST}{LINK}\n")));
    assert_eq!(ui.design_lints(&DesignRules::desktop()).unwrap(), []);
}

#[test]
fn a_double_click_takes_a_word_and_ctrl_a_all_of_it() {
    let mut ui = page();
    let text = text_rect(&mut ui);
    let word = (text.x + 10.0, text.bottom() - 10.0);
    ui.press_at(word, Modifiers::NONE, 2).unwrap();
    ui.release(word).unwrap();
    assert_eq!(copied(&mut ui).as_deref(), Some("and"));
    ui.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    assert_eq!(copied(&mut ui), Some(format!("{TITLE}\n{FIRST}{LINK}{LAST}")));
}

#[test]
fn it_is_no_stop_for_tab_and_leaves_the_keys_to_the_page() {
    let mut ui = page();
    ui.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(focus(&mut ui).as_deref(), Some("said-link-0"));
    ui.press_key(Key::Enter, Modifiers::NONE).unwrap();
    let text = text_rect(&mut ui);
    ui.click((text.x + 5.0, text.y + 5.0)).unwrap();
    assert_eq!(focus(&mut ui).as_deref(), Some("said"));
    ui.press_key(Key::Char('j'), Modifiers::NONE).unwrap();
    ui.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(ui.app().0, [Msg::Followed, Msg::Letter('j')]);
}

#[test]
fn a_link_in_it_is_followed_by_a_press() {
    let mut ui = page();
    ui.click("said-link-0").unwrap();
    assert_eq!(ui.app().0, [Msg::Followed]);
}

#[test]
fn shift_and_the_arrows_move_the_end_of_the_selection_and_plain_arrows_are_not_taken() {
    let mut ui = page();
    let text = text_rect(&mut ui);
    let at = (text.x, text.bottom() - 10.0);
    ui.click(at).unwrap();
    for _ in 0..3 {
        ui.press_key(Key::Right, Modifiers::SHIFT).unwrap();
    }
    ui.press_key(Key::Right, Modifiers::NONE).unwrap();
    assert_eq!(copied(&mut ui).as_deref(), Some("and"));
    ui.press_key(Key::Up, Modifiers::SHIFT).unwrap();
    assert!(copied(&mut ui).is_some_and(|text| text.ends_with('\n') && text.len() > 10));
}

#[test]
fn the_focus_a_closed_menu_gives_back_draws_no_ring_around_the_text() {
    let mut ui = page();
    ui.focus("said").unwrap();
    let (list, _) = ui.display_list().unwrap();
    assert!(list.commands.iter().all(|command| command.part != Part::Focus));
}

#[derive(Clone)]
struct Changing(&'static str);

impl App for Changing {
    type Msg = &'static str;

    fn update(&mut self, msg: &'static str) -> Task<&'static str> {
        self.0 = msg;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<&'static str> {
        Element::container("root").child(selectable_text(cx, "said", &[Span::plain(self.0)]))
    }
}

#[test]
fn a_text_that_changes_while_a_part_of_it_is_selected_keeps_a_selection_it_has() {
    let mut ui = Harness::new(Changing("abcdefgh")).size(300, 100);
    ui.assert_clean();
    let text = ui.rect("said-text").unwrap();
    let (from, to) = ((text.x + 1.0, text.y + 5.0), (text.x + 25.0, text.y + 5.0));
    ui.press_at(from, Modifiers::NONE, 1).unwrap();
    ui.drag_to(to.0, to.1).unwrap();
    ui.release(to).unwrap();
    for said in ["a", "\u{17a}\u{f3}", "", "abcdefghijk"] {
        ui.send(said);
        ui.frame().unwrap();
        ui.assert_clean();
        ui.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
        ui.press_key(Key::Right, Modifiers::SHIFT).unwrap();
        ui.assert_clean();
    }
}

#[test]
fn a_drag_that_starts_on_a_link_selects_and_does_not_follow_it() {
    let mut ui = page();
    let link = ui.rect("said-link-0").unwrap();
    let y = link.y + link.height / 2.0;
    drag(&mut ui, (link.x + 1.0, y), (link.right() - 1.0, y));
    assert_eq!(ui.app().0, []);
    assert_eq!(copied(&mut ui).as_deref(), Some(LINK));
}
