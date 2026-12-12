//! An on-screen keyboard in `Layer::Keyboard`: above a dialog, typing into the dialog's field without closing it,
//! and a page that pans up so the focused field clears the keyboard.
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, Justify, Layer, LayoutStyle, Position, Size};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, column, dialog, text_input};

const KEYBOARD: f32 = 200.0;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Top(String),
    Bottom(String),
    Note(String),
    Letter(char),
    Open,
    Close,
}

#[derive(Default)]
struct Device {
    top: String,
    bottom: String,
    note: String,
    dialog: bool,
}

impl App for Device {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Top(text) => self.top = text,
            Msg::Bottom(text) => self.bottom = text,
            Msg::Note(text) => self.note = text,
            Msg::Letter(letter) => return Task::type_text(letter.to_string()),
            Msg::Open => self.dialog = true,
            Msg::Close => self.dialog = false,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let page = Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                justify: Justify::SpaceBetween,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Percent(100.0),
                },
                ..LayoutStyle::default()
            })
            .pans_for_keyboard(cx)
            .with_children([
                text_input(cx, "top", "Top", &self.top).build().on_input(Msg::Top),
                button(cx, "open", "Open").on_press(Msg::Open),
                text_input(cx, "bottom", "Bottom", &self.bottom)
                    .build()
                    .on_input(Msg::Bottom),
            ]);
        let dialog = self.dialog.then(|| {
            dialog(
                cx,
                "notes",
                "Notes",
                [text_input(cx, "note", "Note", &self.note).build().on_input(Msg::Note)],
            )
            .on_press_outside(Msg::Close)
        });
        let keyboard = cx.focused().filter(|focused| focused.takes_text).map(|_| {
            column(
                cx,
                "keyboard",
                Space::Sm,
                [button(cx, "key_a", "a").on_press(Msg::Letter('a')).keeps_focus()],
            )
            .layer(Layer::Keyboard)
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: None,
                    right: Some(0.0),
                    bottom: Some(0.0),
                    left: Some(0.0),
                },
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(KEYBOARD),
                },
                ..LayoutStyle::default()
            })
        });
        Element::container("root")
            .child(page)
            .with_children(dialog)
            .with_children(keyboard)
    }
}

fn harness() -> Harness<Device> {
    Harness::new(Device::default()).size(320, 480)
}

#[test]
fn the_page_pans_up_until_the_focused_field_clears_the_keyboard_and_back_when_it_goes() {
    let mut ui = harness();
    let before = ui.rect("bottom").unwrap();
    assert!(before.bottom() > 480.0 - KEYBOARD, "{before:?}");
    ui.click("bottom").unwrap();
    let keyboard = ui.rect("keyboard").unwrap();
    let panned = ui.rect("bottom").unwrap();
    assert!(
        panned.bottom() <= keyboard.y && panned.bottom() > keyboard.y - 16.0,
        "{panned:?} above {keyboard:?}"
    );
    ui.click("key_a").unwrap();
    assert_eq!(ui.app().bottom, "a", "the panned field is pressed where it is drawn");

    ui.click("top").unwrap();
    assert_eq!(
        ui.rect("top").unwrap().y,
        0.0,
        "a field above the keyboard needs no pan"
    );
    ui.click("open").unwrap();
    ui.resolve("keyboard").unwrap_err();
    assert_eq!(ui.rect("bottom").unwrap(), before, "no keyboard, no pan");
    ui.assert_clean();
}

#[test]
fn the_keyboard_types_into_a_dialog_above_which_it_lies_without_closing_it() {
    let mut ui = harness();
    ui.click("open").unwrap();
    ui.click("note").unwrap();
    ui.click("key_a").unwrap();
    ui.click("key_a").unwrap();
    assert_eq!(ui.app().note, "aa");
    assert!(ui.app().dialog, "a press on the keyboard is not outside the dialog");
    let keyboard = ui.rect("keyboard").unwrap();
    ui.click(zelazo_test::Selector::Point(
        keyboard.x + keyboard.width - 4.0,
        keyboard.bottom() - 4.0,
    ))
    .unwrap();
    assert!(ui.app().dialog, "nor is a press on its background");
    ui.assert_clean();
}
