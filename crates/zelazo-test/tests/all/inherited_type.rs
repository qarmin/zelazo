//! A text that names no typography is drawn in the one of the nearest node above that does, and takes the room of it.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Style, Token, tokens::typography};
use zelazo_test::Harness;
use zelazo_widgets::{button, column};

const WORDS: &str = "Several words of one line";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Card(Option<&'static str>),
    Row(bool),
}

#[derive(Default)]
struct Window {
    card: Option<&'static str>,
    extra_row: bool,
}

fn typed(name: &'static str) -> Style {
    Style {
        typography: Some(Token::new(name)),
        ..Style::default()
    }
}

impl App for Window {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Card(card) => self.card = card,
            Msg::Row(shown) => self.extra_row = shown,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut inside = Element::container("inside").child(Element::text("deep", WORDS));
        if self.extra_row {
            inside = inside.child(Element::text("extra", WORDS));
        }
        let own = Element::container("own-line").child(Element::text("own", WORDS).style(typed(typography::TITLE)));
        let card = column(cx, "card", zelazo_app::Space::Md, [inside, own])
            .style(self.card.map_or_else(Style::default, typed));
        column(
            cx,
            "root",
            zelazo_app::Space::Md,
            [
                Element::container("line").child(card),
                Element::container("caption-line")
                    .child(Element::text("caption", WORDS).style(typed(typography::CAPTION))),
                Element::container("body-line").child(Element::text("body", WORDS)),
                button(cx, "button", "Button").on_press(Msg::Row(true)),
            ],
        )
    }
}

fn room(h: &mut Harness<Window>, key: &str) -> (f32, f32) {
    let rect = h.rect(key).unwrap_or_default();
    (rect.width, rect.height)
}

#[test]
fn a_text_takes_the_room_of_the_typography_it_is_drawn_in() {
    let mut h = Harness::new(Window::default()).size(900, 300);
    let (caption, body) = (room(&mut h, "caption"), room(&mut h, "body"));
    let own = room(&mut h, "own");
    assert!(caption.0 < body.0 && caption.1 < body.1, "{caption:?} {body:?}");
    assert_eq!(room(&mut h, "deep"), body);
    h.send(Msg::Card(Some(typography::CAPTION)));
    assert_eq!(
        room(&mut h, "deep"),
        caption,
        "the text itself did not change, only what is above it"
    );
    assert_eq!(room(&mut h, "own"), own);
    h.send(Msg::Row(true));
    assert_eq!(room(&mut h, "extra"), caption, "a text that came later");
    h.send(Msg::Card(None));
    assert_eq!((room(&mut h, "deep"), room(&mut h, "extra")), (body, body));
    h.assert_clean();
}
