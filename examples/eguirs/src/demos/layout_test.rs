use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, FlexDirection, LayoutStyle, Overflow, Size, Style,
    tokens::{color, radius},
};
use zelazo_widgets::{button, checkbox, column, label, radio_group, row_wrap};

const DIRECTIONS: [(&str, FlexDirection); 4] = [
    ("LeftToRight", FlexDirection::Row),
    ("RightToLeft", FlexDirection::RowReverse),
    ("TopDown", FlexDirection::Column),
    ("BottomUp", FlexDirection::ColumnReverse),
];
const ALIGNS: [(&str, Align); 3] = [("Min", Align::Start), ("Center", Align::Center), ("Max", Align::End)];
const BOX: (f32, f32) = (200.0, 150.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Preset(usize),
    Direction(usize),
    Wrap(bool),
    Align(usize),
    Justify(bool),
    /// A press on one of the sample widgets, which only fill the box.
    Sample,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    direction: usize,
    wrap: bool,
    align: usize,
    justify: bool,
}

impl Default for State {
    fn default() -> Self {
        Self::PRESETS[0]
    }
}

impl State {
    const PRESETS: [Self; 3] = [
        Self {
            direction: 2,
            wrap: false,
            align: 0,
            justify: false,
        },
        Self {
            direction: 2,
            wrap: false,
            align: 1,
            justify: true,
        },
        Self {
            direction: 0,
            wrap: true,
            align: 1,
            justify: false,
        },
    ];

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Preset(index) => *self = Self::PRESETS.get(index).copied().unwrap_or_default(),
            Msg::Direction(direction) => self.direction = direction,
            Msg::Wrap(wrap) => self.wrap = wrap,
            Msg::Align(align) => self.align = align,
            Msg::Justify(justify) => self.justify = justify,
            Msg::Sample => {}
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let direction = DIRECTIONS
            .get(self.direction)
            .map_or(FlexDirection::Column, |(_, direction)| *direction);
        let align = if self.justify {
            Align::Stretch
        } else {
            ALIGNS.get(self.align).map_or(Align::Start, |(_, align)| *align)
        };
        let presets = ["Top-down", "Top-down, centered and justified", "Horizontal wrapped"];
        let presets = presets.iter().enumerate().map(|(index, name)| {
            let kind = if Self::PRESETS.get(index) == Some(self) {
                zelazo_widgets::ButtonKind::Primary
            } else {
                zelazo_widgets::ButtonKind::Secondary
            };
            button(cx, format!("lt-preset-{index}"), *name)
                .kind(kind)
                .on_press(Msg::Preset(index))
        });
        let sample = Element::container("lt-box")
            .layout(LayoutStyle {
                direction,
                wrap: self.wrap,
                align_items: align,
                gap: cx.space(Space::Xs),
                padding: zelazo_ir::Edges::all(cx.space(Space::Sm)),
                size: Size {
                    width: Dimension::Px(BOX.0),
                    height: Dimension::Px(BOX.1),
                },
                shrink: 0.0,
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .style(Style {
                border: Some(color::BORDER.into()),
                radius: Some(radius::SM.into()),
                ..Style::default()
            })
            .child(label("lt-text", "Wrapping text followed by example widgets:"))
            .child(checkbox(cx, "lt-checkbox", "checkbox", false).on_toggle(|_| Msg::Sample))
            .child(button(cx, "lt-button", "button").on_press(Msg::Sample));
        column(
            cx,
            "layout-test",
            Space::Sm,
            [
                label("lt-note", "Tests and demonstrates the limits of the zelazo layouts"),
                row_wrap(cx, "lt-presets", Space::Xs, presets),
                radio_group(
                    cx,
                    "lt-direction",
                    "Main Direction",
                    DIRECTIONS.map(|(name, _)| name),
                    Some(self.direction),
                )
                .horizontal()
                .on_select(Msg::Direction),
                checkbox(cx, "lt-wrap", "Main wrap", self.wrap).on_toggle(Msg::Wrap),
                radio_group(
                    cx,
                    "lt-align",
                    "Cross Align",
                    ALIGNS.map(|(name, _)| name),
                    Some(self.align),
                )
                .horizontal()
                .on_select(Msg::Align),
                checkbox(cx, "lt-justify", "Cross Justified", self.justify).on_toggle(Msg::Justify),
                sample,
            ],
        )
    }
}
