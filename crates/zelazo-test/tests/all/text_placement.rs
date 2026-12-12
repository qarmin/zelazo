//! Text set in its box through the harness: aligned across and down it, one line cut or ending in an ellipsis.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Align, Dimension, FlexDirection, LayoutStyle, Size, Style, TextAlign, TextOverflow, Token};
use zelazo_test::Harness;

const LONG: &str = "A rather long label that cannot fit in its box";

struct Labels {
    overflow: TextOverflow,
}

fn boxed(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

fn white() -> Style {
    Style {
        foreground: Some(Token::new("#ffffff")),
        ..Style::default()
    }
}

impl App for Labels {
    type Msg = TextOverflow;

    fn update(&mut self, overflow: TextOverflow) -> Task<TextOverflow> {
        self.overflow = overflow;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<TextOverflow> {
        let placed = |key: &'static str, align: TextAlign, vertical: TextAlign| {
            Element::text(key, "Hi")
                .layout(boxed(100.0, 60.0))
                .style(white().text_align(align).text_vertical(vertical))
        };
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .with_children([
                placed("start", TextAlign::Start, TextAlign::Start),
                placed("centre", TextAlign::Center, TextAlign::Center),
                placed("end", TextAlign::End, TextAlign::End),
                Element::container("row")
                    .layout(LayoutStyle {
                        align_items: Align::Start,
                        ..boxed(160.0, 60.0)
                    })
                    .child(Element::text("long", LONG).style(white().text_overflow(self.overflow)))
                    .child(Element::text("next", "next").layout(LayoutStyle {
                        shrink: 0.0,
                        ..LayoutStyle::default()
                    })),
            ])
    }
}

/// The box of the pixels of `rect` that are not the background.
fn ink(h: &mut Harness<Labels>, key: &str) -> (u32, u32, u32, u32) {
    let rect = h.rect(key).expect("the node");
    let frame = h.frame().expect("a frame");
    let background = frame.pixel(399, 0).expect("a pixel of the window");
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    for y in rect.y as u32..rect.bottom() as u32 {
        for x in rect.x as u32..rect.right() as u32 {
            if frame.pixel(x, y).is_some_and(|pixel| pixel != background) {
                (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1));
            }
        }
    }
    (left, top, right, bottom)
}

#[test]
fn text_stands_at_the_start_the_middle_or_the_end_of_a_box_larger_than_it() {
    let mut h = Harness::new(Labels {
        overflow: TextOverflow::Wrap,
    })
    .size(400, 300);
    let (start, centre, end) = (ink(&mut h, "start"), ink(&mut h, "centre"), ink(&mut h, "end"));
    let (width, height) = (start.2 - start.0, start.3 - start.1);
    assert_eq!(
        (centre.2 - centre.0, end.2 - end.0),
        (width, width),
        "the same ink, moved"
    );
    assert!(start.0 <= 2 && start.1 < 10, "{start:?}");
    let middle = h.rect("centre").unwrap();
    let (gap_left, gap_right) = (centre.0, 100 - centre.2);
    assert!(gap_left.abs_diff(gap_right) <= 2, "{centre:?}");
    let (gap_top, gap_bottom) = (centre.1 - middle.y as u32, middle.bottom() as u32 - centre.3);
    // Ink is not the line box: a line has more room above the letters than below them.
    assert!(
        gap_top.abs_diff(gap_bottom) <= 6,
        "{centre:?} in {middle:?}, ink {height} high"
    );
    let last = h.rect("end").unwrap();
    assert!(100 - end.2 <= 2 && last.bottom() as u32 - end.3 < 10, "{end:?}");
    h.assert_clean();
}

#[test]
fn a_line_that_does_not_fit_wraps_or_is_cut_or_ends_in_an_ellipsis_and_leaves_room_for_its_neighbour() {
    let mut h = Harness::new(Labels {
        overflow: TextOverflow::Wrap,
    })
    .size(400, 300);
    let wrapped = h.rect("long").unwrap();
    assert!(wrapped.height > 30.0, "several lines: {wrapped:?}");
    let mut shown = Vec::new();
    for overflow in [TextOverflow::Ellipsis, TextOverflow::Clip] {
        h.send(overflow);
        let (long, next, row) = (h.rect("long").unwrap(), h.rect("next").unwrap(), h.rect("row").unwrap());
        assert!(long.height < 30.0, "{overflow:?}: one line: {long:?}");
        assert_eq!(long.right(), next.x, "{overflow:?}");
        assert_eq!(next.right(), row.right(), "{overflow:?}: the neighbour keeps its room");
        let (_, _, right, _) = ink(&mut h, "long");
        assert!(
            right <= long.right() as u32 + 1,
            "{overflow:?}: ink to {right}, box {long:?}"
        );
        if overflow == TextOverflow::Clip {
            assert!(
                right + 1 >= long.right() as u32,
                "inked to its very edge: {right}, box {long:?}"
            );
        }
        let frame = h.frame().unwrap();
        shown.push(
            frame
                .crop(long.x as u32, long.y as u32, long.width as u32, long.height as u32)
                .unwrap(),
        );
        h.assert_clean();
    }
    assert!(shown[0].data() != shown[1].data(), "the ellipsis is not the cut text");
}
