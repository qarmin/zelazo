//! What is brought into sight through more than one box that scrolls, and what moves no box.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, text_area};

struct Page {
    /// The row asked for, with the number of the request.
    asked: Option<usize>,
    note: String,
    inner_scrolls: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Ask(usize),
    Note(String),
}

fn boxed<Msg>(key: &str, width: f32, height: f32, overflow: Overflow) -> Element<Msg> {
    Element::container(key.to_owned()).layout(LayoutStyle {
        direction: FlexDirection::Column,
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        overflow_x: overflow,
        overflow_y: overflow,
        ..LayoutStyle::default()
    })
}

const ROW: f32 = 40.0;
const ROWS: usize = 20;
const INNER: f32 = ROW * ROWS as f32;

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Ask(row) => self.asked = Some(row),
            Msg::Note(note) => self.note = note,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        if let Some(row) = self.asked {
            cx.reveal_on_request(&format!("row-{row}"), row as u64);
        }
        let rows = (0..ROWS).map(|index| boxed(&format!("row-{index}"), 180.0, ROW, Overflow::Visible));
        let height = if self.inner_scrolls { 100.0 } else { INNER };
        let inner = boxed("inner", 200.0, height, Overflow::Scroll).with_children(rows);
        let note = text_area(cx, "note", "Note", &self.note).build().on_input(Msg::Note);
        boxed("outer", 240.0, 200.0, Overflow::Scroll)
            .child(boxed("space", 200.0, 300.0, Overflow::Visible))
            .child(inner)
            .child(note.width(200.0).height(150.0))
    }
}

fn page(inner_scrolls: bool) -> Harness<Page> {
    let lines: Vec<String> = (0..30).map(|line| format!("line {line}")).collect();
    Harness::new(Page {
        asked: None,
        note: lines.join("\n"),
        inner_scrolls,
    })
    .size(300, 220)
}

fn offset(h: &Harness<Page>, key: &str) -> f64 {
    h.runtime().ui().scroll.get(&key.into()).map_or(0.0, |offset| offset.y)
}

#[test]
fn a_node_asked_for_is_shown_by_the_nearest_box_that_has_something_to_scroll() {
    for (inner_scrolls, scroller) in [(false, "outer"), (true, "inner")] {
        let mut h = page(inner_scrolls);
        h.send(Msg::Ask(12));
        h.frame().unwrap();
        let (row, seen_in) = (h.rect("row-12").unwrap(), h.rect(scroller).unwrap());
        assert!(
            row.y >= seen_in.y && row.bottom() <= seen_in.bottom(),
            "{row:?} in {seen_in:?}"
        );
        assert_eq!(offset(&h, "outer") > 0.0, scroller == "outer");
    }
}

#[test]
fn selecting_all_of_a_text_in_a_page_that_scrolls_moves_neither() {
    let mut h = page(false);
    h.scroll("outer", 0.0, 10_000.0).unwrap();
    h.click("note").unwrap();
    h.press_key(Key::Home, Modifiers::CTRL).unwrap();
    h.frame().unwrap();
    let before = (offset(&h, "outer"), offset(&h, "note"));
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    h.frame().unwrap();
    assert_eq!((offset(&h, "outer"), offset(&h, "note")), before);
    let cursor = h.runtime().ui().text[&"note".into()];
    assert_eq!(cursor.caret.abs_diff(cursor.anchor), h.app().note.len());
    h.key(Key::Right).unwrap();
    h.frame().unwrap();
    assert!(offset(&h, "note") > before.1, "the next key shows the caret");
}
