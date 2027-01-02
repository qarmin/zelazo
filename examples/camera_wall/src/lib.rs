//! A wall of MJPEG cameras: every tile is a video stream decoded on its own thread. A new frame repaints only its
//! tile; the view is built again only when the number of cameras changes.

pub mod cameras;
mod cli;
pub mod decoder;

pub use cli::{USAGE, run, still_videos};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, MediaFit, Size, Style, tokens::color};
pub use zelazo_shell::cli::CliError;
use zelazo_widgets::{button, heading, muted, row};

use crate::cameras::{Cameras, source};

pub const MAX_CAMERAS: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Show(usize),
}

pub struct Wall {
    pub shown: usize,
    pub resolution: (u32, u32),
    /// The camera threads, when this run has them; a test publishes its own frames instead. They decode only cameras
    /// the window shows (`FrameSource::showing`).
    pub cameras: Option<Cameras>,
}

impl Wall {
    pub fn new(shown: usize, resolution: (u32, u32)) -> Self {
        Self {
            shown: shown.clamp(1, MAX_CAMERAS),
            resolution,
            cameras: None,
        }
    }
}

/// Columns and rows of the most square grid that holds `count` tiles.
pub fn grid(count: usize) -> (usize, usize) {
    let columns = (1..=count.max(1)).find(|c| c * c >= count).unwrap_or(1);
    (columns, count.max(1).div_ceil(columns))
}

fn growing(direction: FlexDirection, gap: f32) -> LayoutStyle {
    LayoutStyle {
        direction,
        gap,
        grow: 1.0,
        basis: Dimension::Px(0.0),
        min_size: Size {
            width: Dimension::Px(0.0),
            height: Dimension::Px(0.0),
        },
        ..LayoutStyle::default()
    }
}

impl App for Wall {
    type Msg = Msg;

    /// Nobody touches a wall of cameras, and it has to be seen all the same.
    fn keep_awake(&self) -> bool {
        true
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let Msg::Show(count) = msg;
        self.shown = count.clamp(1, MAX_CAMERAS);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let gap = cx.space(Space::Sm);
        let (columns, rows) = grid(self.shown);
        let wall = Element::container("wall")
            .layout(growing(FlexDirection::Column, gap))
            .with_children((0..rows).map(|r| {
                Element::container(format!("row-{r}"))
                    .layout(growing(FlexDirection::Row, gap))
                    .with_children((r * columns..((r + 1) * columns).min(self.shown)).map(|index| {
                        Element::video(format!("tile-{index}"), source(index))
                            .named(format!("Camera {}", index + 1))
                            .layout(growing(FlexDirection::Row, 0.0))
                            .style(Style::default().fit(MediaFit::Contain))
                    }))
            }));
        let toolbar = row(
            cx,
            "toolbar",
            Space::Sm,
            [1, 4, 9].map(|count| {
                let label = if count == 1 {
                    "1 camera".to_owned()
                } else {
                    format!("{count} cameras")
                };
                button(cx, format!("show-{count}"), label).on_press(Msg::Show(count))
            }),
        )
        .map_node(|mut node| {
            node.layout.wrap = true;
            node
        });
        let status = format!(
            "{} cameras, {}x{} MJPEG",
            self.shown, self.resolution.0, self.resolution.1
        );
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Md),
                padding: Edges::all(cx.space(Space::Lg)),
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(color::BACKGROUND.into()),
                ..Style::default()
            })
            .child(heading("title", "Camera wall"))
            .child(toolbar)
            .child(wall)
            .child(muted("status", status))
    }
}
