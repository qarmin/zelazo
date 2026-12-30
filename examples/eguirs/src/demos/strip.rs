use zelazo_app::Element;
use zelazo_ir::{Align, Dimension, FlexDirection, LayoutStyle, Size, Style, tokens::color};
use zelazo_widgets::label;

const HEIGHT: f32 = 300.0;
const TOP: f32 = 50.0;
const GOLD_SIZE: (f32, f32) = (120.0, 60.0);
const GREEN_WIDTH: f32 = 70.0;

fn cell<Msg: 'static>(key: &str, (fill, ink): (&str, &str), text: &str, layout: LayoutStyle) -> Element<Msg> {
    Element::container(key.to_owned())
        .layout(layout)
        .style(Style {
            fill: Some(fill.to_owned().into()),
            foreground: Some(ink.to_owned().into()),
            ..Style::default()
        })
        .child(label(&format!("{key}-text"), text.to_owned()))
}

fn flex(direction: FlexDirection) -> LayoutStyle {
    LayoutStyle {
        direction,
        grow: 1.0,
        shrink: 1.0,
        basis: Dimension::Px(0.0),
        align_items: Align::Stretch,
        ..LayoutStyle::default()
    }
}

fn exact(direction: FlexDirection, width: Dimension, height: Dimension) -> LayoutStyle {
    LayoutStyle {
        direction,
        size: Size { width, height },
        grow: 0.0,
        shrink: 0.0,
        align_items: Align::Stretch,
        ..LayoutStyle::default()
    }
}

fn empty<Msg: 'static>(key: &str) -> Element<Msg> {
    Element::container(key.to_owned()).layout(flex(FlexDirection::Column))
}

/// The vertical strip of egui's demo: 50 px, the rest, half of the height, and a line of text.
pub fn view<Msg: 'static>() -> Element<Msg> {
    let column = FlexDirection::Column;
    let row = FlexDirection::Row;
    let blue = cell(
        "strip-blue",
        (color::INFO, color::ON_INFO),
        "width: 100%\nheight: 50px",
        exact(column, Dimension::Auto, Dimension::Px(TOP)),
    );
    let yellow_column = Element::container("strip-yellow-column")
        .layout(flex(column))
        .child(empty("strip-gap-1"))
        .child(cell(
            "strip-yellow",
            (color::WARNING, color::ON_WARNING),
            "width: 50%\nheight: 1/3 of the red region",
            flex(column),
        ))
        .child(empty("strip-gap-2"));
    let middle = Element::container("strip-middle")
        .layout(flex(row))
        .child(cell(
            "strip-red",
            (color::DANGER, color::ON_DANGER),
            "width: 50%\nheight: remaining",
            flex(column),
        ))
        .child(yellow_column);
    let gold_column = Element::container("strip-gold-column")
        .layout(exact(column, Dimension::Px(GOLD_SIZE.0), Dimension::Auto))
        .child(empty("strip-gold-gap"))
        .child(cell(
            "strip-gold",
            (color::WARNING, color::ON_WARNING),
            "width: 120px\nheight: 60px",
            exact(column, Dimension::Auto, Dimension::Px(GOLD_SIZE.1)),
        ))
        .child(empty("strip-gold-rest"));
    let bottom = Element::container("strip-bottom")
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Percent(50.0),
            },
            min_size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(60.0),
            },
            ..exact(row, Dimension::Auto, Dimension::Percent(50.0))
        })
        .child(empty("strip-bottom-left"))
        .child(gold_column)
        .child(empty("strip-bottom-gap"))
        .child(cell(
            "strip-green",
            (color::SUCCESS, color::ON_SUCCESS),
            "width: 70px\n\nheight: 50%, but at least 60px.",
            exact(column, Dimension::Px(GREEN_WIDTH), Dimension::Auto),
        ));
    Element::container("strip")
        .layout(exact(column, Dimension::Percent(100.0), Dimension::Px(HEIGHT)))
        .child(blue)
        .child(middle)
        .child(bottom)
}
