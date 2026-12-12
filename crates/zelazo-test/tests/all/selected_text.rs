//! The selected letters of a field are painted in the look's color for them, over the selection box, and go back to
//! the text color when the selection collapses; a theme without that color keeps them in the text color.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Size};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, FieldLook, text_area, text_input};

const RED: &str = "#ff0000";

#[derive(Default)]
struct Form {
    line: String,
    note: String,
    selected_text: Option<&'static str>,
}

#[derive(Clone, Debug)]
enum Msg {
    Line(String),
    Note(String),
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Line(text) => self.line = text,
            Msg::Note(text) => self.note = text,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let look = |height: f32| {
            let mut look = FieldLook {
                selection: "#202020".into(),
                height,
                ..FieldLook::default()
            };
            if let Some(color) = self.selected_text {
                look.selected_text = color.into();
            }
            look
        };
        let area = text_area(cx, "note", "Note", self.note.clone())
            .look(look(80.0))
            .build()
            .map_node(|mut node| {
                node.layout.size = Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(80.0),
                };
                node
            })
            .on_input(Msg::Note);
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .child(
                text_input(cx, "line", "Line", self.line.clone())
                    .look(look(36.0))
                    .build()
                    .on_input(Msg::Line),
            )
            .child(area)
    }
}

fn reddish_pixels(h: &mut Harness<Form>, key: &str) -> usize {
    let rect = h.rect(key).expect("a laid out node");
    let frame = h.frame().expect("a frame");
    let (left, top) = (rect.x.max(0.0) as u32, rect.y.max(0.0) as u32);
    let (right, bottom) = (rect.right() as u32, rect.bottom() as u32);
    (top..bottom)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .filter(|&(x, y)| frame.pixel(x, y).is_some_and(|[r, g, ..]| r > g.saturating_add(80)))
        .count()
}

fn spans(h: &mut Harness<Form>, key: &str) -> serde_json::Value {
    let node = h.node_json(key).expect("the node");
    node.pointer("/style/text_spans").cloned().unwrap_or_default()
}

#[test]
fn selected_letters_take_their_own_color_in_a_field_and_an_area_and_lose_it_when_the_selection_collapses() {
    let mut h = Harness::new(Form {
        selected_text: Some(RED),
        ..Form::default()
    })
    .size(300, 160);
    h.type_text("line", "Hello world").unwrap();
    h.press_key(Key::Left, Modifiers::SHIFT).unwrap();
    h.press_key(Key::Left, Modifiers::SHIFT).unwrap();
    assert_eq!(
        spans(&mut h, "line-text"),
        serde_json::json!([{"start": 9, "end": 11, "color": RED}])
    );
    assert!(reddish_pixels(&mut h, "line-text") > 10, "the last two letters are red");
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    assert_eq!(spans(&mut h, "line-text"), serde_json::Value::Null);
    assert_eq!(reddish_pixels(&mut h, "line-text"), 0);

    h.type_text("note", "first line\nsecond").unwrap();
    h.press_key(Key::Up, Modifiers::SHIFT).unwrap();
    assert!(spans(&mut h, "note-text").is_array(), "{}", spans(&mut h, "note-text"));
    assert!(
        reddish_pixels(&mut h, "note-text") > 10,
        "the selection over two lines is red"
    );
    h.assert_clean();
}

#[test]
fn a_theme_without_the_color_for_selected_letters_keeps_them_in_the_text_color() {
    let mut h = Harness::new(Form {
        selected_text: Some("color.not_in_this_theme"),
        ..Form::default()
    })
    .size(300, 160);
    h.type_text("line", "Hello").unwrap();
    h.press_key(Key::Home, Modifiers::SHIFT).unwrap();
    assert_eq!(spans(&mut h, "line-text"), serde_json::Value::Null);
    h.assert_clean();

    let mut bundled = Harness::new(Form::default()).size(300, 160);
    bundled.type_text("line", "Hello").unwrap();
    bundled.press_key(Key::Home, Modifiers::SHIFT).unwrap();
    assert_eq!(
        spans(&mut bundled, "line-text"),
        serde_json::json!([{"start": 0, "end": 5, "color": "color.text_selected"}]),
        "the bundled themes define it, as the text color"
    );
    assert_eq!(reddish_pixels(&mut bundled, "line-text"), 0);
}
