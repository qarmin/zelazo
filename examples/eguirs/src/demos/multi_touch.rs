use zelazo_app::{Element, Pinch, Space, ViewCx};
use zelazo_ir::{Polyline, tokens::color};
use zelazo_widgets::{button, column, label, muted};

use super::canvas::{stage, stroke};

const SIZE: f32 = 260.0;
const ARROW_HEAD: f32 = 0.18;
const HEAD_ANGLE: f32 = 0.5;
const MIN_ZOOM: f32 = 0.1;
const MAX_ZOOM: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Pinch(Pinch),
    Reset,
}

pub struct State {
    zoom: f32,
    rotation: f32,
    steps: u32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            rotation: 0.0,
            steps: 0,
        }
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Pinch(pinch) => {
                self.zoom = (self.zoom * pinch.scale).clamp(MIN_ZOOM, MAX_ZOOM);
                self.rotation += pinch.rotation;
                self.steps += 1;
            }
            Msg::Reset => *self = Self::default(),
        }
    }

    fn point(&self, x: f32, y: f32) -> [f32; 2] {
        let (sin, cos) = self.rotation.sin_cos();
        let (x, y) = (x * self.zoom, y * self.zoom);
        let half = SIZE / 2.0;
        [half + half * (x * cos - y * sin), half + half * (x * sin + y * cos)]
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let (tail, tip): ((f32, f32), (f32, f32)) = ((-0.5, 0.5), (0.5, -0.5));
        let head = |turn: f32| {
            let (dx, dy) = (tail.0 - tip.0, tail.1 - tip.1);
            let (sin, cos) = turn.sin_cos();
            let length = ARROW_HEAD / dx.hypot(dy);
            (
                tip.0 + (dx * cos - dy * sin) * length * 2.0,
                tip.1 + (dx * sin + dy * cos) * length * 2.0,
            )
        };
        let (left, right) = (head(HEAD_ANGLE), head(-HEAD_ANGLE));
        let arrow = Polyline::new(
            vec![
                self.point(tail.0, tail.1),
                self.point(tip.0, tip.1),
                self.point(left.0, left.1),
                self.point(tip.0, tip.1),
                self.point(right.0, right.1),
            ],
            3.0,
        );
        let canvas = stage(
            "mt-stage",
            SIZE,
            SIZE,
            vec![stroke("mt-arrow", arrow, SIZE, SIZE, color::ON_SURFACE, 100)],
        )
        .on_pinch(Msg::Pinch)
        .wheel_zooms();
        column(
            cx,
            "multi-touch",
            Space::Sm,
            [
                label(
                    "mt-note",
                    "Try the pinch, stretch and rotation gestures with two fingers or a touchpad.",
                ),
                canvas,
                muted(
                    "mt-values",
                    format!("zoom {:.2}, rotation {:.0} deg", self.zoom, self.rotation.to_degrees()),
                ),
                button(cx, "mt-reset", "Reset").on_press(Msg::Reset),
            ],
        )
    }
}
