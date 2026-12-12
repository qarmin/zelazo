//! What a style and a line can draw without a widget: borders of any width, corners left square, rings, arcs, dashes.

use zelazo_app::Element;
use zelazo_ir::tokens::color;
use zelazo_ir::{Corners, Dimension, LayoutStyle, Polyline, Size, Style, TextAlign, TextOverflow, TextPlacement};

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

fn boxed(radius: &'static str) -> Style {
    Style {
        fill: Some(color::SURFACE_VARIANT.into()),
        border: Some(color::ACCENT.into()),
        radius: Some(radius.into()),
        ..Style::default()
    }
}

/// A text node with a size of its own: the text is set inside it, with no container around it.
fn label<Msg>(key: &str, text: &str, placement: TextPlacement) -> Element<Msg> {
    let mut style = boxed("6");
    style.effects.text = Some(placement);
    Element::text(key.to_owned(), text.to_owned())
        .layout(LayoutStyle {
            padding: zelazo_ir::Edges::all(4.0),
            ..sized(110.0, 56.0)
        })
        .style(style)
}

fn line<Msg>(key: &str, line: Polyline, width: f32, height: f32) -> Element<Msg> {
    Element::line(key.to_owned(), line)
        .named(key.to_owned())
        .layout(sized(width, height))
        .style(Style {
            foreground: Some(color::ACCENT.into()),
            ..Style::default()
        })
}

pub(crate) fn page<Msg>() -> Vec<Element<Msg>> {
    let row = |key: &str, children: Vec<Element<Msg>>| {
        Element::container(key.to_owned())
            .layout(LayoutStyle {
                gap: 16.0,
                ..LayoutStyle::default()
            })
            .with_children(children)
    };
    // A row of joined buttons: only the outer corners are round, the borders are two pixels wide.
    let joined = [Corners::LEFT, Corners::NONE, Corners::RIGHT]
        .into_iter()
        .enumerate()
        .map(|(index, corners)| {
            Element::container(format!("joined-{index}"))
                .layout(sized(72.0, 40.0))
                .style(boxed("10").border_width(2.0).corners(corners))
        });
    vec![
        row(
            "borders",
            [1.0, 2.0, 4.0, 8.0]
                .into_iter()
                .map(|width| {
                    Element::container(format!("border-{width}"))
                        .layout(sized(64.0, 40.0))
                        .style(boxed("6").border_width(width))
                })
                .collect(),
        ),
        Element::container("joined").with_children(joined),
        row(
            "rounds",
            vec![
                Element::container("circle").layout(sized(48.0, 48.0)).style(Style {
                    fill: Some(color::ACCENT.into()),
                    radius: Some("24".into()),
                    ..Style::default()
                }),
                Element::container("ring").layout(sized(48.0, 48.0)).style(
                    Style {
                        border: Some(color::ACCENT.into()),
                        radius: Some("24".into()),
                        ..Style::default()
                    }
                    .border_width(5.0),
                ),
                line(
                    "arc",
                    Polyline::arc([24.0, 24.0], 21.0, -90.0, 250.0, 6.0).butt(),
                    48.0,
                    48.0,
                ),
                line(
                    "round-arc",
                    Polyline::arc([24.0, 24.0], 21.0, 30.0, 200.0, 6.0),
                    48.0,
                    48.0,
                ),
                line(
                    "dashed-circle",
                    Polyline::arc([24.0, 24.0], 22.0, 0.0, 360.0, 2.0)
                        .dashed(6.0, 4.0)
                        .butt(),
                    48.0,
                    48.0,
                ),
            ],
        ),
        row(
            "texts",
            vec![
                label("text-start", "Start", TextPlacement::default()),
                label("text-centre", "Centre", TextPlacement::CENTER),
                label(
                    "text-end",
                    "End",
                    TextPlacement {
                        align: TextAlign::End,
                        vertical: TextAlign::End,
                        ..TextPlacement::default()
                    },
                ),
                label(
                    "text-ellipsis",
                    "An ellipsis ends a line that does not fit",
                    TextPlacement {
                        overflow: TextOverflow::Ellipsis,
                        ..TextPlacement::CENTER
                    },
                ),
                label(
                    "text-clip",
                    "A line cut at the edge of its box",
                    TextPlacement {
                        overflow: TextOverflow::Clip,
                        vertical: TextAlign::Center,
                        ..TextPlacement::default()
                    },
                ),
                label("text-wrap", "Lines, each centred", TextPlacement::CENTER),
            ],
        ),
        line(
            "dashed",
            Polyline::new(vec![[0.0, 2.0], [400.0, 2.0]], 2.0)
                .dashed(6.0, 4.0)
                .butt(),
            400.0,
            4.0,
        ),
        line(
            "dotted",
            Polyline::new(vec![[2.0, 2.0], [400.0, 2.0]], 4.0).dashed(0.01, 8.0),
            400.0,
            4.0,
        ),
        line(
            "arrow",
            Polyline::new(
                vec![[0.0, 30.0], [200.0, 6.0], [183.0, 2.0], [200.0, 6.0], [187.0, 18.0]],
                2.0,
            )
            .dashed(3.0, 3.0)
            .butt(),
            204.0,
            34.0,
        ),
    ]
}
