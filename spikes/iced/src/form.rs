use iced::widget::{button, checkbox, column, text, text_input};
use iced::{Element, Length};

#[derive(Default)]
pub struct Form {
    pub name: String,
    pub agreed: bool,
    pub submitted: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FormMsg {
    Name(String),
    Agree(bool),
    Submit,
}

impl Form {
    pub fn update(&mut self, m: FormMsg) {
        match m {
            FormMsg::Name(n) => self.name = n,
            FormMsg::Agree(a) => self.agreed = a,
            FormMsg::Submit if self.agreed => self.submitted = Some(format!("Hello, {}!", self.name)),
            FormMsg::Submit => self.submitted = Some("Please agree first".into()),
        }
    }

    pub fn view(&self) -> Element<'_, FormMsg> {
        column![
            text("Registration"),
            text_input("Your name", &self.name).id("name").on_input(FormMsg::Name),
            checkbox(self.agreed).label("I agree").on_toggle(FormMsg::Agree),
            button("Submit").on_press(FormMsg::Submit),
            text(self.submitted.clone().unwrap_or_default()),
        ]
        .spacing(10)
        .padding(20)
        .width(Length::Fixed(400.0))
        .into()
    }
}
