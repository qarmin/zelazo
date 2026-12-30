//! A box a fraction of a pixel wider than its rounded rectangle wraps its text in the exact width; what stands over
//! the letters (links, a caret, a click) and rows measured before they are laid out follow the same lines.
use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, Size};
use zelazo_layout::Rect;
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, Span, rich_text, text_area, virtual_list};

const WORDS: &str = "The quick brown fox jumps over the lazy dog and sails with a few more words to the ";
const END: &str = "end";
const ROWS: usize = 6;

#[derive(Clone, Copy)]
enum Shown {
    Rich,
    Area,
    Rows,
}

struct Page {
    shown: Shown,
    width: f32,
    text: String,
}

#[derive(Clone, Debug)]
enum Msg {
    Edited(String),
    Followed,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Edited(text) = msg {
            self.text = text;
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let shown = match self.shown {
            Shown::Rich => rich_text(cx, "text", &[Span::plain(WORDS), Span::link(END, Msg::Followed)]),
            Shown::Area => text_area(cx, "area", "Note", self.text.clone())
                .build()
                .on_input(Msg::Edited),
            Shown::Rows => {
                let row = |row| Element::text(format!("row-{row}"), format!("{WORDS}{END}"));
                virtual_list(cx, "rows", "Rows", ROWS, 20.0)
                    .measure_rows()
                    .build_keyed(|row| row, row)
            }
        };
        let page = Element::container("page").child(shown).map_node(|mut node| {
            node.layout.direction = FlexDirection::Column;
            node.layout.size = Size {
                width: Dimension::Px(self.width),
                height: Dimension::Px(400.0),
            };
            node
        });
        Element::container("root").child(page)
    }
}

/// Widths that round down to fewer pixels, some of which take a line less than the rounded ones.
fn pages(shown: Shown) -> impl Iterator<Item = (f32, Harness<Page>)> {
    (150..260).map(move |whole| {
        let width = whole as f32 + 0.45;
        let page = Page {
            shown,
            width,
            text: format!("{WORDS}{END}"),
        };
        (width, Harness::new(page).size(300, 420))
    })
}

fn bottom(rect: Rect) -> f32 {
    rect.y + rect.height
}

#[test]
fn a_link_stands_over_its_letters() {
    for (width, mut ui) in pages(Shown::Rich) {
        let (text, link) = (ui.rect("text-text").unwrap(), ui.rect("text-link-0").unwrap());
        assert!(
            (bottom(link) - bottom(text)).abs() < 2.0,
            "{width}: {link:?} in {text:?}"
        );
    }
}

#[test]
fn a_caret_and_a_click_follow_the_painted_lines() {
    for (width, mut ui) in pages(Shown::Area) {
        ui.focus("area").unwrap();
        ui.press_key(Key::End, Modifiers::CTRL).unwrap();
        let (text, caret) = (ui.rect("area-text").unwrap(), ui.rect("area-caret").unwrap());
        assert!(
            (bottom(caret) - bottom(text)).abs() < 2.0,
            "{width}: {caret:?} in {text:?}"
        );
        ui.press_key(Key::Home, Modifiers::CTRL).unwrap();
        ui.click((caret.x, caret.y + caret.height / 2.0)).unwrap();
        assert_eq!(
            ui.rect("area-caret").unwrap(),
            caret,
            "{width}: a click where the caret was"
        );
    }
}

#[test]
fn rows_are_measured_as_wide_as_they_are_laid_out() {
    for (width, mut ui) in pages(Shown::Rows) {
        let (first, second) = (ui.rect("row-0").unwrap(), ui.rect("row-1").unwrap());
        assert!(
            (second.y - bottom(first)).abs() < 2.0,
            "{width}: {first:?} then {second:?}"
        );
    }
}
