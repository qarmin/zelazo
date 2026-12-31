use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::Code;
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, column, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Ask,
    Pin(String),
    Nowhere,
}

#[derive(Default)]
struct Locked {
    asking: bool,
    pin: String,
}

impl App for Locked {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Ask => {
                self.asking = true;
                Task::focus("pin")
            }
            Msg::Pin(text) => {
                self.pin = text;
                Task::none()
            }
            Msg::Nowhere => Task::focus("no-such-node"),
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut rows = vec![
            button(cx, "ask", "Unlock").on_press(Msg::Ask),
            button(cx, "nowhere", "Nowhere").on_press(Msg::Nowhere),
        ];
        if self.asking {
            rows.push(
                text_input(cx, "pin", "PIN", self.pin.clone())
                    .build()
                    .on_input(Msg::Pin),
            );
        }
        column(cx, "root", Space::Md, rows)
    }
}

#[test]
fn an_update_gives_the_focus_to_a_field_it_has_just_put_on_screen() {
    let mut ui = Harness::new(Locked::default()).size(320, 240);
    ui.click("ask").unwrap();
    assert_eq!(ui.runtime().ui().focus, Some("pin".into()));
    ui.click("nowhere").unwrap();
    assert_eq!(
        ui.runtime().ui().focus,
        Some("nowhere".into()),
        "a key no node has moves nothing"
    );
    let failures = ui.failures().unwrap();
    assert!(
        failures.len() == 1
            && failures[0].code == Code::UnknownFocusKey
            && failures[0].message.contains("no-such-node"),
        "but it is a warning, almost always a typo: {failures:?}"
    );
    ui.send(Msg::Ask);
    assert_eq!(
        ui.runtime().ui().focus,
        Some("pin".into()),
        "a message without an event may ask too"
    );
}

#[derive(Default)]
struct Disabled;

impl App for Disabled {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::focus("off")
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        column(
            cx,
            "root",
            Space::Md,
            [
                button(cx, "go", "Go").on_press(()),
                button(cx, "off", "Off").disabled(true).on_press(()),
            ],
        )
    }
}

#[test]
fn focusing_a_disabled_node_leaves_the_focus_without_a_word() {
    let mut ui = Harness::new(Disabled).size(320, 240);
    ui.click("go").unwrap();
    assert_eq!(ui.runtime().ui().focus, Some("go".into()));
    ui.assert_clean();
}

#[derive(Default)]
struct Hurried;

impl App for Hurried {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::batch([Task::focus("gone-already"), Task::focus("go")])
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        button(cx, "go", "Go").on_press(())
    }
}

#[test]
fn of_two_requests_before_a_frame_only_the_last_counts() {
    let mut ui = Harness::new(Hurried).size(320, 240);
    ui.send(());
    assert_eq!(ui.runtime().ui().focus, Some("go".into()));
    ui.assert_clean();
}
