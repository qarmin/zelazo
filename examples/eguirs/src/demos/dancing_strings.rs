use std::f32::consts::TAU;

use zelazo_app::{Element, Space, Task, ViewCx};
use zelazo_ir::{Polyline, tokens::color};
use zelazo_widgets::{checkbox, column};

use super::canvas::{stage, stroke};

const WIDTH: f32 = 430.0;
const HEIGHT: f32 = 170.0;
const MODES: [f32; 3] = [2.0, 3.0, 5.0];
const INSET: f32 = 6.0;
const POINTS: usize = 120;
const SPEED: f32 = 1.5;
const TICK_MS: u64 = 33;
const COLORED_PIECES: usize = 24;
const CENTER: [u8; 3] = [0x5B, 0xCE, 0xFA];
const OUTER: [u8; 3] = [0xF5, 0xA9, 0xB8];
const PLAIN: &str = color::ON_SURFACE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Tick,
    Colored(bool),
}

#[derive(Default)]
pub struct State {
    time: f32,
    colored: bool,
    visible: bool,
    ticking: bool,
}

impl State {
    pub fn new() -> Self {
        Self {
            visible: true,
            ..Self::default()
        }
    }

    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Tick => {
                self.time += TICK_MS as f32 / 1000.0;
                self.ticking = false;
                return self.start();
            }
            Msg::Colored(colored) => self.colored = colored,
        }
        Task::none()
    }

    pub fn start(&mut self) -> Task<Msg> {
        if self.ticking || !self.visible {
            return Task::none();
        }
        self.ticking = true;
        Task::after(std::time::Duration::from_millis(TICK_MS), Msg::Tick)
    }

    pub fn stop(&mut self) {
        self.visible = false;
        self.ticking = false;
    }

    pub fn open(&mut self) -> Task<Msg> {
        self.visible = true;
        self.start()
    }

    fn string(&self, mode: f32) -> Vec<[f32; 2]> {
        let amplitude = (self.time * SPEED * mode).sin() / mode;
        (0..=POINTS)
            .map(|index| {
                let t = index as f32 / POINTS as f32;
                let y = amplitude * (t * TAU * 0.5 * mode).sin();
                [INSET + t * (WIDTH - 2.0 * INSET), HEIGHT / 2.0 - y * HEIGHT / 2.0 * 0.9]
            })
            .collect()
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut layers = Vec::new();
        for (index, &mode) in MODES.iter().enumerate() {
            let points = self.string(mode);
            let thickness = 10.0 / mode;
            if self.colored {
                let piece = POINTS / COLORED_PIECES;
                for (part, chunk) in points.windows(piece + 1).step_by(piece).enumerate() {
                    let t = ((chunk.first().map_or(0.0, |point| point[0]) / WIDTH - 0.5) * 2.0).abs();
                    let [red, green, blue] = [0, 1, 2].map(|at| {
                        let (from, to) = (
                            CENTER.get(at).copied().unwrap_or(0),
                            OUTER.get(at).copied().unwrap_or(0),
                        );
                        (f32::from(from) + (f32::from(to) - f32::from(from)) * t) as u8
                    });
                    let color = format!("#{red:02x}{green:02x}{blue:02x}");
                    layers.push(stroke(
                        &format!("ds-{index}-{part}"),
                        Polyline::new(chunk.to_vec(), thickness),
                        WIDTH,
                        HEIGHT,
                        &color,
                        100,
                    ));
                }
            } else {
                layers.push(stroke(
                    &format!("ds-{index}"),
                    Polyline::new(points, thickness),
                    WIDTH,
                    HEIGHT,
                    PLAIN,
                    100,
                ));
            }
        }
        column(
            cx,
            "dancing",
            Space::Sm,
            [
                checkbox(cx, "ds-colored", "Colored", self.colored).on_toggle(Msg::Colored),
                stage("ds-stage", WIDTH, HEIGHT, layers),
            ],
        )
    }
}
