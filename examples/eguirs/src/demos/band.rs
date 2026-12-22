use std::f32::consts::TAU;

use zelazo_app::{Element, Space, Task, ViewCx};
use zelazo_ir::{Polyline, tokens::color};
use zelazo_widgets::{checkbox, column, label, muted, radio_group, row_wrap, slider};

use super::canvas::{STROKE, stage, stroke};

const WIDTH: f32 = 480.0;
const HEIGHT: f32 = 240.0;
const SAMPLES: usize = 100;
const MARGIN: f32 = 80.0;
const TICK_MS: u64 = 33;
const KINDS: [&str; 3] = ["Inside", "Middle", "Outside"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg {
    Tick,
    Angle(f64),
    Speed(f64),
    Fill(f64),
    StrokeOpacity(f64),
    StrokeWidth(f64),
    Kind(usize),
    Run(bool),
}

pub struct State {
    phase: f32,
    speed: f32,
    angle: f32,
    fill_opacity: f32,
    stroke_opacity: f32,
    stroke_width: f32,
    kind: usize,
    running: bool,
    ticking: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            phase: 0.0,
            speed: 2.5,
            angle: 0.0,
            fill_opacity: 0.38,
            stroke_opacity: 1.0,
            stroke_width: 1.5,
            kind: 0,
            running: true,
            ticking: false,
        }
    }
}

fn tick() -> Task<Msg> {
    Task::after(std::time::Duration::from_millis(TICK_MS), Msg::Tick)
}

impl State {
    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Tick => {
                self.phase = (self.phase + self.speed * TICK_MS as f32 / 1000.0) % TAU;
                self.ticking = false;
                return self.start();
            }
            Msg::Angle(angle) => self.angle = angle as f32,
            Msg::Speed(speed) => {
                self.speed = speed as f32;
                return self.start();
            }
            Msg::Fill(opacity) => self.fill_opacity = opacity as f32,
            Msg::StrokeOpacity(opacity) => self.stroke_opacity = opacity as f32,
            Msg::StrokeWidth(width) => self.stroke_width = width as f32,
            Msg::Kind(kind) => self.kind = kind,
            Msg::Run(running) => {
                self.running = running;
                return self.start();
            }
        }
        Task::none()
    }

    /// Asks for the next step of the animation unless one is already coming or it stands still.
    pub fn start(&mut self) -> Task<Msg> {
        if self.ticking || !self.running || self.speed <= 0.0 {
            return Task::none();
        }
        self.ticking = true;
        tick()
    }

    /// The window closed: the steps stop until it opens again.
    pub fn stop(&mut self) {
        self.running = false;
        self.ticking = false;
    }

    fn rotated(&self, x: f32, y: f32) -> [f32; 2] {
        let (sin, cos) = self.angle.sin_cos();
        [WIDTH / 2.0 + x * cos - y * sin, HEIGHT / 2.0 + x * sin + y * cos]
    }

    fn layers(&self) -> Vec<Element<Msg>> {
        let width = WIDTH - MARGIN;
        let samples: Vec<(f32, f32, f32)> = (0..=SAMPLES)
            .map(|index| {
                let t = index as f32 / SAMPLES as f32;
                let x = (t - 0.5) * width;
                let y = 12.0 * (x * 0.025 + self.phase).sin();
                let radius = 30.0 * (x * 0.05 - self.phase).sin().abs();
                (x, y - radius, y + radius)
            })
            .collect();
        let edge = self.stroke_width * (self.kind as f32 - 1.0) / 2.0;
        let top: Vec<[f32; 2]> = samples.iter().map(|&(x, low, _)| self.rotated(x, low - edge)).collect();
        let bottom: Vec<[f32; 2]> = samples
            .iter()
            .map(|&(x, _, high)| self.rotated(x, high + edge))
            .collect();
        let hatch = Polyline::strokes(
            samples
                .iter()
                .map(|&(x, low, high)| vec![self.rotated(x, low), self.rotated(x, high)]),
            width / SAMPLES as f32 + 0.5,
        )
        .butt();
        let percent = |value: f32| (value.clamp(0.0, 1.0) * 100.0).round() as u8;
        vec![
            stroke("band-fill", hatch, WIDTH, HEIGHT, STROKE, percent(self.fill_opacity)),
            stroke(
                "band-top",
                Polyline::new(top, self.stroke_width),
                WIDTH,
                HEIGHT,
                color::ON_SURFACE,
                percent(self.stroke_opacity),
            ),
            stroke(
                "band-bottom",
                Polyline::new(bottom, self.stroke_width),
                WIDTH,
                HEIGHT,
                color::ON_SURFACE,
                percent(self.stroke_opacity),
            ),
        ]
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let control = |key: &str,
                       name: &str,
                       value: f32,
                       range: std::ops::RangeInclusive<f64>,
                       step: f64,
                       map: fn(f64) -> Msg| {
            row_wrap(
                cx,
                &format!("{key}-row"),
                Space::Sm,
                [
                    muted(&format!("{key}-name"), name.to_owned()),
                    slider(key, name, f64::from(value), range)
                        .step(step)
                        .width(200.0)
                        .on_change(map),
                    muted(&format!("{key}-value"), format!("{value:.2}")),
                ],
            )
        };
        column(
            cx,
            "band",
            Space::Sm,
            [
                label("band-note", "An animated waveform rendered as a rotated band."),
                control(
                    "band-angle",
                    "Angle (rad)",
                    self.angle,
                    0.0..=TAU as f64,
                    0.01,
                    Msg::Angle,
                ),
                control(
                    "band-speed",
                    "Animation speed",
                    self.speed,
                    0.0..=10.0,
                    0.05,
                    Msg::Speed,
                ),
                control(
                    "band-fill-opacity",
                    "Fill opacity",
                    self.fill_opacity,
                    0.0..=1.0,
                    0.01,
                    Msg::Fill,
                ),
                control(
                    "band-stroke-opacity",
                    "Stroke opacity",
                    self.stroke_opacity,
                    0.0..=1.0,
                    0.01,
                    Msg::StrokeOpacity,
                ),
                control(
                    "band-stroke-width",
                    "Stroke width",
                    self.stroke_width,
                    0.0..=10.0,
                    0.1,
                    Msg::StrokeWidth,
                ),
                radio_group(cx, "band-kind", "Stroke kind", KINDS, Some(self.kind))
                    .horizontal()
                    .on_select(Msg::Kind),
                checkbox(cx, "band-run", "Animate", self.running).on_toggle(Msg::Run),
                stage("band-stage", WIDTH, HEIGHT, self.layers()),
            ],
        )
    }
}
