//! Presses on the parts of popups that hear nothing: they are inside of their popup and outside of the one opened from it.

use zelazo_app::{App, Element, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Anchor, Layer, tokens::color};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{column, label};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Outer,
    Inner,
}

#[derive(Default)]
struct Page {
    left: Vec<Msg>,
}

/// An opener with a card in the popup layer, the opener hearing the presses outside of both.
fn opener(cx: &ViewCx, key: &str, inside: Option<Element<Msg>>, left: Msg) -> Element<Msg> {
    let text = |name: &str| label(&format!("{key}-{name}"), "Some text of the card");
    let card = column(cx, &format!("{key}-card"), Space::Md, [text("first"), text("last")])
        .with_children(inside)
        .style(zelazo_ir::Style {
            fill: Some(color::SURFACE.into()),
            ..zelazo_ir::Style::default()
        })
        .layer(Layer::Popup)
        .anchored(Anchor::default());
    column(cx, key, Space::Md, [text("opener")])
        .child(card)
        .on_press_outside(left)
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.left.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let inner = opener(cx, "inner", None, Msg::Inner);
        column(cx, "page", Space::Md, [opener(cx, "outer", Some(inner), Msg::Outer)])
    }
}

#[test]
fn a_press_on_a_label_of_a_popup_is_inside_of_it_and_of_what_opened_it() {
    let presses = [
        ("inner-last", vec![]),
        ("outer-first", vec![Msg::Inner]),
        ("page", vec![Msg::Outer, Msg::Inner]),
    ];
    for (on, left) in presses {
        for secondary in [false, true] {
            let mut h = Harness::new(Page::default()).size(400, 300);
            let rect = h.rect(on).unwrap();
            let at = if on == "page" {
                Selector::Point(395.0, 295.0)
            } else {
                Selector::Point(rect.x + 3.0, rect.y + 3.0)
            };
            if secondary {
                h.context_click(at).unwrap();
            } else {
                h.click_with(at, Modifiers::NONE).unwrap();
            }
            assert_eq!(h.app().left, left, "on {on}, by the right button: {secondary}");
        }
    }
}
