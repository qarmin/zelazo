//! The keys of a dropdown, closed and open, with few, many, fewer and no options.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{DropdownInput, DropdownState, button, column, dialog, dropdown};

#[derive(Clone, Debug)]
enum Msg {
    Pick(DropdownInput),
    Other,
    Leave,
}

struct Form {
    options: Vec<String>,
    pick: DropdownState,
    picked: Vec<usize>,
    in_dialog: bool,
    left: bool,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Pick(input) => self.picked.extend(self.pick.apply(input, &self.options)),
            Msg::Other => {}
            Msg::Leave => self.left = true,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let form = column(
            cx,
            "form",
            Space::Md,
            [
                dropdown(cx, "pick", "Pick", &self.options, &self.pick, 200.0, Msg::Pick),
                button(cx, "other", "Other").on_press(Msg::Other),
            ],
        );
        if self.in_dialog {
            dialog(cx, "dialog", "Order", [form]).on_key(|key, _| (key == Key::Escape).then_some(Msg::Leave))
        } else {
            form
        }
    }
}

fn form(options: impl IntoIterator<Item = &'static str>, selected: Option<usize>) -> Harness<Form> {
    focused(Form {
        options: options.into_iter().map(str::to_owned).collect(),
        pick: DropdownState {
            selected,
            ..DropdownState::default()
        },
        picked: Vec::new(),
        in_dialog: false,
        left: false,
    })
}

fn focused(form: Form) -> Harness<Form> {
    let mut h = Harness::new(form).size(400, 300);
    h.focus("pick-trigger").expect("the trigger takes the focus");
    h
}

fn sizes(selected: usize) -> Harness<Form> {
    form(["Small", "Medium", "Large", "Huge"], Some(selected))
}

fn press(h: &mut Harness<Form>, key: Key) {
    h.press_key(key, Modifiers::NONE).expect("the key is heard");
}

/// The option drawn as the one Enter takes.
fn marked(h: &mut Harness<Form>) -> Option<String> {
    let tree = h.tree().expect("a tree");
    let rows = || tree.nodes.iter().filter(|node| node.key.as_str().contains("-option-"));
    rows()
        .find(|node| node.state.current)
        .or_else(|| rows().find(|node| node.state.selected))
        .and_then(|node| node.name.as_ref().map(ToString::to_string))
}

fn in_view(h: &mut Harness<Form>, option: usize) -> bool {
    let list = h.rect("pick-list").expect("an open list");
    let option = h.rect(format!("pick-option-{option}").as_str()).expect("the option");
    option.y >= list.y && option.bottom() <= list.bottom()
}

#[test]
fn the_arrows_walk_the_open_list_and_only_enter_picks() {
    let mut h = sizes(1);
    press(&mut h, Key::Space);
    press(&mut h, Key::Down);
    press(&mut h, Key::Down);
    assert!(h.app().pick.open, "the list stays while the user looks for an option");
    assert_eq!(h.app().pick.selected, Some(1), "nothing is picked yet");
    assert_eq!(marked(&mut h).as_deref(), Some("Huge"));
    press(&mut h, Key::Enter);
    assert_eq!((h.app().pick.open, h.app().pick.selected), (false, Some(3)));
    assert_eq!(h.app().picked, [3], "one pick, not one for each option passed");
    h.assert_clean();
}

#[test]
fn escape_leaves_the_choice_and_tab_takes_what_is_marked() {
    let mut h = sizes(1);
    press(&mut h, Key::Enter);
    press(&mut h, Key::End);
    press(&mut h, Key::Escape);
    assert_eq!((h.app().pick.open, h.app().pick.selected), (false, Some(1)));
    press(&mut h, Key::Enter);
    assert_eq!(marked(&mut h).as_deref(), Some("Medium"), "the old mark is gone");
    press(&mut h, Key::Up);
    press(&mut h, Key::Tab);
    assert_eq!((h.app().pick.open, h.app().pick.selected), (false, Some(0)));

    press(&mut h, Key::Tab);
    h.focus("pick-trigger").unwrap();
    press(&mut h, Key::Enter);
    press(&mut h, Key::End);
    h.click("other").unwrap();
    assert_eq!(h.app().pick.selected, Some(0), "a press elsewhere takes nothing");
}

#[test]
fn escape_of_a_closed_dropdown_is_left_to_the_dialog_around_it() {
    let mut h = focused(Form {
        options: vec!["Small".to_owned(), "Large".to_owned()],
        pick: DropdownState::default(),
        picked: Vec::new(),
        in_dialog: true,
        left: false,
    });
    press(&mut h, Key::Enter);
    press(&mut h, Key::Escape);
    assert_eq!((h.app().pick.open, h.app().left), (false, false));
    press(&mut h, Key::Escape);
    assert!(h.app().left);
}

#[test]
fn a_long_list_opens_at_the_chosen_option_and_follows_the_keys() {
    let mut h = form(["Option"; 60], Some(40));
    press(&mut h, Key::Enter);
    assert!(in_view(&mut h, 40), "{:?}", h.rect("pick-option-40"));
    for _ in 0..15 {
        press(&mut h, Key::Down);
    }
    assert!(in_view(&mut h, 55), "{:?}", h.rect("pick-option-55"));
    press(&mut h, Key::Home);
    assert!(in_view(&mut h, 0));
    press(&mut h, Key::PageDown);
    press(&mut h, Key::Escape);
    press(&mut h, Key::Enter);
    assert!(in_view(&mut h, 40), "opened again it shows the choice again");
    h.assert_clean();
}

#[test]
fn options_that_got_fewer_or_none_are_never_picked_past_their_end() {
    let mut h = form(["Red", "Green", "Blue"], Some(9));
    press(&mut h, Key::Up);
    assert_eq!(h.app().picked, [0]);
    let mut h = form([], None);
    press(&mut h, Key::Enter);
    for key in [Key::Down, Key::Up, Key::End, Key::PageDown, Key::Char('a'), Key::Enter] {
        press(&mut h, key);
    }
    if !h.app().pick.open {
        press(&mut h, Key::Enter);
    }
    if let Ok(list) = h.rect("pick-list") {
        h.click(Selector::Point(list.x + 5.0, list.y + 3.0)).unwrap();
    }
    assert_eq!(h.app().picked, Vec::<usize>::new());
    h.assert_clean();
}

#[test]
fn letters_typed_quickly_are_one_word() {
    let mut h = form(["Estonia", "Nepal", "Netherlands", "Norway", "Ecuador"], None);
    for letter in "net".chars() {
        press(&mut h, Key::Char(letter));
    }
    assert_eq!(h.app().pick.selected, Some(2));
    h.advance(2000);
    press(&mut h, Key::Char('e'));
    assert_eq!(h.app().pick.selected, Some(4), "a new word after a pause");
    h.advance(2000);
    press(&mut h, Key::Enter);
    press(&mut h, Key::Char('n'));
    press(&mut h, Key::Char('o'));
    assert_eq!((h.app().pick.open, h.app().pick.selected), (true, Some(4)));
    assert_eq!(marked(&mut h).as_deref(), Some("Norway"));
}

#[test]
fn alt_with_an_arrow_opens_and_closes_and_alt_with_a_letter_is_no_choice() {
    let mut h = sizes(1);
    h.press_key(Key::Down, Modifiers::ALT).unwrap();
    assert_eq!((h.app().pick.open, h.app().pick.selected), (true, Some(1)));
    press(&mut h, Key::Down);
    h.press_key(Key::Up, Modifiers::ALT).unwrap();
    assert_eq!((h.app().pick.open, h.app().pick.selected), (false, Some(2)));
    h.press_key(Key::Char('h'), Modifiers::ALT).unwrap();
    assert_eq!(h.app().pick.selected, Some(2));
}

#[test]
fn a_long_option_is_cut_in_the_trigger_and_widens_the_list() {
    let mut h = form(["Of a name much longer than the trigger is wide", "Short"], Some(0));
    let line = h.rect("pick-value").unwrap();
    let trigger = h.rect("pick-trigger").unwrap();
    assert!(
        line.y >= trigger.y && line.bottom() <= trigger.bottom(),
        "one line: {line:?}"
    );
    press(&mut h, Key::Enter);
    let list = h.rect("pick-list").unwrap();
    assert!(list.width > trigger.width, "{list:?}");
    let (option, label) = (h.rect("pick-option-0").unwrap(), h.rect("pick-option-0-label").unwrap());
    assert!(label.height <= option.height, "one line: {label:?}");
    h.assert_clean();
}
