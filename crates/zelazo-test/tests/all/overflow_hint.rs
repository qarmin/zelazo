use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Code, Dimension, Edges, LayoutStyle, Size, Style, TextOverflow};
use zelazo_test::Harness;

struct Name {
    one_line: bool,
}

impl App for Name {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let name = Element::text("name", "a rather long file name that cannot fit");
        let name = if self.one_line { name.ellipsis() } else { name };
        Element::container("box").width(60.0).height(20.0).child(name)
    }
}

#[test]
fn text_that_wraps_out_of_a_fixed_box_is_reported_with_the_ellipsis_hint_and_one_line_text_is_not() {
    let mut h = Harness::new(Name { one_line: false }).size(200, 100);
    let tree = h.tree().unwrap();
    let overflow = tree
        .diagnostics
        .iter()
        .find(|d| d.code == Code::ContentOverflows)
        .unwrap();
    assert!(
        overflow.hint.as_deref().is_some_and(|hint| hint.contains("ellipsis()")),
        "{overflow:?}"
    );

    let mut h = Harness::new(Name { one_line: true }).size(200, 100);
    let tree = h.tree().unwrap();
    let overflows: Vec<_> = tree
        .diagnostics
        .iter()
        .filter(|d| d.code == Code::ContentOverflows)
        .collect();
    assert!(overflows.is_empty(), "{overflows:?}");
}

/// A text that takes what a box of `0` units leaves beside a margin that is no whole number.
struct Column(f32);

impl App for Column {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let layout = LayoutStyle {
            grow: 1.0,
            basis: Dimension::Px(0.0),
            min_size: Size {
                width: Dimension::Px(0.0),
                height: Dimension::Auto,
            },
            margin: Edges {
                left: 25.2,
                ..Edges::all(0.0)
            },
            ..LayoutStyle::default()
        };
        let text = Element::text(
            "text",
            "a_very_long_identifier_that_never_ends(); and some words after it",
        )
        .style(Style::default().text_overflow(TextOverflow::BreakWords))
        .layout(layout);
        Element::container("root").child(Element::container("side").width(self.0).child(text))
    }
}

#[test]
fn a_wrapped_text_is_never_wider_than_a_room_of_a_part_of_a_unit() {
    for step in 0..100_u8 {
        let width = 90.0 + 0.7 * f32::from(step);
        let mut h = Harness::new(Column(width)).size(400, 600);
        let found = h.tree().unwrap().diagnostics;
        assert!(found.is_empty(), "in {width} units: {found:?}");
    }
}
