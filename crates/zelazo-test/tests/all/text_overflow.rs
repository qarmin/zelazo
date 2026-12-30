//! `TextOverflow::Visible`: one line drawn whole past a box too small for it, above and below a box shorter than the
//! line and past its right edge, with no `W-LAYOUT-003` for it; other overflows keep the line to the box, also one
//! elided in its middle. Several lines stay as the text has them, a block of code in a box that scrolls sideways.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{
    Align, Code, Dimension, FlexDirection, LayoutStyle, Overflow, Position, Size, Style, TextAlign, TextOverflow,
};
use zelazo_raster_cpu::Frame;
use zelazo_test::Harness;

struct Label {
    overflow: TextOverflow,
    vertical: TextAlign,
    text: &'static str,
}

impl App for Label {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let style = Style {
            typography: Some("type.title".into()),
            ..Style::default()
        }
        .text_overflow(self.overflow)
        .text_vertical(self.vertical);
        Element::container("root").child(
            Element::text("label", self.text)
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: zelazo_ir::Edges {
                        top: Some(30.0),
                        left: Some(10.0),
                        right: None,
                        bottom: None,
                    },
                    size: Size {
                        width: Dimension::Px(60.0),
                        height: Dimension::Px(8.0),
                    },
                    ..LayoutStyle::default()
                })
                .style(style),
        )
    }
}

fn label(overflow: TextOverflow, vertical: TextAlign, text: &'static str) -> Harness<Label> {
    Harness::new(Label {
        overflow,
        vertical,
        text,
    })
    .size(200, 80)
}

/// Whether some pixel of the rows `rows` and columns `columns` is light: ink of the light text on the dark theme.
fn inked(frame: &Frame, columns: std::ops::Range<u32>, rows: std::ops::Range<u32>) -> bool {
    rows.flat_map(|y| columns.clone().map(move |x| (x, y))).any(|(x, y)| {
        frame
            .pixel(x, y)
            .is_some_and(|[r, g, b, _]| r > 120 && g > 120 && b > 120)
    })
}

#[test]
fn a_visible_line_is_drawn_whole_below_a_box_shorter_than_it_and_is_not_reported() {
    let mut h = label(TextOverflow::Visible, TextAlign::Start, "Tall gy");
    let frame = h.frame().unwrap();
    assert!(inked(frame, 10..70, 42..60), "the line goes on below the 8 px box");
    h.assert_clean();

    let mut h = label(TextOverflow::Clip, TextAlign::Start, "Tall gy");
    let frame = h.frame().unwrap();
    assert!(!inked(frame, 10..70, 42..60), "a clipped line stays in its box");
    let codes: Vec<Code> = h.diagnostics().unwrap().iter().map(|found| found.code).collect();
    assert!(codes.contains(&Code::ContentOverflows), "{codes:?}");
}

#[test]
fn a_visible_line_centred_in_a_short_box_reaches_above_and_below_it() {
    let mut h = label(TextOverflow::Visible, TextAlign::Center, "Tall gy");
    let frame = h.frame().unwrap();
    assert!(inked(frame, 10..70, 20..30), "above the box");
    assert!(inked(frame, 10..70, 38..50), "below it");
    h.assert_clean();
}

#[test]
fn a_visible_line_longer_than_its_box_goes_on_past_its_right_edge() {
    let mut h = label(
        TextOverflow::Visible,
        TextAlign::Start,
        "A label much longer than its box",
    );
    let frame = h.frame().unwrap();
    assert!(inked(frame, 80..190, 30..60), "past the 60 px box");
    assert_eq!(h.rect("label").unwrap().width, 60.0, "the box keeps its size");
    h.assert_clean();
}

#[test]
fn a_line_elided_in_the_middle_stays_in_its_box_and_ends_unlike_one_elided_at_its_end() {
    let text = "A label much longer than its box.txt";
    let mut middle = label(TextOverflow::EllipsisMiddle, TextAlign::Start, text);
    let mut end = label(TextOverflow::Ellipsis, TextAlign::Start, text);
    let middle_frame = middle.frame().unwrap().clone();
    let end_frame = end.frame().unwrap();
    assert!(inked(&middle_frame, 10..70, 20..60), "drawn in the box");
    assert!(!inked(&middle_frame, 72..200, 0..80), "nothing past the 60 px box");
    let right_half = |frame: &Frame| {
        (40..70)
            .flat_map(|x| (20..60).map(move |y| frame.pixel(x, y)))
            .collect::<Vec<_>>()
    };
    assert_ne!(
        right_half(&middle_frame),
        right_half(end_frame),
        "the end of the name shows instead of its middle"
    );
}

struct Clamped;

impl App for Clamped {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let two = std::num::NonZeroU8::new(2).unwrap_or(std::num::NonZeroU8::MIN);
        Element::container("root")
            .layout(LayoutStyle {
                align_items: zelazo_ir::Align::Start,
                ..LayoutStyle::default()
            })
            .child(
                Element::text(
                    "note",
                    "A long note that wraps over many lines in a narrow box and goes on and on",
                )
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(120.0),
                        height: Dimension::Auto,
                    },
                    ..LayoutStyle::default()
                })
                .style(Style::default().text_overflow(TextOverflow::EllipsisAfter(two))),
            )
    }
}

#[test]
fn a_text_clamped_to_two_lines_is_two_lines_tall_and_draws_nothing_below_them() {
    let mut h = Harness::new(Clamped).size(200, 200);
    let rect = h.rect("note").unwrap();
    assert_eq!(rect.height, 40.0, "two lines of type.body");
    let frame = h.frame().unwrap();
    assert!(inked(frame, 0..120, 0..40));
    assert!(!inked(frame, 0..200, 41..200), "nothing past the second line");
    h.assert_clean();
}

struct Block;

impl App for Block {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let block = LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Px(120.0),
                height: Dimension::Auto,
            },
            overflow_x: Overflow::Scroll,
            ..LayoutStyle::default()
        };
        let unwrapped = Style::default().text_overflow(TextOverflow::Visible);
        Element::container("root").child(
            Element::container("column")
                .layout(LayoutStyle {
                    direction: FlexDirection::Column,
                    align_items: Align::Start,
                    ..LayoutStyle::default()
                })
                .child(
                    Element::container("block").layout(block).child(
                        Element::text("code", "short\na line much wider than its block is\nend").style(unwrapped),
                    ),
                )
                .child(Element::text("one", "short")),
        )
    }
}

#[test]
fn a_block_of_code_keeps_its_lines_and_scrolls_to_the_end_of_the_longest() {
    let mut h = Harness::new(Block).size(300, 200);
    h.assert_clean();
    assert_eq!(h.design_lints(&zelazo_test::DesignRules::desktop()).unwrap(), []);
    let (code, one) = (h.rect("code").unwrap(), h.rect("one").unwrap());
    assert!((code.height - 3.0 * one.height).abs() <= 2.0, "{code:?} {one:?}");
    let frame = h.frame().unwrap();
    let third = (code.y + 2.0 * one.height) as u32;
    assert!(
        inked(frame, 0..30, third..third + one.height as u32),
        "the third line is drawn"
    );
    h.scroll("block", 1000.0, 0.0).unwrap();
    let moved = h.rect("code").unwrap();
    assert!(moved.x < code.x - 50.0, "{moved:?}");
}
