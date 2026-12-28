//! A text field with options under it: typing, the keys, the pointer, the focus and a long list together.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, TextCursor, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{
    ComboInput, ComboOptions, ComboOutcome, ComboState, button, column, combo_box, dialog, label, row,
};

struct Form {
    options: ComboOptions,
    city: ComboState,
    outcomes: Vec<ComboOutcome>,
    others: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    City(ComboInput),
    Other,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::City(input) => self.outcomes.extend(self.city.apply(input, &self.options)),
            Msg::Other => self.others += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "page",
            Space::Md,
            [
                row(
                    cx,
                    "line",
                    Space::Md,
                    [
                        label("city-label", "City"),
                        combo_box(cx, "city", "City", &self.options, &self.city)
                            .width_chars(12)
                            .no_matches("No such city")
                            .build(Msg::City),
                    ],
                ),
                label("below", "Text under the field"),
                button(cx, "other", "Other").on_press(Msg::Other),
            ],
        )
    }
}

const CITIES: [&str; 5] = ["Warszawa", "Poznań", "Opole", "Gdynia", "Port Moresby"];

fn form(options: ComboOptions) -> Harness<Form> {
    Harness::new(Form {
        options,
        city: ComboState::default(),
        outcomes: Vec::new(),
        others: 0,
    })
    .size(300, 320)
}

fn typed(h: &mut Harness<Form>, text: &str) {
    for character in text.chars() {
        h.key(Key::Char(character)).expect("a key");
    }
}

fn focus(h: &Harness<Form>) -> Option<&str> {
    h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str)
}

fn caret(h: &Harness<Form>) -> Option<TextCursor> {
    h.runtime().ui().text.get(&zelazo_ir::NodeKey::new("city")).copied()
}

#[test]
fn typing_filters_the_arrows_mark_and_enter_takes_the_option_with_the_caret_after_it() {
    let mut h = form(ComboOptions::new(CITIES));
    h.focus("city").unwrap();
    typed(&mut h, "po");
    assert!(h.rect("city-option-1").is_ok() && h.rect("city-option-4").is_ok());
    assert!(h.rect("city-option-0").is_err(), "Warszawa does not match");
    let (first, second, inside) = (
        h.rect("city-option-1").unwrap(),
        h.rect("city-option-4").unwrap(),
        h.rect("city-option-2").unwrap(),
    );
    assert!(first.y < second.y && second.y < inside.y, "the best first");
    h.key(Key::Down).unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().city.text(), "Poznań");
    assert_eq!(h.app().outcomes.last(), Some(&ComboOutcome::Picked(1)));
    let end = "Poznań".len();
    assert_eq!(
        caret(&h),
        Some(TextCursor {
            caret: end,
            anchor: end
        })
    );
    typed(&mut h, "!");
    assert_eq!(h.app().city.text(), "Poznań!", "typing goes on after it");
    assert!(h.rect("city-option-1").is_err(), "nothing matches that");
    h.assert_clean();
}

#[test]
fn a_press_on_an_option_picks_it_and_the_field_keeps_the_focus() {
    let mut h = form(ComboOptions::new(CITIES));
    h.click("city-arrow").unwrap();
    assert_eq!(
        focus(&h),
        Some("city"),
        "the arrow opens the list and gives the focus to the field"
    );
    let (field, list) = (h.rect("city-box").unwrap(), h.rect("city-list").unwrap());
    assert_eq!(
        (list.x, list.y, list.width),
        (field.x, field.bottom() + 4.0, field.width)
    );
    let row = h.rect("city-option-2").unwrap();
    h.click(Selector::Point(row.x + 10.0, row.y + 5.0)).unwrap();
    assert_eq!((h.app().city.text(), h.app().city.is_open()), ("Opole", false));
    assert_eq!(focus(&h), Some("city"));
    assert_eq!(h.app().outcomes, [ComboOutcome::Picked(2)]);
    h.click("city-arrow").unwrap();
    h.click("city-arrow").unwrap();
    assert!(!h.app().city.is_open(), "the arrow closes it again");
    h.assert_clean();
}

#[test]
fn a_press_elsewhere_closes_the_list_and_tab_takes_what_is_marked() {
    let mut h = form(ComboOptions::new(CITIES).only_options());
    h.focus("city").unwrap();
    typed(&mut h, "gd");
    h.click("other").unwrap();
    assert_eq!((h.app().others, h.app().city.text()), (1, ""), "half a name is no city");
    assert!(!h.app().city.is_open());

    h.focus("city").unwrap();
    typed(&mut h, "gd");
    h.key(Key::Tab).unwrap();
    assert_eq!((focus(&h), h.app().city.text()), (Some("other"), "Gdynia"));
    assert_eq!(h.app().outcomes.last(), Some(&ComboOutcome::Picked(3)));
    h.frame().unwrap();
    assert!(
        !h.app().city.is_open() && focus(&h) == Some("other"),
        "nothing takes the focus back"
    );
    h.assert_clean();
}

#[test]
fn escape_closes_the_list_then_takes_the_draft_back() {
    let mut h = form(ComboOptions::new(CITIES).only_options());
    h.focus("city").unwrap();
    typed(&mut h, "gdy");
    h.key(Key::Enter).unwrap();
    h.key(Key::Backspace).unwrap();
    assert_eq!(h.app().city.text(), "Gdyni");
    h.key(Key::Escape).unwrap();
    assert_eq!((h.app().city.text(), h.app().city.is_open()), ("Gdyni", false));
    h.key(Key::Escape).unwrap();
    assert_eq!(h.app().city.text(), "Gdynia");
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    h.key(Key::Delete).unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().outcomes.last(), Some(&ComboOutcome::Cleared));
    h.assert_clean();
}

#[test]
fn a_list_of_ten_thousand_builds_the_rows_in_view_and_follows_the_marked_one() {
    let mut h = form(ComboOptions::new((0..10_000).map(|index| format!("Item {index}"))));
    h.click("city-arrow").unwrap();
    let nodes = h.tree().unwrap().nodes.len();
    assert!(nodes < 80, "{nodes} nodes");
    h.key(Key::Up).unwrap();
    let inside = |h: &mut Harness<Form>, key: &str| {
        let (list, option) = (h.rect("city-list").unwrap(), h.rect(key).unwrap());
        assert!(
            option.y >= list.y && option.bottom() <= list.bottom(),
            "{key}: {option:?} in {list:?}"
        );
    };
    inside(&mut h, "city-option-9999");
    h.key(Key::PageUp).unwrap();
    inside(&mut h, "city-option-9991");
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().city.text(), "Item 9991");
    h.key(Key::Down).unwrap();
    inside(&mut h, "city-option-9991");
    h.key(Key::Down).unwrap();
    inside(&mut h, "city-option-9992");
    typed(&mut h, "0");
    assert!(h.rect("city-no-matches").is_ok(), "Item 99910 is not there");
    h.key(Key::Backspace).unwrap();
    h.key(Key::Backspace).unwrap();
    inside(&mut h, "city-option-999");
    h.assert_clean();
}

#[test]
fn the_wheel_moves_the_list_away_from_the_marked_option_and_it_stays() {
    let mut h = form(ComboOptions::new((0..100).map(|index| format!("Item {index}"))));
    h.click("city-arrow").unwrap();
    h.key(Key::Down).unwrap();
    h.scroll("city-list", 0.0, 560.0).unwrap();
    h.frame().unwrap();
    let row = h.rect("city-option-21").unwrap();
    h.click(Selector::Point(row.x + 10.0, row.y + 5.0)).unwrap();
    assert_eq!(h.app().city.text(), "Item 21");
    h.assert_clean();
}

#[test]
fn a_long_text_scrolls_in_the_field_and_widens_neither_it_nor_the_list() {
    let mut h = form(ComboOptions::new([
        "a very long option that goes on past the width of its field",
    ]));
    let before = h.rect("city-box").unwrap();
    h.focus("city").unwrap();
    typed(&mut h, "a very long option that goes on");
    assert_eq!(h.rect("city-box").unwrap(), before);
    assert_eq!(h.rect("city").unwrap(), before);
    assert_eq!(h.rect("city-list").unwrap().width, before.width);
    h.assert_clean();
}

struct Order {
    options: ComboOptions,
    city: ComboState,
    sent: u32,
    closed: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum OrderMsg {
    City(ComboInput),
    Send,
    Close,
}

impl App for Order {
    type Msg = OrderMsg;

    fn update(&mut self, msg: OrderMsg) -> Task<OrderMsg> {
        match msg {
            OrderMsg::City(input) => drop(self.city.apply(input, &self.options)),
            OrderMsg::Send => self.sent += 1,
            OrderMsg::Close => self.closed = true,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<OrderMsg> {
        let page = column(cx, "page", Space::Md, [label("behind", "Behind the dialog")]);
        let form = dialog(
            cx,
            "order",
            "Order",
            [
                combo_box(cx, "city", "City", &self.options, &self.city).build(OrderMsg::City),
                button(cx, "send", "Send").on_press(OrderMsg::Send),
            ],
        );
        page.child(form.on_key(|key, _| (key == Key::Escape).then_some(OrderMsg::Close)))
    }
}

#[test]
fn in_a_dialog_the_list_lies_over_the_rows_below_and_the_first_escape_closes_only_the_list() {
    let mut h = Harness::new(Order {
        options: ComboOptions::new(CITIES),
        city: ComboState::default(),
        sent: 0,
        closed: false,
    })
    .size(400, 400);
    h.click("city-arrow").unwrap();
    let send = h.rect("send").unwrap();
    h.click(Selector::Point(send.x + 10.0, send.y + 10.0)).unwrap();
    assert_eq!(h.app().sent, 0, "the press went to the option over the button");
    assert_eq!((h.app().city.text(), h.app().city.is_open()), ("Warszawa", false));
    h.key(Key::Down).unwrap();
    h.key(Key::Escape).unwrap();
    assert_eq!((h.app().city.is_open(), h.app().closed), (false, false));
    h.key(Key::Escape).unwrap();
    assert!(h.app().closed, "with the list closed it is the dialog's");
    h.assert_clean();
}

#[test]
fn an_option_typed_in_full_is_taken_before_a_longer_one_that_begins_the_same() {
    for leave in [Key::Enter, Key::Tab] {
        let mut h = form(ComboOptions::new(["Apple pie", "Apple"]).only_options());
        h.click("city").unwrap();
        typed(&mut h, "Apple");
        h.key(leave).unwrap();
        assert_eq!(h.app().city.text(), "Apple", "{leave:?}");
    }
}

#[test]
fn a_press_on_the_line_that_says_nothing_matches_changes_nothing() {
    for part in ["city-no-matches", "city-no-matches-text"] {
        let mut h = form(ComboOptions::new(CITIES));
        h.focus("city").unwrap();
        typed(&mut h, "xyz");
        let row = h.rect(part).unwrap();
        h.click(Selector::Point(row.x + 5.0, row.y + 5.0)).unwrap();
        assert_eq!((focus(&h), h.app().city.is_open()), (Some("city"), true), "{part}");
    }
}
