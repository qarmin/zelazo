//! Keys nothing wants scroll what the focus is in, or the page.
use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{button, column, dialog, label, text_input};

#[derive(Default)]
struct Reader {
    dialog: bool,
}

fn long(key: &str, height: f32, rows: usize) -> Element<()> {
    Element::container(key)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            overflow_y: Overflow::Scroll,
            shrink: 0.0,
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Px(height),
            },
            ..LayoutStyle::default()
        })
        .with_children((0..rows).map(|row| label(&format!("{key}-{row}"), format!("Line {row}")).height(20.0)))
}

impl App for Reader {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let inner = long("notes", 60.0, 10).child(button(cx, "in-notes", "Note").on_press(()));
        let page = long("page", 200.0, 50).child(inner);
        let field = text_input(cx, "field", "Field", "text").build().on_press(());
        let mut parts = vec![button(cx, "tool", "Tool").on_press(()), field, page];
        if self.dialog {
            parts.push(dialog(cx, "asks", "Terms", [long("terms", 80.0, 30)]));
        }
        column(cx, "root", Space::Sm, parts)
    }
}

fn open(dialog: bool) -> Harness<Reader> {
    Harness::new(Reader { dialog }).size(300, 320)
}

fn top(h: &mut Harness<Reader>, key: &str) -> f64 {
    let layout = h.layout().expect("a layout");
    layout.get(&key.into()).expect("the box").scroll.height
}

#[test]
fn a_page_of_text_is_read_with_the_keys_alone() {
    let mut h = open(false);
    assert_eq!(h.key(Key::Down).unwrap(), KeyOutcome::Scrolled("page".into()));
    assert_eq!(top(&mut h, "page"), 40.0);
    h.key(Key::PageDown).unwrap();
    assert_eq!(top(&mut h, "page"), 200.0, "a line of the page before stays in sight");
    h.key(Key::PageUp).unwrap();
    h.key(Key::Up).unwrap();
    assert_eq!(top(&mut h, "page"), 0.0);
    assert_eq!(h.key(Key::Up).unwrap(), KeyOutcome::Ignored, "it is at the start");
    h.key(Key::End).unwrap();
    let end = top(&mut h, "page");
    assert!(end > 800.0, "{end}");
    h.key(Key::Home).unwrap();
    assert_eq!(top(&mut h, "page"), 0.0);
    assert_eq!(
        h.key(Key::Right).unwrap(),
        KeyOutcome::Ignored,
        "nothing scrolls across"
    );
    h.assert_clean();
}

#[test]
fn the_box_around_the_focus_goes_first_and_hands_on_at_its_end() {
    let mut h = open(false);
    h.focus("in-notes").unwrap();
    h.settle();
    h.key(Key::Home).unwrap();
    assert_eq!(top(&mut h, "notes"), 0.0);
    let page = top(&mut h, "page");
    h.key(Key::End).unwrap();
    assert!(top(&mut h, "notes") > 0.0);
    assert_eq!(top(&mut h, "page"), page);
    h.key(Key::Home).unwrap();
    assert_eq!(h.key(Key::Up).unwrap(), KeyOutcome::Scrolled("page".into()));
}

#[test]
fn a_button_in_a_toolbar_leaves_the_keys_to_the_page_and_a_field_only_the_page_keys() {
    let mut h = open(false);
    h.focus("tool").unwrap();
    h.key(Key::Down).unwrap();
    assert_eq!(top(&mut h, "page"), 40.0);
    h.focus("field").unwrap();
    for key in [Key::Down, Key::End, Key::Right] {
        h.key(key).unwrap();
    }
    assert_eq!(top(&mut h, "page"), 40.0);
    h.key(Key::PageDown).unwrap();
    assert_eq!(top(&mut h, "page"), 200.0);
}

#[test]
fn an_open_dialog_scrolls_and_not_the_page_under_it() {
    let mut h = open(true);
    h.key(Key::PageDown).unwrap();
    assert!(top(&mut h, "terms") > 0.0);
    h.key(Key::End).unwrap();
    h.key(Key::Down).unwrap();
    assert_eq!(top(&mut h, "page"), 0.0);
}
