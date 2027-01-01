//! A text wraps when painted where layout wrapped it: a box a fraction of a pixel wider than its line is rounded to
//! whole pixels narrower than the line, yet the line stays whole (the box clips the fraction it reaches past).

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Overflow, Position, Size, Style, TextOverflow, Token};
use zelazo_raster_cpu::Frame;
use zelazo_test::Harness;
use zelazo_text::TextEngine;
use zelazo_theme::Theme;

struct Label {
    text: String,
    width: f32,
}

impl App for Label {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        Element::container("root").child(Element::text("label", self.text.clone()).layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(10.0),
                left: Some(10.0),
                right: None,
                bottom: None,
            },
            size: Size {
                width: Dimension::Px(self.width),
                height: Dimension::Auto,
            },
            overflow_x: Overflow::Clip,
            ..LayoutStyle::default()
        }))
    }
}

fn inked(frame: &Frame, columns: std::ops::Range<u32>, rows: std::ops::Range<u32>) -> bool {
    rows.flat_map(|y| columns.clone().map(move |x| (x, y))).any(|(x, y)| {
        frame
            .pixel(x, y)
            .is_some_and(|[r, g, b, _]| r > 120 && g > 120 && b > 120)
    })
}

#[test]
fn a_line_that_fits_the_measured_width_stays_whole_in_the_rounded_box() {
    let typography = Theme::dark().typography(&Token::new("type.body")).unwrap();
    let mut engine = TextEngine::new();
    let (text, line) = [
        "Hello world",
        "Open file",
        "Save as",
        "Wide label",
        "Two words",
        "Sun moon",
    ]
    .into_iter()
    .map(|text| (text, engine.shape(text, &typography, None).width))
    .find(|(_, width)| (0.05..0.4).contains(&width.fract()))
    .unwrap();
    let width = line + 0.02;
    assert!(
        width.round() < line,
        "{text}: the box of {width} rounds below the line of {line}"
    );
    let mut h = Harness::new(Label {
        text: text.to_owned(),
        width,
    })
    .size(200, 60);
    let rect = h.rect("label").unwrap();
    assert_eq!(rect.width, width.round(), "{rect:?}");
    let frame = h.frame().unwrap();
    let last_letter = (10.0 + line - 6.0) as u32..(10.0 + line) as u32;
    let first_line = rect.y as u32..(rect.y + rect.height) as u32;
    assert!(
        inked(frame, last_letter, first_line),
        "{text:?}: the last word was painted on a second line"
    );
    h.assert_clean();
}

/// Short texts in boxes of their own width, or in one as wide as the window.
struct Shrunk {
    wide: bool,
    overflow: TextOverflow,
}

const LABELS: [&str; 8] = [
    "Hello world",
    "Open file",
    "Save as",
    "Wide label",
    "Two words",
    "Sun moon",
    "ill ill",
    "WAVE Tokyo",
];

impl App for Shrunk {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let label = |(index, text): (usize, &str)| {
            let style = Style::default().text_overflow(self.overflow);
            Element::text(format!("label-{index}"), text)
                .style(style)
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges {
                        top: Some(25.0 * index as f32),
                        left: Some(7.3 + 3.1 * index as f32),
                        right: None,
                        bottom: None,
                    },
                    size: Size {
                        width: if self.wide {
                            Dimension::Px(150.0)
                        } else {
                            Dimension::Auto
                        },
                        height: Dimension::Auto,
                    },
                    ..LayoutStyle::default()
                })
        };
        Element::container("root").with_children(LABELS.into_iter().enumerate().map(label))
    }
}

#[test]
fn a_text_in_a_box_of_its_own_width_is_whole_at_any_scale() {
    for scale in [1.0, 1.1, 1.25, 1.333, 1.5, 1.75, 2.25] {
        for overflow in [TextOverflow::Clip, TextOverflow::Ellipsis] {
            let shown = |wide: bool| Harness::new(Shrunk { wide, overflow }).size(300, 480).scale(scale);
            let (mut own, mut wide) = (shown(false), shown(true));
            let wide = wide.frame().unwrap();
            let result = zelazo_raster_cpu::compare(wide, own.frame().unwrap(), 2).unwrap();
            assert_eq!(result.differing, 0, "scale {scale}, {overflow:?}");
            own.assert_clean();
        }
    }
}
