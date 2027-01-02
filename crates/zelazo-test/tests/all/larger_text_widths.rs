//! What is at most so wide, for the length of its lines, is wider with the user's larger text, but not than the window.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_theme::TextScale;
use zelazo_widgets::{DIALOG_WIDTH, DropdownInput, DropdownState, column, dialog, dropdown, label, status_page};

const OPTIONS: [&str; 2] = [
    "Short",
    "An option that says so much about itself that no list of options is ever wide enough to show all of it, whatever the \
     size of the letters that the user asked the system for",
];
const LIST: &str = "size-list";

struct Page {
    size: DropdownState,
    asks: bool,
}

#[derive(Clone, Debug)]
enum Msg {
    Size(DropdownInput),
    Ask,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Size(input) => drop(self.size.apply(input, &OPTIONS)),
            Msg::Ask => self.asks = true,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let long = OPTIONS.join(" ");
        let question = self
            .asks
            .then(|| dialog(cx, "ask", "Sure?", [label("ask-text", "It is gone then.")]));
        column(
            cx,
            "page",
            Space::Md,
            [
                dropdown(cx, "size", "Size", &OPTIONS, &self.size, 200.0, Msg::Size),
                status_page(cx, "empty", None, "Nothing here", long),
            ],
        )
        .with_children(question)
    }
}

fn page(scale: f32, width: u32) -> Harness<Page> {
    let mut h = Harness::new(Page {
        size: DropdownState::default(),
        asks: false,
    })
    .size(width, 900);
    h.set_text_scale(TextScale::new(scale).expect("a scale"));
    h
}

/// How wide the list of options, the text of an empty page and a dialog are.
fn widths(scale: f32, window: u32) -> [f32; 3] {
    let mut h = page(scale, window);
    h.click("size-trigger").expect("a click");
    let list = h.rect(LIST).expect("the list").width;
    let mut h = page(scale, window);
    let text = h.rect("empty-text").expect("the text").width;
    h.send(Msg::Ask);
    let card = h.rect("ask").expect("the dialog").width;
    h.assert_clean();
    [list, text, card]
}

#[test]
fn lines_hold_as_many_letters_in_any_size_of_text() {
    let [list, text, card] = widths(1.0, 1900);
    assert_eq!(card, DIALOG_WIDTH);
    let [list_of_large, text_of_large, card_of_large] = widths(2.0, 1900);
    assert_eq!([list_of_large, card_of_large], [2.0 * list, 2.0 * card]);
    // The text is as wide as its longest line, which ends with a word.
    assert!((text_of_large - 2.0 * text).abs() < 4.0, "{text_of_large} and {text}");
    let [list_of_small, _, card_of_small] = widths(0.8, 1900);
    assert_eq!(
        [list_of_small, card_of_small],
        [list, card],
        "smaller text takes no room away"
    );
}

#[test]
fn nothing_is_wider_than_the_window() {
    for (scale, window) in [(1.0, 360), (2.0, 600)] {
        let all = widths(scale, window);
        assert!(all.iter().all(|width| *width <= window as f32), "{all:?} in {window}");
    }
}
