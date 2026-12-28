//! Options in sections, in a dropdown and in a combo box: the titles between them are passed over by keys and presses.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{
    ComboInput, ComboOptions, ComboState, DropdownInput, DropdownState, OptionSections, column, combo_box,
    dropdown_in_sections,
};

#[derive(Clone, Debug)]
enum Msg {
    Pick(DropdownInput),
    City(ComboInput),
}

struct Form {
    fruit: OptionSections,
    pick: DropdownState,
    cities: ComboOptions,
    city: ComboState,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Pick(input) => drop(self.pick.apply(input, self.fruit.labels())),
            Msg::City(input) => drop(self.city.apply(input, &self.cities)),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "form",
            Space::Md,
            [
                dropdown_in_sections(cx, "pick", "Fruit", &self.fruit, &self.pick, 160.0, Msg::Pick),
                combo_box(cx, "city", "City", &self.cities, &self.city).build(Msg::City),
            ],
        )
    }
}

fn form(sections: usize) -> Harness<Form> {
    let fruit = [
        ("Citrus", ["Lemon", "Orange"]),
        ("Berries", ["Currant", "Blueberry"]),
        ("Pomes", ["Apple", "Pear"]),
    ];
    let cities = [
        ("Poland", vec!["Warszawa", "Nowa Sól"]),
        ("Norway", vec!["Oslo", "Moss"]),
    ];
    Harness::new(Form {
        fruit: OptionSections::new(fruit.into_iter().cycle().take(sections)),
        pick: DropdownState::default(),
        cities: ComboOptions::in_sections(OptionSections::new(cities)).only_options(),
        city: ComboState::default(),
    })
    .size(300, 260)
}

fn press(h: &mut Harness<Form>, key: Key) {
    h.press_key(key, Modifiers::NONE).expect("the key is heard");
}

fn click(h: &mut Harness<Form>, key: &str) {
    let rect = h.rect(key).expect("it is there");
    h.click(Selector::Point(rect.x + 20.0, rect.y + rect.height / 2.0))
        .expect("the list hears it");
}

fn is_whole(h: &mut Harness<Form>, list: &str, key: &str) -> bool {
    let (list, row) = (
        h.rect(list).expect("an open list"),
        h.rect(key).expect("a row of the list"),
    );
    row.y >= list.y && row.bottom() <= list.bottom()
}

#[test]
fn a_press_on_a_title_of_a_dropdown_picks_nothing_and_one_on_an_option_that_one() {
    let mut h = form(2);
    h.click("pick-trigger").unwrap();
    assert_eq!(h.text("pick-section-1-title").as_deref(), Some("Berries"));
    click(&mut h, "pick-section-1");
    assert_eq!((h.app().pick.open, h.app().pick.selected), (true, None));
    click(&mut h, "pick-option-2");
    assert_eq!((h.app().pick.open, h.app().pick.selected), (false, Some(2)));
    assert_eq!(h.text("pick-value").as_deref(), Some("Currant"));
    h.assert_clean();
}

#[test]
fn the_keys_of_a_dropdown_pass_over_titles_and_bring_them_into_view_with_the_first_option() {
    let mut h = form(9);
    h.focus("pick-trigger").unwrap();
    press(&mut h, Key::Enter);
    press(&mut h, Key::Home);
    press(&mut h, Key::Down);
    press(&mut h, Key::Down);
    assert_eq!(h.app().pick.marked, Some(2), "Berries is no option");
    press(&mut h, Key::End);
    assert!(is_whole(&mut h, "pick-list", "pick-option-17"));
    for option in (0..17).rev() {
        press(&mut h, Key::Up);
        assert!(is_whole(&mut h, "pick-list", &format!("pick-option-{option}")));
        if option % 2 == 0 {
            assert!(is_whole(&mut h, "pick-list", &format!("pick-section-{}", option / 2)));
        }
    }
    h.assert_clean();
}

#[test]
fn a_combo_box_keeps_the_sections_of_what_matches_and_starts_with_the_best() {
    let mut h = form(2);
    h.focus("city").unwrap();
    press(&mut h, Key::Down);
    assert!(is_whole(&mut h, "city-list", "city-section-0") && is_whole(&mut h, "city-list", "city-section-1"));
    for part in ["city-section-1", "city-section-1-title"] {
        click(&mut h, part);
        assert!(h.app().city.is_open(), "{part}");
    }
    h.key(Key::Char('o')).unwrap();
    let mut y = |key: &str| h.rect(key).expect("a row").y;
    let rows = [
        "city-section-1",
        "city-option-2",
        "city-option-3",
        "city-section-0",
        "city-option-1",
    ];
    assert!(
        rows.map(&mut y).is_sorted(),
        "Oslo begins with it, Nowa Sól only holds it"
    );
    h.rect("city-option-0").unwrap_err();
    press(&mut h, Key::Down);
    press(&mut h, Key::Down);
    press(&mut h, Key::Enter);
    assert_eq!(h.app().city.text(), "Nowa Sól");
    h.assert_clean();
}
