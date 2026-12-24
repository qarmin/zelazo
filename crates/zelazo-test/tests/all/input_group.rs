//! A text field with a unit, a clear button and a limit of characters, its text at either side.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Shown, TextAlign, WritingDirection};
use zelazo_scene::{Op, Part};
use zelazo_test::{Harness, Selector};
use zelazo_theme::Color;
use zelazo_widgets::{ElementExt, column, input_group, row, text_area, text_input};

const MAX: u32 = 8;
/// Of the stock field, on each side of its text.
const PADDING: f32 = 12.0;

#[derive(Clone, Debug)]
enum Msg {
    Typed(String),
    Note(String),
    Clear,
}

#[derive(Default)]
struct Form {
    price: String,
    note: String,
    align: TextAlign,
    direction: WritingDirection,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Typed(text) => self.price = text,
            Msg::Note(text) => self.note = text,
            Msg::Clear => self.price.clear(),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.directed(self.direction, |cx| {
            let field = text_input(cx, "price", "Price", self.price.clone())
                .placeholder("none")
                .width_chars(16)
                .max_chars(MAX)
                .align(self.align)
                .build()
                .on_input(Msg::Typed);
            column(
                cx,
                "root",
                Space::Md,
                [
                    row(
                        cx,
                        "row",
                        Space::Md,
                        [input_group(cx, field)
                            .prefix("$")
                            .suffix("a month")
                            .clear_button("Clear the price", Msg::Clear)
                            .build()],
                    ),
                    text_area(cx, "note", "Note", self.note.clone())
                        .max_chars(MAX)
                        .build()
                        .on_input(Msg::Note),
                ],
            )
        })
    }
}

fn harness(form: Form) -> Harness<Form> {
    Harness::new(form).size(500, 240)
}

fn aligned(align: TextAlign, price: &str) -> Harness<Form> {
    harness(Form {
        align,
        price: price.to_owned(),
        ..Form::default()
    })
}

fn centre(h: &mut Harness<Form>, key: &str) -> Selector {
    let rect = h.rect(key).expect("the node");
    Selector::Point(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

#[test]
fn typing_and_pasting_stop_at_the_limit_of_characters_as_a_user_counts_them() {
    let mut h = harness(Form::default());
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
    h.type_text("price", family).unwrap();
    h.type_text("price", "1234567890").unwrap();
    assert_eq!(h.app().price, format!("{family}1234567"));
    h.key(Key::Char('9')).unwrap();
    assert_eq!(h.app().price, format!("{family}1234567"), "the field is full");
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    h.type_text("price", "abcdefghij").unwrap();
    assert_eq!(h.app().price, "abcdefgh", "what is selected makes room");
    h.type_text("note", "one\ntwo\nthree").unwrap();
    assert_eq!(h.app().note, "one\ntwo\n");
    h.assert_clean();
}

#[test]
fn a_longer_value_of_the_application_is_shown_whole_and_only_gets_shorter() {
    let mut h = aligned(TextAlign::Start, "123456789012");
    assert_eq!(h.text("price-text").as_deref(), Some("123456789012"));
    h.type_text("price", "x").unwrap();
    assert_eq!(h.app().price, "123456789012");
    h.key(Key::Backspace).unwrap();
    assert_eq!(h.app().price, "12345678901");
}

#[test]
fn a_press_on_the_unit_goes_to_the_field_and_the_cross_leaves_the_focus_there() {
    let mut h = harness(Form::default());
    let unit = centre(&mut h, "price-suffix");
    h.click(unit).unwrap();
    assert_eq!(h.runtime().ui().focus, Some("price".into()));
    h.type_text("price", "12").unwrap();
    let cross = centre(&mut h, "price-clear");
    h.click(cross).unwrap();
    assert_eq!(h.app().price, "");
    assert_eq!(h.runtime().ui().focus, Some("price".into()));
    h.key(Key::Char('7')).unwrap();
    assert_eq!(h.app().price, "7");
    h.assert_clean();
}

#[test]
fn the_box_is_as_wide_whatever_is_typed_and_all_its_parts_stay_in_it() {
    let mut h = harness(Form::default());
    let empty = h.rect("price-group").unwrap();
    h.type_text("price", "WWWWWWWW").unwrap();
    let full = h.rect("price-group").unwrap();
    assert_eq!(empty, full);
    let keys = ["price-prefix", "price", "price-suffix", "price-clear"];
    let mut last = full.x;
    for key in keys {
        let part = h.rect(key).unwrap();
        assert!(
            part.x >= last && part.right() <= full.right(),
            "{key}: {part:?} in {full:?}"
        );
        last = part.right();
    }
}

#[test]
fn in_a_right_to_left_area_the_prefix_stands_at_the_right() {
    let mut h = harness(Form {
        direction: WritingDirection::Rtl,
        ..Form::default()
    });
    let (prefix, field, suffix) = (
        h.rect("price-prefix").unwrap(),
        h.rect("price").unwrap(),
        h.rect("price-suffix").unwrap(),
    );
    assert!(
        suffix.x < field.x && field.x < prefix.x,
        "{suffix:?} {field:?} {prefix:?}"
    );
}

#[test]
fn the_caret_and_a_click_follow_text_that_stands_at_the_right_or_in_the_middle() {
    for (align, share) in [(TextAlign::Center, 0.5), (TextAlign::End, 1.0)] {
        let mut h = aligned(align, "");
        h.focus("price").unwrap();
        let (field, caret) = (h.rect("price").unwrap(), h.rect("price-caret").unwrap());
        let placeholder = h.rect("price-text").unwrap();
        assert!(
            (caret.x - placeholder.x).abs() <= 1.0,
            "{align:?}: {caret:?} {placeholder:?}"
        );
        h.type_text("price", "1234").unwrap();
        let (text, caret) = (h.rect("price-text").unwrap(), h.rect("price-caret").unwrap());
        assert!((caret.x - text.right()).abs() <= 1.0, "{align:?}: {caret:?} {text:?}");
        let expected = field.x + PADDING + (field.width - 2.0 * PADDING - text.width) * share;
        assert!((text.x - expected).abs() <= 1.0, "{align:?}: {text:?} in {field:?}");
        h.click(Selector::Point(text.x + text.width / 2.0, text.y + 5.0))
            .unwrap();
        h.key(Key::Char('-')).unwrap();
        assert_eq!(h.app().price, "12-34", "{align:?}");
        h.assert_clean();
    }
}

#[test]
fn text_longer_than_a_field_aligned_to_the_right_scrolls_with_its_caret() {
    let mut h = aligned(TextAlign::End, &"1234567890".repeat(6));
    h.focus("price").unwrap();
    let (field, caret) = (h.rect("price").unwrap(), h.rect("price-caret").unwrap());
    assert!(
        caret.x >= field.x && caret.right() <= field.right() + 1.0,
        "{caret:?} in {field:?}"
    );
    h.key(Key::Home).unwrap();
    let caret = h.rect("price-caret").unwrap();
    let text = h.rect("price-text").unwrap();
    assert_eq!(caret.x, text.x, "at the start of the text");
    assert!(text.x > field.x, "scrolled back: {text:?} in {field:?}");
}

/// The colors the border and the focus ring of a node are drawn in.
fn outline<A: App>(h: &mut Harness<A>, key: &str) -> (Option<Color>, Option<Color>) {
    let (list, _) = h.display_list().expect("a frame");
    let color = |part: Part| {
        list.commands.iter().find_map(|command| match &command.op {
            Op::Stroke { color, .. } if command.key.as_str() == key && command.part == part => Some(*color),
            _ => None,
        })
    };
    (color(Part::Border), color(Part::Focus))
}

/// The price group at rest and in every state it can be posed in.
struct Posed;

impl App for Posed {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let group = |key: &str| {
            input_group(cx, text_input(cx, key, "Price", "12").build().on_input(|_| ()))
                .suffix("zl")
                .build()
        };
        column(
            cx,
            "root",
            Space::Md,
            [
                group("rest"),
                group("hovered").shown_as(Shown::Hovered),
                group("focused").shown_as(Shown::Focused),
            ],
        )
    }
}

#[test]
fn a_posed_group_looks_as_it_does_under_the_pointer_and_with_the_focus() {
    let mut h = Harness::new(Posed).size(400, 300);
    let [rest, hovered, focused] = ["rest-group", "hovered-group", "focused-group"].map(|key| outline(&mut h, key));
    h.hover("rest").unwrap();
    assert_ne!(rest, hovered);
    assert_eq!(outline(&mut h, "rest-group"), hovered);
    h.hover("root").unwrap();
    h.key(Key::Tab).unwrap();
    assert!(focused.1.is_some());
    assert_eq!(outline(&mut h, "rest-group"), focused);
    h.assert_clean();
}

#[test]
fn the_box_shows_the_pointer_and_the_focus_of_its_field() {
    let mut h = harness(Form {
        price: "12".to_owned(),
        ..Form::default()
    });
    let rest = outline(&mut h, "price-group");
    h.hover("price").unwrap();
    let hovered = outline(&mut h, "price-group");
    assert_ne!(rest.0, hovered.0);
    let unit = centre(&mut h, "price-suffix");
    h.hover(unit).unwrap();
    assert_eq!(
        outline(&mut h, "price-group"),
        hovered,
        "a press there goes to the field too"
    );
    h.hover("note").unwrap();
    assert_eq!(outline(&mut h, "price-group"), rest);
    h.key(Key::Tab).unwrap();
    assert!(
        outline(&mut h, "price-group").1.is_some(),
        "the ring runs round the box"
    );
    assert_eq!(outline(&mut h, "price"), (None, None));
    h.key(Key::Tab).unwrap();
    assert_eq!(outline(&mut h, "price-group").1, None);
    h.assert_clean();
}
