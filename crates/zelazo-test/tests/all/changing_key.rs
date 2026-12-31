//! Nodes whose key is made of what they show or of a counter, told by the lints; pages, notices and lists are not.

use zelazo_app::{App, Element, Inbox, Space, Task, ViewCx};
use zelazo_ir::EventKind;
use zelazo_test::{DesignLint, DesignRules, Harness, LintLevel, Selector};
use zelazo_widgets::{ElementExt as _, button, column, label, row, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Tick,
    Name(String),
    Like,
}

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    /// A value in the key of the label that shows it.
    Meter,
    /// The same with a button in the row, several rows.
    Rows,
    /// The last lines of a log that is not scrolled, each with a key of its own.
    Log,
    /// A notice that gives way to the next one, which can be closed.
    Notices,
    /// Rows that trade places.
    Sorted,
    /// A field with its length in the key.
    Field,
    /// A button with its state in the key.
    Toggle,
    /// A button with a number in the key and in its label.
    Counter,
    /// A row and the button in it, both with the state in the key.
    LikedRow,
    /// A step of a wizard with the button to the next one, which has other things in it.
    Wizard,
    Steady,
}

struct Page {
    screen: Screen,
    tick: u32,
    name: String,
    liked: bool,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Tick => self.tick += 1,
            Msg::Name(name) => self.name = name,
            Msg::Like => self.liked = !self.liked,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let tick = self.tick;
        let close = |key: String| button(cx, key, "Close").on_press(Msg::Like);
        let children: Vec<Element<Msg>> = match self.screen {
            Screen::Meter => vec![label(&format!("cpu-{tick}"), format!("{tick}%"))],
            Screen::Rows => (0..3)
                .map(|core| {
                    let key = format!("core-{core}-{tick}");
                    let texts = [
                        label(&format!("{key}-name"), format!("Core {core}")),
                        label(&format!("{key}-load"), format!("{tick}%")),
                        close(format!("{key}-close")),
                    ];
                    row(cx, &key, Space::Sm, texts)
                })
                .collect(),
            Screen::Log => (tick * 4..tick * 4 + 4)
                .map(|line| {
                    let texts = [
                        label(&format!("line-{line}-time"), format!("12:00:{line:02}")),
                        label(&format!("line-{line}-level"), "INFO"),
                        label(&format!("line-{line}-text"), format!("read the file {line}")),
                    ];
                    row(cx, &format!("line-{line}"), Space::Sm, texts)
                })
                .collect(),
            Screen::Notices => {
                let said = ["Saved", "Copied", "Sent", "Moved", "Gone", "Back"];
                let text = said.iter().cycle().nth(tick as usize).copied().unwrap_or_default();
                let parts = [
                    label(&format!("notice-{tick}-text"), text),
                    close(format!("notice-{tick}-close")),
                ];
                vec![row(cx, &format!("notice-{tick}"), Space::Sm, parts)]
            }
            Screen::Sorted => (0..3)
                .map(|place| (place + tick) % 3)
                .map(|item| label(&format!("item-{item}"), "Item"))
                .collect(),
            Screen::Field => {
                let key = format!("name-{}", self.name.len());
                vec![
                    text_input(cx, &key, "Name", self.name.clone())
                        .build()
                        .on_input(Msg::Name),
                ]
            }
            Screen::Toggle => vec![button(cx, format!("like-{}", self.liked), "Like").on_press(Msg::Like)],
            Screen::Counter => {
                vec![button(cx, format!("pressed-{tick}"), format!("Pressed {tick} times")).on_press(Msg::Tick)]
            }
            Screen::LikedRow => vec![row(
                cx,
                &format!("song-{}", self.liked),
                Space::Sm,
                [
                    label(&format!("song-{}-name", self.liked), "Northern Letters"),
                    button(cx, format!("like-{}", self.liked), "Like").on_press(Msg::Like),
                ],
            )],
            Screen::Wizard => vec![row(
                cx,
                &format!("step-{tick}"),
                Space::Sm,
                [button(cx, format!("next-{tick}"), if tick == 0 { "Address" } else { "Pay" }).on_press(Msg::Tick)],
            )],
            Screen::Steady => vec![label("cpu", format!("{tick}%")), close("close".to_owned())],
        };
        column(cx, "page", Space::Md, children)
    }
}

fn opened(screen: Screen) -> Harness<Page> {
    named(screen, "Ann")
}

fn named(screen: Screen, name: &str) -> Harness<Page> {
    let page = Page {
        screen,
        tick: 0,
        name: name.to_owned(),
        liked: false,
    };
    Harness::new(page).size(400, 600)
}

fn changing(h: &mut Harness<Page>) -> Vec<DesignLint> {
    let mut lints = h
        .design_lints(&DesignRules::desktop().with_advice())
        .expect("looked at");
    lints.retain(|lint| matches!(lint, DesignLint::ChangingKey { .. }));
    lints
}

fn after_ticks(screen: Screen, ticks: usize) -> Vec<DesignLint> {
    let mut h = opened(screen);
    let inbox: Inbox<Msg> = h.runtime().inbox().clone();
    for _ in 0..ticks {
        inbox.sender().send(Msg::Tick);
        h.settle();
        h.tree().expect("drawn");
    }
    changing(&mut h)
}

#[test]
fn a_value_in_the_key_of_what_shows_it_is_told_once_it_changed_a_few_times() {
    assert_eq!(after_ticks(Screen::Meter, 2), []);
    let found = after_ticks(Screen::Meter, 4);
    let [
        lint @ DesignLint::ChangingKey {
            key,
            was,
            times: 4,
            message,
            used: None,
            focusable: false,
        },
    ] = &found[..]
    else {
        panic!("{found:?}");
    };
    assert_eq!(
        (key.as_str(), was.as_str(), message.as_str()),
        ("cpu-4", "cpu-3", "Tick")
    );
    assert_eq!(lint.level(), LintLevel::Advice, "nothing of the user's is lost");
    assert_eq!(
        lint.to_string(),
        "cpu-3 came back as cpu-4 without the user doing anything, 4 times so far (message Tick): it is a new node \
         each time, so no transition of it runs"
    );
}

#[test]
fn rows_that_lose_their_buttons_every_second_are_a_fault() {
    let found = after_ticks(Screen::Rows, 3);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found.iter().all(|lint| lint.level() == LintLevel::Fault), "{found:?}");
}

#[test]
fn other_things_at_the_same_place_have_keys_of_their_own() {
    for screen in [Screen::Log, Screen::Notices, Screen::Sorted, Screen::Steady] {
        assert_eq!(after_ticks(screen, 8), []);
    }
}

#[test]
fn a_field_that_changes_its_key_while_somebody_types_is_a_fault_at_the_first_letter() {
    let mut h = opened(Screen::Field);
    h.type_text(Selector::key("name-3"), "a").expect("typed");
    let found = changing(&mut h);
    let [
        DesignLint::ChangingKey {
            key,
            used: Some(EventKind::Text | EventKind::Change),
            focusable: true,
            ..
        },
    ] = &found[..]
    else {
        panic!("{found:?}");
    };
    assert_eq!(key, "name-4");
    assert_eq!(found[0].level(), LintLevel::Fault);
}

#[test]
fn a_button_with_its_state_in_its_key_is_a_fault_when_pressed() {
    let mut h = opened(Screen::Toggle);
    assert_eq!(changing(&mut h), []);
    h.click(Selector::key("like-false")).expect("pressed");
    assert_eq!(changing(&mut h).len(), 1);
}

#[test]
fn the_first_letter_in_an_empty_field_and_a_number_in_a_label_do_not_hide_it() {
    let mut h = named(Screen::Field, "");
    h.type_text(Selector::key("name-0"), "a").expect("typed");
    assert_eq!(changing(&mut h).len(), 1);

    let mut h = opened(Screen::Counter);
    h.click(Selector::key("pressed-0")).expect("pressed");
    assert_eq!(changing(&mut h).len(), 1);

    let mut h = opened(Screen::LikedRow);
    h.click(Selector::key("like-false")).expect("pressed");
    assert_eq!(changing(&mut h).len(), 1);

    let mut h = opened(Screen::Wizard);
    h.click(Selector::key("next-0")).expect("pressed");
    assert_eq!(changing(&mut h), [], "another step is another page");
}
