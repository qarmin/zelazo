use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Polyline, tokens::color};
use zelazo_widgets::{button, column, label, row_wrap, slider};

use super::canvas::{BACKGROUND, sized, stroke};

const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 320.0;
const COLORS: [(&str, &str); 4] = [
    ("Green", color::SUCCESS),
    ("Blue", color::ACCENT),
    ("Orange", color::WARNING),
    ("White", color::ON_SURFACE),
];
const DEFAULT_WIDTH: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Point { x: f32, y: f32, started: bool },
    Color(usize),
    Width(f64),
    Clear,
}

pub struct State {
    lines: Vec<Vec<[f32; 2]>>,
    color: usize,
    width: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            color: 0,
            width: DEFAULT_WIDTH,
        }
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Point { x, y, started } => {
                if started || self.lines.is_empty() {
                    self.lines.push(Vec::new());
                }
                if let Some(line) = self.lines.last_mut() {
                    line.push([x, y]);
                }
            }
            Msg::Color(color) => self.color = color,
            Msg::Width(width) => self.width = width as f32,
            Msg::Clear => self.lines.clear(),
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let color = COLORS.get(self.color).map_or(color::SUCCESS, |(_, value)| *value);
        let lines = self
            .lines
            .iter()
            .enumerate()
            .filter(|(_, line)| !line.is_empty())
            .map(|(index, line)| {
                stroke(
                    &format!("paint-line-{index}"),
                    Polyline::new(line.clone(), self.width),
                    WIDTH,
                    HEIGHT,
                    color,
                    100,
                )
            });
        let colors = COLORS.iter().enumerate().map(|(index, (name, _))| {
            let kind = if index == self.color {
                zelazo_widgets::ButtonKind::Primary
            } else {
                zelazo_widgets::ButtonKind::Secondary
            };
            button(cx, format!("paint-color-{index}"), *name)
                .kind(kind)
                .on_press(Msg::Color(index))
        });
        let canvas = Element::container("paint-canvas")
            .layout(sized(WIDTH, HEIGHT))
            .style(zelazo_ir::Style {
                fill: Some(BACKGROUND.into()),
                border: Some(zelazo_ir::tokens::color::BORDER.into()),
                radius: Some(zelazo_ir::tokens::radius::SM.into()),
                ..zelazo_ir::Style::default()
            })
            .named("Painting")
            .on_drag(|drag| Msg::Point {
                x: drag.x,
                y: drag.y,
                started: drag.started,
            })
            .keeps_focus()
            .with_children(lines);
        column(
            cx,
            "painting",
            Space::Sm,
            [
                row_wrap(
                    cx,
                    "paint-controls",
                    Space::Sm,
                    colors.chain([
                        slider("paint-width", "Stroke width", f64::from(self.width), 1.0..=12.0)
                            .width(120.0)
                            .on_change(Msg::Width),
                        button(cx, "paint-clear", "Clear Painting").on_press(Msg::Clear),
                    ]),
                ),
                label("paint-note", "Paint with your mouse/touch!"),
                canvas,
            ],
        )
    }
}
