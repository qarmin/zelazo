use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Edges, LayoutStyle, Style, tokens::color};
use zelazo_widgets::{ButtonKind, button, column, label, row_wrap, slider};

const FILLS: [(&str, &str); 3] = [
    ("Surface", color::SURFACE),
    ("Variant", color::SURFACE_VARIANT),
    ("Accent", color::ACCENT),
];
const STROKES: [(&str, &str); 3] = [
    ("Border", color::BORDER),
    ("Accent", color::ACCENT),
    ("Warning", color::WARNING),
];
const RADIUS_RANGE: std::ops::RangeInclusive<f64> = 0.0..=32.0;
const MARGIN_RANGE: std::ops::RangeInclusive<f64> = 0.0..=40.0;
const DEFAULT_RADIUS: f32 = 8.0;
const DEFAULT_MARGIN: f32 = 12.0;
const SLIDER_WIDTH: f32 = 160.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Radius(f64),
    Margin(f64),
    Fill(usize),
    Stroke(usize),
    Reset,
}

pub struct State {
    radius: f32,
    margin: f32,
    fill: usize,
    stroke: usize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            radius: DEFAULT_RADIUS,
            margin: DEFAULT_MARGIN,
            fill: 0,
            stroke: 0,
        }
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Radius(radius) => self.radius = radius as f32,
            Msg::Margin(margin) => self.margin = margin as f32,
            Msg::Fill(fill) => self.fill = fill,
            Msg::Stroke(stroke) => self.stroke = stroke,
            Msg::Reset => *self = Self::default(),
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let choices = |key: &'static str, options: &[(&str, &str)], current: usize, pick: fn(usize) -> Msg| {
            row_wrap(
                cx,
                key,
                Space::Xs,
                options.iter().enumerate().map(|(index, (name, _))| {
                    let kind = if index == current {
                        ButtonKind::Primary
                    } else {
                        ButtonKind::Secondary
                    };
                    button(cx, format!("{key}-{index}"), *name)
                        .kind(kind)
                        .on_press(pick(index))
                }),
            )
        };
        let fill = FILLS.get(self.fill).map_or(color::SURFACE, |(_, value)| *value);
        let stroke = STROKES.get(self.stroke).map_or(color::BORDER, |(_, value)| *value);
        let preview = Element::container("frame-preview")
            .layout(LayoutStyle {
                padding: Edges::all(self.margin),
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(fill.into()),
                border: Some(stroke.into()),
                radius: Some(zelazo_ir::tokens::radius::SM.into()),
                foreground: Some(color::ON_SURFACE.into()),
                ..Style::default()
            })
            .child(label("frame-text", "It's a frame!"));
        column(
            cx,
            "frame-demo",
            Space::Sm,
            [
                label(
                    "frame-note",
                    "Frames are boxes with a margin, a fill and a stroke around other widgets.",
                ),
                row_wrap(
                    cx,
                    "frame-sliders",
                    Space::Sm,
                    [
                        slider("frame-radius", "Radius", f64::from(self.radius), RADIUS_RANGE)
                            .width(SLIDER_WIDTH)
                            .on_change(Msg::Radius),
                        slider("frame-margin", "Margin", f64::from(self.margin), MARGIN_RANGE)
                            .width(SLIDER_WIDTH)
                            .on_change(Msg::Margin),
                    ],
                ),
                choices("frame-fill", &FILLS, self.fill, Msg::Fill),
                choices("frame-stroke", &STROKES, self.stroke, Msg::Stroke),
                button(cx, "frame-reset", "Reset").on_press(Msg::Reset),
                preview,
            ],
        )
    }
}
