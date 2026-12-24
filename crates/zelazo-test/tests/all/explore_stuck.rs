//! The explorer names the controls whose messages an application forgets to store.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::{Explore, Harness, Rule};
use zelazo_widgets::{ElementExt as _, checkbox, column, radio, slider, switch, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Name(String),
    Amount(String),
    Volume(f64),
    Wifi(bool),
    Agreed(bool),
    Fast(bool),
}

/// Stores what it is told, or forgets all of it; the amount takes digits only either way.
struct Form {
    forgets: bool,
    name: String,
    amount: String,
    volume: f64,
    wifi: bool,
    agreed: bool,
    fast: bool,
}

impl Form {
    fn new(forgets: bool) -> Self {
        Self {
            forgets,
            name: "Ann".to_owned(),
            amount: "7".to_owned(),
            volume: 40.0,
            wifi: false,
            agreed: true,
            fast: false,
        }
    }
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if self.forgets {
            return Task::none();
        }
        match msg {
            Msg::Name(name) => self.name = name,
            Msg::Amount(amount) if amount.chars().all(|c| c.is_ascii_digit()) => self.amount = amount,
            Msg::Amount(_) => {}
            Msg::Volume(volume) => self.volume = volume,
            Msg::Wifi(on) => self.wifi = on,
            Msg::Agreed(on) => self.agreed = on,
            Msg::Fast(fast) => self.fast = fast,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "form",
            Space::Md,
            [
                text_input(cx, "name", "Name", self.name.clone())
                    .build()
                    .on_input(Msg::Name),
                text_input(cx, "amount", "Amount", self.amount.clone())
                    .build()
                    .on_input(Msg::Amount),
                slider("volume", "Volume", self.volume, 0.0..=100.0).on_change(Msg::Volume),
                switch(cx, "wifi", "Wi-Fi", self.wifi).on_toggle(Msg::Wifi),
                checkbox(cx, "agreed", "Agreed", self.agreed).on_toggle(Msg::Agreed),
                radio(cx, "slow", "Slow", !self.fast).on_select(Msg::Fast(false)),
                radio(cx, "fast", "Fast", self.fast).on_select(Msg::Fast(true)),
            ],
        )
    }
}

fn stuck(form: Form) -> Vec<String> {
    let mut h = Harness::new(form).size(400, 500);
    let report = h
        .explore(&Explore::new(1).steps(300).blind_percent(0))
        .expect("explored");
    assert!(report.passed(), "{}", report.summary());
    report
        .warnings()
        .filter(|warning| warning.rule == Rule::StuckValue)
        .filter_map(|warning| warning.node.as_ref().map(|key| key.as_str().to_owned()))
        .collect()
}

#[test]
fn a_control_whose_new_value_the_application_forgets_is_a_warning() {
    // "slow" is chosen from the start: pressing it again has nothing to change.
    assert_eq!(
        stuck(Form::new(true)),
        ["agreed", "amount", "fast", "name", "volume", "wifi"]
    );
}

#[test]
fn a_form_that_stores_what_it_is_told_has_no_stuck_control() {
    assert_eq!(stuck(Form::new(false)), [""; 0]);
}
