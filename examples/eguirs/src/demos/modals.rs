use zelazo_app::{Element, Key, Space, ViewCx};
use zelazo_widgets::{DialogButton, ElementExt, button, column, dialog, dialog_buttons, label, muted, text_input};

const DEFAULT_NAME: &str = "Ferris";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    OpenUser,
    Name(String),
    Save,
    Cancel,
    OpenConfirm,
    Yes,
    No,
}

pub struct State {
    user_open: bool,
    confirm_open: bool,
    name: String,
    saved: Option<String>,
    answer: Option<bool>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            user_open: false,
            confirm_open: false,
            name: DEFAULT_NAME.to_owned(),
            saved: None,
            answer: None,
        }
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::OpenUser => self.user_open = true,
            Msg::Name(name) => self.name = name,
            Msg::Save => {
                self.saved = Some(self.name.clone());
                self.user_open = false;
            }
            Msg::Cancel => self.user_open = false,
            Msg::OpenConfirm => self.confirm_open = true,
            Msg::Yes | Msg::No => {
                self.answer = Some(msg == Msg::Yes);
                self.confirm_open = false;
            }
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let saved = self
            .saved
            .as_deref()
            .map_or_else(|| "Nobody saved yet".to_owned(), |name| format!("Saved user: {name}"));
        let answer = match self.answer {
            Some(true) => "You said yes",
            Some(false) => "You said no",
            None => "No answer yet",
        };
        column(
            cx,
            "modals",
            Space::Md,
            [
                button(cx, "md-open-user", "Open User Modal").on_press(Msg::OpenUser),
                muted("md-saved", saved),
                button(cx, "md-open-confirm", "Open a question").on_press(Msg::OpenConfirm),
                muted("md-answer", answer),
            ],
        )
    }

    /// The modal dialogs that are open, for the root of the window: they cover all of it, not only their tab.
    pub fn overlay(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let mut open = Vec::new();
        if self.user_open {
            open.push(
                dialog(
                    cx,
                    "md-user",
                    "User",
                    [
                        label("md-user-label", "Name"),
                        text_input(cx, "md-user-name", "Name", self.name.clone())
                            .build()
                            .on_input(Msg::Name),
                        dialog_buttons(
                            cx,
                            "md-user",
                            None,
                            [(DialogButton::Save, Msg::Save), (DialogButton::Cancel, Msg::Cancel)],
                        ),
                    ],
                )
                .on_key(|key, _| (key == Key::Escape).then_some(Msg::Cancel)),
            );
        }
        if self.confirm_open {
            open.push(dialog(
                cx,
                "md-confirm",
                "Are you sure?",
                [
                    label(
                        "md-confirm-text",
                        "This is a modal question: nothing below it can be used until you answer.",
                    ),
                    dialog_buttons(
                        cx,
                        "md-confirm",
                        None,
                        [(DialogButton::Yes, Msg::Yes), (DialogButton::No, Msg::No)],
                    ),
                ],
            ));
        }
        open
    }
}
