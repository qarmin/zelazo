//! The damage and clip of a text cover the ink of its shaped glyphs (`Op::Text::ink`): stacked marks far above the
//! line box are drawn whole, and an upright line reaches only as far as its glyphs do.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Position, Size, Style};
use zelazo_layout::Rect;
use zelazo_raster_cpu::Frame;
use zelazo_scene::{InkReach, Op};
use zelazo_test::Harness;

struct Label(&'static str);

impl App for Label {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        Element::container("root").child(
            Element::text("label", self.0)
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: zelazo_ir::Edges {
                        top: Some(80.0),
                        left: Some(20.0),
                        right: None,
                        bottom: None,
                    },
                    size: Size {
                        width: Dimension::Px(160.0),
                        height: Dimension::Auto,
                    },
                    ..LayoutStyle::default()
                })
                .style(Style {
                    typography: Some("type.title".into()),
                    ..Style::default()
                }),
        )
    }
}

fn text_of(h: &mut Harness<Label>) -> Option<(Rect, f32, InkReach)> {
    let (list, _) = h.display_list().ok()?;
    list.commands.iter().find_map(|command| match &command.op {
        Op::Text {
            rect,
            typography,
            ink: Some(ink),
            ..
        } => Some((*rect, typography.size, *ink)),
        _ => None,
    })
}

/// The topmost row with ink of the light text on the dark theme.
fn top_ink(frame: &Frame) -> Option<u32> {
    (0..frame.height()).find(|&y| {
        (0..frame.width()).any(|x| {
            frame
                .pixel(x, y)
                .is_some_and(|[r, g, b, _]| r > 120 && g > 120 && b > 120)
        })
    })
}

#[test]
fn stacked_marks_far_above_the_line_box_are_drawn_whole() {
    let mut h = Harness::new(Label("a\u{301}\u{301}\u{301}\u{301}\u{301}\u{301}")).size(200, 160);
    let (rect, size, ink) = text_of(&mut h).unwrap();
    assert!(ink.top > (size / 4.0).ceil(), "{ink:?} at size {size}");
    let top = top_ink(h.frame().unwrap()).unwrap() as f32;
    assert!(
        top < rect.y - size / 4.0,
        "the marks start at row {top}, the box at {}",
        rect.y
    );
    assert!(
        top >= rect.y - ink.top,
        "row {top} is outside the ink {ink:?} of {rect:?}"
    );
    h.assert_clean();
}

#[test]
fn an_upright_line_reaches_only_as_far_as_its_glyphs() {
    let mut h = Harness::new(Label("Hello")).size(200, 160);
    let (_, size, ink) = text_of(&mut h).unwrap();
    assert!(ink.left <= 2.0 && ink.right <= 2.0, "{ink:?} at size {size}");
    assert!(ink.top <= 2.0 && ink.bottom <= 2.0, "{ink:?} at size {size}");
    h.assert_clean();
}
