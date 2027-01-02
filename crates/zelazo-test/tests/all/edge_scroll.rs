//! A drag held at the edge of a scrolled box scrolls it: a row of a list, the selection of a text and of the editor; a
//! drag of anything else does not.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, NodeKey, Overflow, Size};
use zelazo_test::Harness;
use zelazo_text_core::Editor;
use zelazo_widgets::{
    EditorInput, ElementExt, ReorderInput, ReorderRow, ReorderState, Span, apply_input, code_editor, label,
    reorder_list, selectable_text, slider, text_area,
};

const ROW: f32 = 40.0;
const VIEW: f32 = 200.0;
const COUNT: usize = 30;

#[derive(Clone, Debug)]
enum Msg {
    Order(ReorderInput),
    Volume,
    Note(String),
    Code(EditorInput),
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Shown {
    #[default]
    Rows,
    Note,
    Code,
    Article,
}

struct Page {
    shown: Shown,
    rows: Vec<usize>,
    order: ReorderState,
    note: String,
    editor: Editor,
    reveal: u64,
}

fn boxed(key: &'static str) -> Element<Msg> {
    Element::container(key).layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(300.0),
            height: Dimension::Px(VIEW),
        },
        direction: FlexDirection::Column,
        overflow_y: Overflow::Scroll,
        ..LayoutStyle::default()
    })
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Order(input) => {
                if let Some(moved) = self.order.apply(input, self.rows.len()) {
                    moved.apply(&mut self.rows);
                }
            }
            Msg::Volume => {}
            Msg::Note(note) => self.note = note,
            Msg::Code(input) => {
                apply_input(&mut self.editor, input);
                self.reveal += 1;
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        match self.shown {
            Shown::Rows => {
                let rows = self.rows.iter().map(|row| ReorderRow {
                    id: row.to_string(),
                    name: format!("Row {row}"),
                    content: label(&format!("text-{row}"), format!("Row {row}")),
                });
                boxed("view")
                    .child(slider("volume", "Volume", 50.0, 0.0..=100.0).on_change(|_| Msg::Volume))
                    .child(reorder_list(cx, "rows", "Rows", ROW, rows, &self.order, Msg::Order))
            }
            Shown::Note => text_area(cx, "note", "Note", self.note.clone())
                .build()
                .map_node(|mut node| {
                    node.layout.size = Size {
                        width: Dimension::Px(300.0),
                        height: Dimension::Px(VIEW),
                    };
                    node
                })
                .on_input(Msg::Note),
            Shown::Article => boxed("view").child(selectable_text(cx, "article", &[Span::plain(self.note.clone())])),
            Shown::Code => Element::container("page").child(
                code_editor(cx, "code", "Code", &self.editor)
                    .height(VIEW)
                    .reveal_caret(self.reveal)
                    .build(Msg::Code),
            ),
        }
    }
}

fn page(shown: Shown) -> Harness<Page> {
    let lines: Vec<String> = (0..200).map(|line| format!("line {line}")).collect();
    let text = lines.join("\n");
    let mut h = Harness::new(Page {
        shown,
        rows: (0..COUNT).collect(),
        order: ReorderState::default(),
        note: text.clone(),
        editor: Editor::new(&text),
        reveal: 0,
    })
    .size(320, 260);
    h.settle();
    h
}

fn scrolled(h: &Harness<Page>, key: &'static str) -> f64 {
    let scroll = &h.runtime().ui().scroll;
    scroll.get(&NodeKey::from(key)).map_or(0.0, |at| at.y)
}

#[test]
fn a_row_held_at_the_edge_is_carried_to_the_end_of_the_list() {
    let mut h = page(Shown::Rows);
    let grip = h.rect("rows-grip-1").unwrap();
    let (x, y) = (grip.x + 8.0, grip.y + 12.0);
    h.press_down((x, y)).unwrap();
    h.drag_to(x, VIEW / 2.0).unwrap();
    h.advance(500);
    assert_eq!(scrolled(&h, "view"), 0.0, "the middle of the box rests");

    h.drag_to(x, VIEW - 4.0).unwrap();
    h.advance(1000);
    let after = scrolled(&h, "view");
    assert!((150.0..=220.0).contains(&after), "about 200 pixels a second: {after}");
    let row = h.rect("rows-row-1").unwrap();
    assert!(
        row.y < VIEW && row.bottom() > VIEW - 60.0,
        "still by the pointer: {row:?}"
    );

    h.drag_to(x, VIEW + 90.0).unwrap();
    h.advance(3000);
    h.frame().unwrap();
    assert_eq!(h.next_animation_ms(), None, "nothing goes on at the end");
    h.release((x, VIEW + 90.0)).unwrap();
    assert_eq!(h.app().rows.last(), Some(&1));
    h.assert_clean();
}

#[test]
fn the_scrolling_stops_with_the_drag_and_when_the_pointer_comes_back() {
    let mut h = page(Shown::Rows);
    let grip = h.rect("rows-grip-0").unwrap();
    let x = grip.x + 8.0;
    h.press_down((x, grip.y + 12.0)).unwrap();
    h.drag_to(x, VIEW + 20.0).unwrap();
    h.advance(200);
    h.drag_to(x, VIEW / 2.0).unwrap();
    let rests = scrolled(&h, "view");
    assert!(rests > 0.0);
    h.advance(500);
    assert_eq!(scrolled(&h, "view"), rests);
    h.drag_to(x, VIEW + 20.0).unwrap();
    h.release((x, VIEW + 20.0)).unwrap();
    h.advance(500);
    assert_eq!(scrolled(&h, "view"), rests);
}

#[test]
fn the_wheel_during_a_drag_moves_the_row_along_the_list() {
    let mut h = page(Shown::Rows);
    let grip = h.rect("rows-grip-0").unwrap();
    let (x, y) = (grip.x + 8.0, VIEW / 2.0);
    h.press_down((x, grip.y + 12.0)).unwrap();
    h.drag_to(x, y).unwrap();
    h.scroll_at(x, y, 0.0, 400.0).unwrap();
    h.release((x, y)).unwrap();
    let place = h.app().rows.iter().position(|row| *row == 0).unwrap();
    assert!(
        (11..=13).contains(&place),
        "ten rows further than the pointer went: {place}"
    );
}

#[test]
fn a_slider_dragged_past_the_edge_scrolls_nothing() {
    let mut h = page(Shown::Rows);
    let track = h.rect("volume").unwrap();
    h.press_down((track.x + 50.0, track.y + 5.0)).unwrap();
    h.drag_to(track.x + 90.0, VIEW + 50.0).unwrap();
    h.advance(500);
    assert_eq!(scrolled(&h, "view"), 0.0);
}

#[test]
fn a_text_selected_past_the_edge_goes_on_at_the_speed_of_the_edge() {
    for (shown, key) in [(Shown::Note, "note"), (Shown::Code, "code"), (Shown::Article, "view")] {
        let mut h = page(shown);
        h.press_down((60.0, 50.0)).unwrap();
        h.drag_to(60.0, VIEW + 6.0).unwrap();
        h.advance(1000);
        let after = scrolled(&h, key);
        assert!(
            (250.0..=400.0).contains(&after),
            "{key}: about 300 pixels a second, not {after}"
        );
        h.drag_to(60.0, VIEW / 2.0).unwrap();
        h.release((60.0, VIEW / 2.0)).unwrap();
        h.assert_clean();
    }
}
