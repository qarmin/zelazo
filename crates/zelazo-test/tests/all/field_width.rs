//! The width of a text field: in a row it is the same empty and typed into, in a column it stretches.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, column, row, text_input};

const CHARS: u32 = 12;

#[derive(Default)]
struct Fields {
    typed: String,
}

impl App for Fields {
    type Msg = String;

    fn update(&mut self, typed: String) -> Task<String> {
        self.typed = typed;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        let field = |key: &str, chars: Option<u32>| {
            let field = text_input(cx, key, key, self.typed.clone());
            let field = match chars {
                Some(chars) => field.width_chars(chars),
                None => field,
            };
            field.build().on_input(|text| text)
        };
        column(
            cx,
            "root",
            Space::Md,
            [
                row(
                    cx,
                    "row",
                    Space::Md,
                    [field("default", None), field("narrow", Some(CHARS))],
                ),
                column(cx, "col", Space::Md, [field("stretched", None)]),
            ],
        )
    }
}

fn width(h: &mut Harness<Fields>, key: &str) -> f32 {
    h.rect(key).expect("the field is on screen").width
}

#[test]
fn a_field_in_a_row_is_as_wide_empty_as_with_a_few_letters_and_a_column_stretches_it() {
    let mut h = Harness::new(Fields::default()).size(900, 200);
    let (default, narrow) = (width(&mut h, "default"), width(&mut h, "narrow"));
    assert!(
        narrow < default,
        "12 characters ({narrow}) are narrower than 20 ({default})"
    );
    assert!(default > 120.0, "an empty field is not a sliver: {default}");
    h.type_text("default", "abc").unwrap();
    assert_eq!(width(&mut h, "default"), default);
    assert_eq!(width(&mut h, "narrow"), narrow);
    assert!(width(&mut h, "stretched") > 800.0, "the column stretches it");
}
