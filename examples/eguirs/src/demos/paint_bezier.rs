use zelazo_app::{Element, Key, Space, ViewCx};
use zelazo_ir::{Cursor, Polyline, tokens::color};
use zelazo_widgets::{button, checkbox, column, label, radio_group, row_wrap};

use super::canvas::{STROKE, dot, stage, stroke};

const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 300.0;
const SEGMENTS: usize = 60;
const HANDLE: f32 = 7.0;
/// How far an arrow key moves a point.
const KEY_STEP: f32 = 8.0;
const CURVE_WIDTH: f32 = 3.0;
const AUX_WIDTH: f32 = 1.0;
const DEGREES: [&str; 2] = ["Quadratic", "Cubic"];
const START: [[f32; 2]; 4] = [[60.0, 230.0], [140.0, 40.0], [300.0, 40.0], [380.0, 230.0]];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Move { index: usize, dx: f32, dy: f32 },
    Degree(usize),
    Fill(bool),
    Aux(bool),
    Reset,
}

pub struct State {
    points: [[f32; 2]; 4],
    cubic: bool,
    fill: bool,
    aux: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            points: START,
            cubic: true,
            fill: false,
            aux: true,
        }
    }
}

fn lerp(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// The point of the Bezier curve through `points` at `t`, by repeated interpolation.
fn at(points: &[[f32; 2]], t: f32) -> [f32; 2] {
    let mut level = points.to_vec();
    while level.len() > 1 {
        level = level
            .windows(2)
            .filter_map(|pair| Some(lerp(*pair.first()?, *pair.get(1)?, t)))
            .collect();
    }
    level.first().copied().unwrap_or_default()
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Move { index, dx, dy } => {
                if let Some(point) = self.points.get_mut(index) {
                    point[0] = (point[0] + dx).clamp(0.0, WIDTH);
                    point[1] = (point[1] + dy).clamp(0.0, HEIGHT);
                }
            }
            Msg::Degree(degree) => self.cubic = degree == 1,
            Msg::Fill(on) => self.fill = on,
            Msg::Aux(on) => self.aux = on,
            Msg::Reset => *self = Self::default(),
        }
    }

    fn controls(&self) -> &[[f32; 2]] {
        if self.cubic {
            &self.points
        } else {
            self.points.get(..3).unwrap_or_default()
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let controls = self.controls();
        let mut curve: Vec<[f32; 2]> = (0..=SEGMENTS)
            .map(|step| at(controls, step as f32 / SEGMENTS as f32))
            .collect();
        let mut layers = Vec::new();
        if self.fill {
            let chord: Vec<Vec<[f32; 2]>> = curve
                .iter()
                .zip(curve.iter().rev())
                .map(|(&from, &to)| vec![from, to])
                .collect();
            layers.push(stroke(
                "pb-fill",
                Polyline::strokes(chord, 1.0),
                WIDTH,
                HEIGHT,
                STROKE,
                25,
            ));
        }
        if self.aux {
            layers.push(stroke(
                "pb-aux",
                Polyline::new(controls.to_vec(), AUX_WIDTH).dashed(4.0, 4.0),
                WIDTH,
                HEIGHT,
                color::ON_SURFACE_MUTED,
                100,
            ));
        }
        layers.push(stroke(
            "pb-curve",
            Polyline::new(std::mem::take(&mut curve), CURVE_WIDTH),
            WIDTH,
            HEIGHT,
            STROKE,
            100,
        ));
        for (index, point) in controls.iter().enumerate() {
            layers.push(
                dot(&format!("pb-handle-{index}"), point[0], point[1], HANDLE, color::DANGER)
                    .named(format!("Control point {index}"))
                    .cursor(Cursor::Move)
                    .on_drag(move |drag| Msg::Move {
                        index,
                        dx: drag.dx,
                        dy: drag.dy,
                    })
                    .on_key(move |key, _| {
                        let (dx, dy) = match key {
                            Key::Left => (-KEY_STEP, 0.0),
                            Key::Right => (KEY_STEP, 0.0),
                            Key::Up => (0.0, -KEY_STEP),
                            Key::Down => (0.0, KEY_STEP),
                            _ => return None,
                        };
                        Some(Msg::Move { index, dx, dy })
                    }),
            );
        }
        column(
            cx,
            "bezier",
            Space::Sm,
            [
                label(
                    "pb-note",
                    "Drag the red points, or move them by the arrows, to change the curve.",
                ),
                row_wrap(
                    cx,
                    "pb-options",
                    Space::Md,
                    [
                        radio_group(cx, "pb-degree", "Degree", DEGREES, Some(usize::from(self.cubic)))
                            .horizontal()
                            .on_select(Msg::Degree),
                        checkbox(cx, "pb-fill-check", "Fill", self.fill).on_toggle(Msg::Fill),
                        checkbox(cx, "pb-aux-check", "Control polygon", self.aux).on_toggle(Msg::Aux),
                        button(cx, "pb-reset", "Reset").on_press(Msg::Reset),
                    ],
                ),
                stage("pb-stage", WIDTH, HEIGHT, layers),
            ],
        )
    }
}
