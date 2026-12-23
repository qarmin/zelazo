//! The Controls page: the controls a form is made of.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Dimension, Effects, FlexDirection, LayoutStyle,
    tokens::{color, motion},
};
use zelazo_widgets::{
    ElementExt, Span, button, checkbox, combo_box, drag_value, dropdown, link, muted, progress_bar, radio_group,
    range_slider, rich_text, row, slider, spin_box, switch, text_input, with_tooltip,
};

use crate::{COPIES, Gallery, Msg, fit};

impl Gallery {
    pub(crate) fn controls(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        vec![
            row(
                cx,
                "buttons",
                Space::Sm,
                [
                    with_tooltip(
                        cx,
                        "primary",
                        button(cx, "primary", "Primary").on_press(Msg::Pressed),
                        "Counts the presses",
                    ),
                    button(cx, "secondary", "Secondary")
                        .kind(zelazo_widgets::ButtonKind::Secondary)
                        .on_press(Msg::Pressed),
                    muted("presses", format!("pressed {} times", self.presses)),
                    link("reset", "reset", Msg::ResetPresses),
                ],
            ),
            rich_text(
                cx,
                "rich",
                &[
                    Span::plain("One paragraph with "),
                    Span::strong("bold"),
                    Span::plain(", "),
                    Span::emphasis("italic"),
                    Span::plain(" and "),
                    Span::code("code"),
                    Span::plain(" words, and a "),
                    Span::link("link that wraps with the text", Msg::ResetPresses),
                    Span::plain(". It flows over lines as one text."),
                ],
            )
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                wrap: true,
                size: zelazo_ir::Size {
                    width: Dimension::Px(fit::width(cx, 360.0)),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            }),
            row(
                cx,
                "choices",
                Space::Sm,
                [
                    dropdown(
                        cx,
                        "fruit",
                        "Fruit",
                        &["Apple", "Pear", "Plum", "Cherry"].map(String::from),
                        self.fruit,
                        200.0,
                        Msg::Fruit,
                    ),
                    combo_box(cx, "country", "Country", &self.countries, &self.country)
                        .placeholder("a country")
                        .no_matches("No such country")
                        .build(Msg::Country),
                ],
            ),
            checkbox(cx, "check", "A checkbox", self.checked).on_toggle(Msg::Check),
            switch(cx, "toggle", "A switch", self.on).on_toggle(Msg::Toggle),
            // Opacity with a motion: the switch fades the note in and out instead of flipping it.
            muted("fading", "The switch fades this note in and out").style(zelazo_ir::Style {
                foreground: Some(color::ON_SURFACE_MUTED.into()),
                effects: Effects {
                    opacity: Some(if self.on { 100 } else { 30 }),
                    motion: Some(motion::QUICK.into()),
                    ..Effects::default()
                }
                .into(),
                ..zelazo_ir::Style::default()
            }),
            radio_group(cx, "speed", "Speed", ["Slow", "Normal", "Fast"], Some(self.speed))
                .horizontal()
                .on_select(Msg::Speed),
            row(
                cx,
                "copies-row",
                Space::Sm,
                [
                    muted("copies-label", "Copies"),
                    spin_box(cx, "copies", "Copies", &self.copies, COPIES).build(Msg::Copies),
                    muted("zoomed-label", "Zoom (drag or click)"),
                    drag_value(cx, "zoomed", "Zoom", &self.zoomed, &self.zoomed_spec).build(Msg::Zoomed),
                ],
            ),
            text_input(cx, "name", "Name", self.name.clone())
                .placeholder("type here")
                .build()
                .on_input(Msg::Name),
            row(
                cx,
                "volume-row",
                Space::Sm,
                [
                    slider("volume", "Volume", self.volume, 0.0..=100.0)
                        .width(240.0)
                        .on_change(Msg::Volume),
                    muted("volume-value", format!("{:.0}", self.volume)),
                    range_slider(cx, "price", "Price", &self.price, 0.0..=100.0)
                        .thumb_names("Price from", "Price to")
                        .ticks(10.0)
                        .build(Msg::Price),
                    muted("price-value", format!("{:.0} - {:.0}", self.price.low, self.price.high)),
                ],
            ),
            progress_bar("progress", "Volume", (self.volume / 100.0) as f32),
        ]
    }
}
