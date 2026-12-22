//! A finger that starts on a text field inside a page that scrolls by drag: a swipe scrolls the page and leaves the focus
//! alone, a tap focuses the field and places the caret.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Overflow, Position, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{ElementExt, text_input};

const WIDTH: f32 = 320.0;
const HEIGHT: f32 = 200.0;
const SHEET: f32 = 600.0;
const FIELD_TOP: f32 = 60.0;
const FIELD_HEIGHT: f32 = 40.0;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Typed(String),
}

struct Page {
    text: String,
}

fn at(x: f32, y: f32, width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(x),
            top: Some(y),
            ..Edges::default()
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    }
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let Msg::Typed(text) = msg;
        self.text = text;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let field = text_input(cx, "field", "Field", self.text.clone())
            .build()
            .map_node(|mut node| {
                let placed = at(20.0, FIELD_TOP, 200.0, FIELD_HEIGHT);
                (node.layout.position, node.layout.inset, node.layout.size) =
                    (placed.position, placed.inset, placed.size);
                node
            })
            .on_input(Msg::Typed);
        let sheet = Element::container("sheet")
            .layout(at(0.0, 0.0, WIDTH, SHEET))
            .child(field);
        let mut page = at(0.0, 0.0, WIDTH, HEIGHT);
        page.overflow_y = Overflow::ScrollHidden;
        Element::container("page").layout(page).drag_scrolls(None).child(sheet)
    }
}

fn harness() -> Harness<Page> {
    Harness::new(Page { text: "hello".into() })
        .size(WIDTH as u32, HEIGHT as u32)
        .drag_scrolls(true)
}

fn focused(ui: &Harness<Page>) -> Option<String> {
    ui.runtime().ui().focus.as_ref().map(|key| key.as_str().to_owned())
}

#[test]
fn a_swipe_that_starts_on_a_field_scrolls_the_page_and_does_not_focus_it() {
    let mut ui = harness();
    let middle = FIELD_TOP + FIELD_HEIGHT / 2.0;
    ui.drag(Selector::Point(100.0, middle), Selector::Point(100.0, middle - 50.0))
        .unwrap();
    assert_eq!(focused(&ui), None, "the field was not focused by the swipe");
    let top = ui
        .layout()
        .ok()
        .and_then(|layout| Some(layout.get(&"field".into())?.rect.y))
        .unwrap_or(f32::NAN);
    assert_eq!(top, FIELD_TOP - 50.0, "the page followed the finger");
}

#[test]
fn a_tap_on_a_field_focuses_it() {
    let mut ui = harness();
    ui.click("field").unwrap();
    assert_eq!(focused(&ui).as_deref(), Some("field"));
}
