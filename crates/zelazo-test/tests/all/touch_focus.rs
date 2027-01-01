//! A finger that starts on a text field inside a page that scrolls by drag: a swipe scrolls the page and leaves the focus
//! alone, a tap focuses the field and places the caret.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Position, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{ElementExt, Span, selectable_text, text_input};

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

/// A list of texts that can be selected and links.
struct Notes;

impl App for Notes {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let mut list = at(0.0, 0.0, WIDTH, HEIGHT);
        (list.overflow_y, list.direction) = (Overflow::Scroll, FlexDirection::Column);
        let note = |index: usize| {
            let spans = [Span::plain("Some words to read and "), Span::link("a link", ())];
            selectable_text(cx, &format!("note-{index}"), &spans).map_node(|mut node| {
                node.layout.size.height = Dimension::Px(40.0);
                node.layout.shrink = 0.0;
                node
            })
        };
        Element::container("list").layout(list).with_children((0..20).map(note))
    }
}

#[test]
fn the_first_swipe_over_a_text_that_can_be_selected_scrolls_and_selects_nothing() {
    for on_link in [false, true] {
        let mut ui = Harness::new(Notes).size(WIDTH as u32, HEIGHT as u32).drag_scrolls(true);
        let key = if on_link { "note-3-link-0" } else { "note-3-text" };
        let start = ui.rect(key).unwrap();
        let (x, y) = (start.x + 10.0, start.y + 10.0);
        ui.press_down((x, y)).unwrap();
        for step in 1..=10 {
            ui.drag_to(x + step as f32, y - 6.0 * step as f32).unwrap();
        }
        ui.release((x + 10.0, y - 60.0)).unwrap();
        let store = ui.runtime().ui();
        assert_eq!(store.scroll[&"list".into()].y, 60.0);
        let selected = store.text.values().any(|cursor| cursor.caret != cursor.anchor);
        assert!(!selected, "on a link: {on_link}");
    }
}
