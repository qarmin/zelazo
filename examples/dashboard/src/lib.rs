//! A live dashboard: a reading of the machine every half second from a background task, cards with the latest
//! numbers in a grid and a chart of the last two minutes. The chart's lines are polylines, so their points are in
//! the tree an agent reads.

mod cli;
pub mod metrics;
#[cfg(feature = "mock")]
pub mod mock;

use std::{collections::VecDeque, time::Duration};

pub use cli::{run, still, usage};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Edges, FlexDirection, LayoutStyle, Overflow, RevealFocus, Track, tokens::color};
pub use zelazo_shell::cli::CliError;
use zelazo_widgets::{Series, caption, card, checkbox, grid, heading, line_chart, muted, progress_bar, title};

use crate::metrics::{Sample, Sampler};

pub const TICK: Duration = Duration::from_millis(500);
/// Two minutes of readings at the tick.
pub const HISTORY: usize = 240;
pub const CHART_WIDTH: f32 = 760.0;
pub const CHART_HEIGHT: f32 = 260.0;
/// In a narrower window the page scrolls sideways instead.
const MIN_CHART_WIDTH: f32 = 200.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Sampled(Sample, Sampler),
    Pause(bool),
}

pub struct Dashboard {
    pub history: VecDeque<Sample>,
    /// The sampler of the next reading; `None` while nothing is live (pictures, tests) or the chain is paused.
    pub sampler: Option<Sampler>,
    pub tick: Duration,
    pub paused: bool,
}

impl Dashboard {
    pub fn new() -> Self {
        Self {
            history: VecDeque::with_capacity(HISTORY),
            sampler: None,
            tick: TICK,
            paused: false,
        }
    }

    pub fn push(&mut self, sample: Sample) {
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(sample);
    }

    fn next_reading(&self) -> Task<Msg> {
        let (Some(sampler), false, tick) = (self.sampler.clone(), self.paused, self.tick) else {
            return Task::none();
        };
        Task::run(move || {
            std::thread::sleep(tick);
            let (sample, sampler) = sampler.read();
            Msg::Sampled(sample, sampler)
        })
    }

    /// The history as chart points: seconds before now on x.
    fn series(&self, pick: impl Fn(&Sample) -> f64) -> Vec<(f64, f64)> {
        let newest = self.history.len().saturating_sub(1);
        self.history
            .iter()
            .enumerate()
            .map(|(index, sample)| (-((newest - index) as f64) * self.tick.as_secs_f64(), pick(sample)))
            .collect()
    }
}

impl Default for Dashboard {
    fn default() -> Self {
        Self::new()
    }
}

fn stat<Msg>(cx: &ViewCx, key: &str, label: &str, value: String, share: Option<f64>) -> Element<Msg> {
    let mut parts = vec![
        caption(&format!("{key}-label"), label),
        title(&format!("{key}-value"), value),
    ];
    if let Some(share) = share {
        parts.push(progress_bar(&format!("{key}-bar"), label, (share / 100.0) as f32));
    }
    card(cx, key, parts)
}

/// What the window leaves between the padding of the page and of the card.
fn chart_width(cx: &ViewCx) -> f32 {
    let (window, _) = cx.window_size();
    let room = window - 2.0 * (cx.space(Space::Lg) + cx.space(Space::Md));
    if window > 0.0 {
        room.clamp(MIN_CHART_WIDTH, CHART_WIDTH)
    } else {
        CHART_WIDTH
    }
}

impl App for Dashboard {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Sampled(sample, sampler) => {
                self.push(sample);
                self.sampler = Some(sampler);
                self.next_reading()
            }
            Msg::Pause(paused) => {
                let resumed = self.paused && !paused;
                self.paused = paused;
                if resumed { self.next_reading() } else { Task::none() }
            }
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let latest = self.history.back().copied();
        let cpu = latest.map(|s| s.cpu);
        let memory = latest.map(|s| s.memory);
        let total_gb = latest.map_or(0.0, |s| s.memory_total_kb as f64 / 1024.0 / 1024.0);
        let shown = |value: Option<f64>, unit: &str| value.map_or("-".to_owned(), |v| format!("{v:.0}{unit}"));
        let cards = grid(
            cx,
            "cards",
            [Track::Fr(1.0), Track::Fr(1.0), Track::Fr(1.0)],
            Space::Md,
            [
                stat(cx, "cpu", "CPU", shown(cpu, " %"), cpu),
                stat(
                    cx,
                    "memory",
                    &format!("Memory of {total_gb:.1} GB"),
                    shown(memory, " %"),
                    memory,
                ),
                stat(
                    cx,
                    "load",
                    "Load, 1 minute",
                    latest.map_or("-".to_owned(), |s| format!("{:.2}", s.load)),
                    None,
                ),
            ],
        );
        let chart = line_chart(
            cx,
            "history",
            "Last two minutes",
            &[
                Series::new("CPU", color::ACCENT, self.series(|s| s.cpu)).area(),
                Series::new("Memory", color::WARNING, self.series(|s| s.memory)),
            ],
            chart_width(cx),
            CHART_HEIGHT,
        )
        .x_covers(-(HISTORY as f64) * self.tick.as_secs_f64(), 0.0)
        .y_covers(0.0, 100.0)
        .x_text(|seconds| format!("{seconds} s"))
        .y_text(|percent| format!("{percent:.0} %"))
        .build();
        Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Md),
                padding: Edges::all(cx.space(Space::Lg)),
                overflow_x: Overflow::Scroll,
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .reveals_focus(RevealFocus::Nearest)
            .with_children([
                heading("title", "Dashboard"),
                cards,
                card(cx, "chart", [chart]),
                checkbox(cx, "pause", "Pause", self.paused).on_toggle(Msg::Pause),
                muted(
                    "status",
                    format!(
                        "{} readings, one every {} ms",
                        self.history.len(),
                        self.tick.as_millis()
                    ),
                ),
            ])
    }
}
