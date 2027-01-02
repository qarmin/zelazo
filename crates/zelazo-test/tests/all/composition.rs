//! Text an input method is composing stays in its field, whatever takes the focus away from it.

use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, NumberInput, NumberSpec, NumberState, button, column, drag_value, text_input};

struct Form {
    name: String,
    city: String,
    width: NumberState,
    spec: NumberSpec,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Name(String),
    City(String),
    Width(NumberInput),
    ToCity,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(name) => self.name = name,
            Msg::City(city) => self.city = city,
            Msg::Width(input) => drop(self.width.apply(input, &self.spec)),
            Msg::ToCity => return Task::focus("city"),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "root",
            Space::Md,
            [
                text_input(cx, "name", "Name", self.name.clone())
                    .build()
                    .on_input(Msg::Name),
                text_input(cx, "city", "City", self.city.clone())
                    .build()
                    .on_input(Msg::City),
                Element::container("row")
                    .child(drag_value(cx, "width", "Width", &self.width, &self.spec).build(Msg::Width)),
                button(cx, "go", "Go").on_press(Msg::ToCity).keeps_focus(),
            ],
        )
    }
}

fn composing() -> Harness<Form> {
    let mut h = Harness::new(Form {
        name: String::new(),
        city: String::new(),
        width: NumberState::new(1.0),
        spec: NumberSpec::new(0.0..=1000.0),
    })
    .size(300, 260);
    h.type_text("name", "ab").expect("a field to compose in");
    h.ime_preedit("é", None).expect("a field to compose in");
    h.frame().expect("a field to compose in");
    h
}

fn texts(h: &Harness<Form>) -> (&str, &str) {
    (&h.app().name, &h.app().city)
}

fn assert_finished(h: &mut Harness<Form>, how: &str) {
    h.frame().expect("a field to compose in");
    assert_eq!(texts(h), ("abé", ""), "{how}");
    assert_eq!(h.runtime().ui().composition, None, "{how}");
    h.assert_clean();
}

#[test]
fn a_key_a_press_or_a_request_that_moves_the_focus_finishes_the_composition_where_it_was() {
    let mut h = composing();
    h.key(Key::Tab).unwrap();
    assert_finished(&mut h, "Tab");

    let mut h = composing();
    h.click("city").unwrap();
    assert_finished(&mut h, "a press on another field");

    let mut h = composing();
    h.click((290.0, 250.0)).unwrap();
    assert_finished(&mut h, "a press beside the fields");

    let mut h = composing();
    h.focus("city").unwrap();
    assert_finished(&mut h, "a screen reader");

    let mut h = composing();
    h.send(Msg::ToCity);
    h.pump_tasks();
    assert_finished(&mut h, "the application");
    h.ime_preedit("o", None).unwrap();
    h.ime_commit("ö").unwrap();
    assert_eq!(
        texts(&h),
        ("abé", "ö"),
        "the next composition is in the field of the focus"
    );
}

#[test]
fn a_commit_that_comes_after_the_focus_moved_goes_to_the_field_it_was_composed_in() {
    let mut h = composing();
    h.runtime_mut().focus(&"city".into()).unwrap();
    h.ime_commit("è").unwrap();
    assert_eq!(texts(&h), ("abè", ""));
}

#[test]
fn a_number_left_while_a_digit_is_composed_takes_the_digit() {
    let mut h = composing();
    h.click("width").unwrap();
    h.key(Key::Char('4')).unwrap();
    h.ime_preedit("2", None).unwrap();
    h.key(Key::Tab).unwrap();
    assert_eq!(h.app().width.value.to_bits(), 42.0_f64.to_bits());
}
