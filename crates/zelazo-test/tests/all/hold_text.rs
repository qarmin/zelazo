//! A finger held on a text field, as the long press that opens the edit menu on a phone: it takes the word under it
//! and leaves a selection it was held on as it is.
use zelazo_app::{App, Element, Hold, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{ElementExt, text_input};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 120;
const MIDDLE: f32 = 40.0;
const HOLD_PAUSE: u64 = 700;
const TEXT: &str = "hello world";

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Typed(String),
    Held,
    Menu,
}

struct Page {
    text: String,
    holds: u32,
    menus: u32,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Typed(text) => self.text = text,
            Msg::Held => self.holds += 1,
            Msg::Menu => self.menus += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        text_input(cx, "field", "Field", self.text.clone())
            .build()
            .on_input(Msg::Typed)
            .on_hold(|hold| (hold == Hold::Started).then_some(Msg::Held))
            .on_text_menu(Msg::Menu)
    }
}

fn harness() -> Harness<Page> {
    Harness::new(Page {
        text: TEXT.into(),
        holds: 0,
        menus: 0,
    })
    .size(WIDTH, HEIGHT)
    .drag_scrolls(true)
}

fn selection(ui: &Harness<Page>) -> Option<(usize, usize)> {
    let cursor = ui.runtime().ui().text.get(&NodeKey::new("field"))?;
    Some((cursor.anchor.min(cursor.caret), cursor.anchor.max(cursor.caret)))
}

fn hold_at(ui: &mut Harness<Page>, x: f32) -> Result<(), zelazo_test::HarnessError> {
    let point = Selector::Point(x, MIDDLE);
    ui.press_down(point.clone())?;
    ui.advance(HOLD_PAUSE);
    ui.release_at(point, 1)?;
    Ok(())
}

#[test]
fn a_hold_selects_the_word_under_the_finger() {
    let mut ui = harness();
    hold_at(&mut ui, 20.0).unwrap();
    assert_eq!(ui.app().holds, 1);
    assert_eq!(selection(&ui), Some((0, 5)));
}

#[test]
fn a_hold_on_a_selection_keeps_it() {
    let mut ui = harness();
    ui.click("field").unwrap();
    ui.press_key(
        zelazo_app::Key::Char('a'),
        zelazo_app::Modifiers {
            ctrl: true,
            ..zelazo_app::Modifiers::NONE
        },
    )
    .unwrap();
    assert_eq!(selection(&ui), Some((0, TEXT.len())));
    hold_at(&mut ui, 20.0).unwrap();
    assert_eq!(ui.app().holds, 1);
    assert_eq!(selection(&ui), Some((0, TEXT.len())), "the selection survived the hold");
}

#[test]
fn the_jitter_of_a_finger_held_on_a_field_changes_no_selection() {
    let mut ui = harness();
    hold_at(&mut ui, 20.0).unwrap();
    ui.press_key(
        zelazo_app::Key::Char('a'),
        zelazo_app::Modifiers {
            ctrl: true,
            ..zelazo_app::Modifiers::NONE
        },
    )
    .unwrap();
    assert_eq!(selection(&ui), Some((0, TEXT.len())));
    let point = Selector::Point(20.0, MIDDLE);
    ui.press_down(point.clone()).unwrap();
    ui.drag_to(21.0, MIDDLE).unwrap();
    ui.advance(HOLD_PAUSE);
    ui.drag_to(20.0, MIDDLE).unwrap();
    ui.release_at(point, 1).unwrap();
    assert_eq!(selection(&ui), Some((0, TEXT.len())));
}

#[test]
fn the_word_is_taken_as_the_hold_starts_not_when_the_finger_lifts() {
    let mut ui = harness();
    let point = Selector::Point(20.0, MIDDLE);
    ui.press_down(point).unwrap();
    ui.advance(HOLD_PAUSE);
    assert_eq!(selection(&ui), Some((0, 5)));
}

#[test]
fn a_hold_past_the_end_of_the_text_only_places_the_caret() {
    let mut ui = harness();
    hold_at(&mut ui, 300.0).unwrap();
    assert_eq!(ui.app().holds, 1);
    assert_eq!(selection(&ui), Some((TEXT.len(), TEXT.len())));
}

fn tap_at(ui: &mut Harness<Page>, x: f32) -> Result<(), zelazo_test::HarnessError> {
    let point = Selector::Point(x, MIDDLE);
    ui.press_down(point.clone())?;
    ui.advance(50);
    ui.release_at(point, 1)?;
    Ok(())
}

#[test]
fn a_second_tap_on_the_caret_asks_for_the_touch_menu_and_a_tap_elsewhere_does_not() {
    let mut ui = harness();
    tap_at(&mut ui, 20.0).unwrap();
    assert_eq!(ui.app().menus, 0, "the first tap only places the caret");
    tap_at(&mut ui, 60.0).unwrap();
    assert_eq!(ui.app().menus, 0, "another place");
    tap_at(&mut ui, 60.0).unwrap();
    assert_eq!(ui.app().menus, 1, "the caret stood there already");
}

#[test]
fn a_double_tap_past_the_end_of_the_text_asks_for_the_touch_menu_too() {
    let mut ui = harness();
    let point = Selector::Point(300.0, MIDDLE);
    ui.press_down(point.clone()).unwrap();
    ui.advance(50);
    ui.release_at(point.clone(), 1).unwrap();
    ui.press_down(point.clone()).unwrap();
    ui.advance(50);
    ui.release_at(point, 2).unwrap();
    assert!(
        ui.app().menus >= 1,
        "no word under the finger, yet a double tap asks for the menu"
    );
}

#[test]
fn a_word_is_taken_by_any_part_of_its_last_letter() {
    let mut ui = harness();
    let text = ui.rect("field-text").unwrap();
    let mut found = Vec::new();
    for step in 1..text.width as u16 {
        let point = Selector::Point(text.x + f32::from(step), MIDDLE);
        ui.press_down(point.clone()).unwrap();
        ui.advance(HOLD_PAUSE);
        ui.release_at(point, 1).unwrap();
        found.push(selection(&ui).unwrap());
        ui.click(Selector::Point(300.0, MIDDLE)).unwrap();
    }
    found.dedup();
    let blank = found.iter().filter(|(from, to)| from == to).count();
    assert!(found.contains(&(0, 5)) && found.contains(&(6, 11)), "{found:?}");
    assert_eq!((found.len(), blank), (2, 0), "no gap between the two words: {found:?}");
}
