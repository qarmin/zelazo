//! A password field through the harness: dots on screen, the text in the application, a click between two dots.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Edges, Style};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{ElementExt, FieldLook, text_input};

#[derive(Default)]
struct Login {
    password: String,
}

impl App for Login {
    type Msg = String;

    fn update(&mut self, password: String) -> Task<String> {
        self.password = password;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        let look = FieldLook {
            style: Style {
                fill: Some("#202020".into()),
                ..Style::default()
            },
            typography: "type.heading".into(),
            padding: Edges::symmetric(4.0, 20.0),
            height: 40.0,
            ..FieldLook::default()
        };
        Element::container("root").child(
            text_input(cx, "password", "Password", self.password.clone())
                .masked(true)
                .look(look)
                .build()
                .on_input(|text| text),
        )
    }
}

#[test]
fn a_masked_field_takes_text_shows_dots_and_puts_the_caret_between_the_dots_that_are_clicked() {
    let mut h = Harness::new(Login::default()).size(300, 80);
    h.type_text("password", "żółw1").unwrap();
    assert_eq!(h.app().password, "żółw1");
    assert_eq!(
        h.text("password-text").as_deref(),
        Some("\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}")
    );
    assert_eq!(
        h.text("password").as_deref(),
        Some("żółw1"),
        "the field itself answers with its value"
    );
    assert_eq!(
        h.text("root").as_deref(),
        Some("\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}"),
        "a node without a value answers with the first text under it"
    );
    let (text, caret) = (h.rect("password-text").unwrap(), h.rect("password-caret").unwrap());
    assert_eq!(caret.x, text.right(), "the caret stands after the last dot");
    assert_eq!(
        (caret.y, caret.height),
        (4.0, 32.0),
        "as high as the padding leaves of the box"
    );
    // Between the second and the third dot: two characters of two bytes each come before the caret.
    let dot = text.width / 5.0;
    h.click(Selector::Point(text.x + 2.0 * dot + 1.0, text.y + 5.0))
        .unwrap();
    h.type_text("password", "X").unwrap();
    assert_eq!(h.app().password, "żóXłw1");
    h.assert_clean();
}
