//! A page above an on-screen keyboard (`Element::reveals_focus`): the page is as tall as the window less the
//! keyboard while the keyboard shows, so it scrolls by as much as the keyboard covers; a field focused below the
//! keyboard's top comes up into view, the page follows a drag and a flick while the keyboard stays, and it is back
//! in place when the keyboard goes.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, Layer, LayoutStyle, Overflow, Position, RevealFocus, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{ElementExt, button, text_input};

const WIDTH: f32 = 320.0;
const HEIGHT: f32 = 400.0;
const KEYBOARD: f32 = 150.0;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Typed(usize, String),
    Hide,
}

struct Page {
    reveal: RevealFocus,
    fields: [String; 3],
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

/// Where the fields stand on the page: one high, one just above the keyboard's top, one low.
const FIELDS: [f32; 3] = [20.0, 200.0, 340.0];

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Typed(index, text) => {
                if let Some(field) = self.fields.get_mut(index) {
                    *field = text;
                }
            }
            Msg::Hide => return Task::blur(),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let keyboard = cx.focused().is_some_and(|focused| focused.takes_text);
        let fields = FIELDS.iter().zip(&self.fields).enumerate().map(|(index, (top, text))| {
            text_input(cx, &format!("field_{index}"), "Field", text.clone())
                .build()
                .map_node(|mut node| {
                    let placed = at(20.0, *top, 200.0, 40.0);
                    (node.layout.position, node.layout.inset, node.layout.size) =
                        (placed.position, placed.inset, placed.size);
                    node
                })
                .on_input(move |text| Msg::Typed(index, text))
        });
        let sheet = Element::container("sheet")
            .layout(at(0.0, 0.0, WIDTH, HEIGHT))
            .with_children(fields);
        let shown = if keyboard { HEIGHT - KEYBOARD } else { HEIGHT };
        let mut page = at(0.0, 0.0, WIDTH, shown);
        page.overflow_y = Overflow::ScrollHidden;
        let page = Element::container("page")
            .layout(page)
            .drag_scrolls(None)
            .reveals_focus(self.reveal)
            .child(sheet);
        let keys = keyboard.then(|| {
            Element::container("keyboard")
                .layout(at(0.0, HEIGHT - KEYBOARD, WIDTH, KEYBOARD))
                .layer(Layer::Modal)
                .child(button(cx, "hide", "Hide").on_press(Msg::Hide).keeps_focus())
        });
        Element::container("window")
            .layout(at(0.0, 0.0, WIDTH, HEIGHT))
            .child(page)
            .with_children(keys)
    }
}

fn harness(reveal: RevealFocus) -> Harness<Page> {
    let page = Page {
        reveal,
        fields: Default::default(),
    };
    Harness::new(page).size(WIDTH as u32, HEIGHT as u32)
}

fn top_of(ui: &mut Harness<Page>, key: &str) -> f32 {
    ui.layout()
        .ok()
        .and_then(|layout| Some(layout.get(&key.into())?.rect.y))
        .unwrap_or(f32::NAN)
}

#[test]
fn a_field_focused_under_the_keyboard_comes_up_by_the_keyboard_height() {
    let mut ui = harness(RevealFocus::End);
    ui.click("field_2").unwrap();
    assert_eq!(
        top_of(&mut ui, "field_2"),
        340.0 - KEYBOARD,
        "the page went up by all it can"
    );
    assert!(
        top_of(&mut ui, "field_2") + 40.0 <= HEIGHT - KEYBOARD,
        "above the keyboard"
    );
    ui.type_text("field_2", "low").unwrap();
    assert_eq!(ui.app().fields[2], "low");
    ui.click("hide").unwrap();
    assert_eq!(top_of(&mut ui, "field_2"), 340.0, "the keyboard went, the page is back");
    ui.assert_clean();
}

#[test]
fn a_field_that_shows_above_the_keyboard_leaves_the_page_where_it_is() {
    let mut ui = harness(RevealFocus::End);
    ui.click("field_0").unwrap();
    assert_eq!(top_of(&mut ui, "field_0"), 20.0);
    ui.click("field_1").unwrap();
    assert_eq!(top_of(&mut ui, "field_1"), 200.0);
}

#[test]
fn the_nearest_reveal_moves_the_page_the_least() {
    let mut ui = harness(RevealFocus::Nearest);
    ui.click("field_2").unwrap();
    assert_eq!(top_of(&mut ui, "field_2"), HEIGHT - KEYBOARD - 40.0);
}

#[test]
fn the_page_follows_a_drag_and_a_flick_while_the_keyboard_shows() {
    let mut ui = harness(RevealFocus::End);
    ui.click("field_1").unwrap();
    ui.drag(Selector::Point(280.0, 200.0), Selector::Point(280.0, 120.0))
        .unwrap();
    assert_eq!(top_of(&mut ui, "field_1"), 120.0, "dragged up by 80");
    ui.flick(Selector::Point(280.0, 60.0), Selector::Point(280.0, 220.0), 80)
        .unwrap();
    ui.advance(3000);
    assert_eq!(top_of(&mut ui, "field_1"), 200.0, "flicked back to the top");
    ui.flick(Selector::Point(280.0, 220.0), Selector::Point(280.0, 60.0), 80)
        .unwrap();
    ui.advance(3000);
    assert_eq!(
        top_of(&mut ui, "field_1"),
        200.0 - KEYBOARD,
        "no further than the keyboard covers"
    );
    assert_eq!(
        ui.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("field_1"),
        "still typing there"
    );
    ui.click("hide").unwrap();
    assert_eq!(top_of(&mut ui, "field_1"), 200.0);
    ui.drag(Selector::Point(280.0, 200.0), Selector::Point(280.0, 120.0))
        .unwrap();
    assert_eq!(
        top_of(&mut ui, "field_1"),
        200.0,
        "without the keyboard there is nothing to scroll"
    );
}

#[test]
fn a_page_scrolled_away_from_the_focused_field_stays_until_the_focus_moves() {
    let mut ui = harness(RevealFocus::End);
    ui.click("field_2").unwrap();
    ui.drag(Selector::Point(280.0, 60.0), Selector::Point(280.0, 210.0))
        .unwrap();
    assert_eq!(
        top_of(&mut ui, "field_2"),
        340.0,
        "the user scrolled it back under the keyboard"
    );
    ui.type_text("field_2", "x").unwrap();
    assert_eq!(top_of(&mut ui, "field_2"), 340.0, "typing does not move the page");
    ui.click("field_0").unwrap();
    ui.focus("field_2").unwrap();
    assert_eq!(
        top_of(&mut ui, "field_2"),
        340.0 - KEYBOARD,
        "focused again, it comes up again"
    );
}

/// A plain list of buttons that scrolls, with nothing said about the focus.
struct Buttons;

impl App for Buttons {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let mut scrolling = at(0.0, 0.0, 200.0, 100.0);
        scrolling.overflow_y = Overflow::Scroll;
        let buttons = (0..5).map(|index| {
            let place = at(0.0, 45.0 * index as f32, 100.0, 40.0);
            button(cx, format!("button-{index}"), "Go").on_press(()).layout(place)
        });
        Element::container("list").layout(scrolling).with_children(buttons)
    }
}

#[test]
fn a_box_that_scrolls_shows_what_the_keyboard_goes_to_and_stands_still_under_a_press() {
    let mut ui = Harness::new(Buttons).size(200, 100);
    let top = |ui: &mut Harness<Buttons>, key: &str| ui.rect(key).expect("laid out").y;
    ui.click("button-2").unwrap();
    assert_eq!(top(&mut ui, "button-2"), 90.0, "the press lands where the pointer is");
    ui.key(zelazo_test::Key::Tab).unwrap();
    assert_eq!(top(&mut ui, "button-3"), 60.0);
    ui.key(zelazo_test::Key::Tab).unwrap();
    assert_eq!(top(&mut ui, "button-4"), 60.0);
    ui.focus("button-0").unwrap();
    assert_eq!(top(&mut ui, "button-0"), 0.0);
}
