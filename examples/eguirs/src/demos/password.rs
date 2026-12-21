use zelazo_app::{Element, Space, ViewCx};
use zelazo_widgets::{ElementExt, checkbox, column, label, muted, row_wrap, text_input};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Password(String),
    Show(bool),
}

#[derive(Default)]
pub struct State {
    password: String,
    shown: bool,
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Password(password) => self.password = password,
            Msg::Show(shown) => self.shown = shown,
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "password",
            Space::Sm,
            [
                muted(
                    "pw-note",
                    "Type a password below; the field hides it unless asked to show it.",
                ),
                row_wrap(
                    cx,
                    "pw-row",
                    Space::Sm,
                    [
                        label("pw-label", "Password:"),
                        text_input(cx, "pw-field", "Password", self.password.clone())
                            .masked(!self.shown)
                            .build()
                            .on_input(Msg::Password),
                    ],
                ),
                checkbox(cx, "pw-show", "Show the password", self.shown).on_toggle(Msg::Show),
            ],
        )
    }
}
