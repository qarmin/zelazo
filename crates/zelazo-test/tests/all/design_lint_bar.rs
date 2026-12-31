//! Text that a scroll bar covers for good.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, Justify, LayoutStyle, Overflow, Size, Style, TextOverflow};
use zelazo_test::{DesignLint, DesignRules, Harness};

const ROWS: usize = 20;
const ROW: f32 = 24.0;
const ROOM_FOR_THE_BAR: f32 = 12.0;

struct List {
    rows: usize,
    padding: f32,
    sideways: bool,
}

impl App for List {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    /// A list whose rows end in a number.
    fn view(&self, _: &ViewCx) -> Element<()> {
        let rows = (0..self.rows).map(|row| {
            let text = |part: &str, text: String| {
                let clip = Style::default().text_overflow(TextOverflow::Clip);
                Element::text(format!("row-{row}-{part}"), text).style(clip)
            };
            Element::container(format!("row-{row}"))
                .layout(LayoutStyle {
                    justify: Justify::SpaceBetween,
                    padding: Edges {
                        right: self.padding,
                        ..Edges::all(0.0)
                    },
                    size: Size {
                        width: if self.sideways {
                            Dimension::Px(400.0)
                        } else {
                            Dimension::Auto
                        },
                        height: Dimension::Px(ROW),
                    },
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .child(text(
                    "name",
                    if self.sideways {
                        "word ".repeat(20)
                    } else {
                        format!("Row {row}")
                    },
                ))
                .child(text("number", format!("{}", 1000 + row)))
        });
        Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                overflow_x: if self.sideways {
                    Overflow::Scroll
                } else {
                    Overflow::Visible
                },
                ..LayoutStyle::default()
            })
            .fill()
            .with_children(rows)
    }
}

const LIST: List = List {
    rows: ROWS,
    padding: 0.0,
    sideways: false,
};

fn under_the_bar(list: List) -> Vec<DesignLint> {
    let mut ui = Harness::new(list).size(300, 200);
    let mut found = ui.design_lints(&DesignRules::desktop()).expect("the lints");
    found.retain(|lint| matches!(lint, DesignLint::UnderScrollBar { .. }));
    found
}

#[test]
fn numbers_at_the_edge_of_a_list_stay_under_its_bar() {
    let found = under_the_bar(LIST);
    let Some(DesignLint::UnderScrollBar { key, scrolls, .. }) = found.first() else {
        panic!("{found:?}");
    };
    assert_eq!((key.as_str(), scrolls.as_str()), ("row-0-number", "list"));
    let words = found[0].to_string();
    assert!(words.contains("stays under the scroll bar of list"), "{words}");
}

#[test]
fn room_at_the_edge_or_a_list_without_a_bar_is_no_fault() {
    let with_room = List {
        padding: ROOM_FOR_THE_BAR,
        ..LIST
    };
    assert_eq!(under_the_bar(with_room), []);
    assert_eq!(under_the_bar(List { rows: 3, ..LIST }), []);
}

#[test]
fn a_long_line_is_scrolled_out_from_under_the_bar() {
    let sideways = List { sideways: true, ..LIST };
    assert_eq!(under_the_bar(sideways), []);
}
