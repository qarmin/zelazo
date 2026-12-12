//! A view that follows how tall the content of a scrolling node is: `ViewCx::content` gives the box and what scrolls
//! beyond it, and a change of it builds the view again, as an M3 dialog shows dividers only while its body scrolls.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::Harness;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Rows(u8),
    Follow,
}

struct Dialog {
    rows: u8,
    follows: bool,
}

const BODY: f32 = 100.0;
const ROW: f32 = 30.0;

fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

impl App for Dialog {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Rows(rows) => self.rows = rows,
            Msg::Follow => self.follows = true,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let scrolls = self.follows && cx.content("body").is_some_and(|content| content.height > BODY);
        let rows = (0..self.rows).map(|row| Element::container(format!("row-{row}")).layout(sized(200.0, ROW)));
        let body = Element::container("body")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::ScrollHidden,
                ..sized(200.0, BODY)
            })
            .with_children(rows);
        let divider = scrolls.then(|| Element::container("divider").layout(sized(200.0, 1.0)));
        Element::container("dialog")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .with_children(divider.into_iter().chain([body]))
    }
}

#[test]
fn a_view_follows_the_content_height_of_a_scrolling_node() {
    let mut ui = Harness::new(Dialog { rows: 2, follows: true }).size(320, 240);
    assert!(ui.rect("divider").is_err(), "two rows fit: no divider");
    ui.send(Msg::Rows(5));
    ui.frame().unwrap();
    assert_eq!(
        ui.rect("divider").unwrap().height,
        1.0,
        "five rows scroll: a divider in the next frame"
    );
    assert_eq!(ui.rect("body").unwrap().y, 1.0);
    ui.send(Msg::Rows(3));
    ui.frame().unwrap();
    assert!(ui.rect("divider").is_err(), "three rows fit exactly: no divider again");
    assert!(ui.failures().unwrap().is_empty());
}

#[test]
fn a_view_that_reads_the_content_first_late_has_it_in_the_same_frame() {
    let mut ui = Harness::new(Dialog {
        rows: 5,
        follows: false,
    })
    .size(320, 240);
    for _ in 0..3 {
        ui.frame().unwrap();
    }
    assert!(ui.rect("divider").is_err(), "nothing reads the content yet");
    ui.send(Msg::Follow);
    ui.frame().unwrap();
    assert_eq!(ui.rect("divider").unwrap().height, 1.0);
    assert!(ui.failures().unwrap().is_empty());
}
