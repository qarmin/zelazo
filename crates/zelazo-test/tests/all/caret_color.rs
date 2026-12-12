//! A field's caret takes the look's caret color when it names one, and the text color otherwise.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Size};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, FieldLook, text_area, text_input};

const CARET: &str = "#ff0000";
const TEXT: &str = "#00ff00";

#[derive(Default)]
struct Form {
    line: String,
    note: String,
    plain: String,
}

#[derive(Clone, Debug)]
enum Msg {
    Line(String),
    Note(String),
    Plain(String),
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Line(text) => self.line = text,
            Msg::Note(text) => self.note = text,
            Msg::Plain(text) => self.plain = text,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let look = |caret: Option<&str>, height: f32| FieldLook {
            text: TEXT.into(),
            caret: caret.map(Into::into),
            height,
            ..FieldLook::default()
        };
        let area = text_area(cx, "note", "Note", self.note.clone())
            .look(look(Some(CARET), 80.0))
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
            .with_children([
                text_input(cx, "line", "Line", self.line.clone())
                    .look(look(Some(CARET), 36.0))
                    .build()
                    .on_input(Msg::Line),
                area,
                text_input(cx, "plain", "Plain", self.plain.clone())
                    .look(look(None, 36.0))
                    .build()
                    .on_input(Msg::Plain),
            ])
    }
}

fn caret_fill(h: &mut Harness<Form>, field: &str) -> serde_json::Value {
    // An area places its caret by its laid out width, which the view reads after a frame.
    h.frame().expect("a frame");
    let node = h
        .node_json(format!("{field}-caret").as_str())
        .expect("a caret in the focused field");
    node.pointer("/style/fill").cloned().unwrap_or_default()
}

#[test]
fn the_caret_takes_its_own_color_in_a_field_and_an_area_and_the_text_color_without_one() {
    let mut h = Harness::new(Form::default()).size(300, 200);
    h.type_text("line", "Hello").unwrap();
    assert_eq!(caret_fill(&mut h, "line"), serde_json::json!(CARET));
    h.type_text("note", "first line").unwrap();
    assert_eq!(caret_fill(&mut h, "note"), serde_json::json!(CARET));
    h.type_text("plain", "text").unwrap();
    assert_eq!(caret_fill(&mut h, "plain"), serde_json::json!(TEXT));
    h.assert_clean();
}
