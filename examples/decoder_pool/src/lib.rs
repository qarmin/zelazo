//! Video from the application's own decoder: synthetic NV12 streams with padded rows, decoded into pooled buffers or
//! into pooled textures of the window's wgpu device, and shown without a copy by zelazo. The pools show that frames
//! come back once the window is done with them.

mod cli;
pub mod decoder;
pub mod streams;

pub use cli::{USAGE, run, still_videos};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, MediaFit, Size, Style, tokens::color};
pub use zelazo_shell::cli::CliError;
use zelazo_widgets::{button, heading, muted, row};

use crate::streams::{Streams, source};

pub const MAX_STREAMS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Show(usize),
}

pub struct Player {
    pub shown: usize,
    pub size: (u32, u32),
    /// The decoder threads, when this run has them; a test publishes its own frames instead. They see which streams
    /// the window shows themselves (`FrameSource::showing`), so `update` never tells them.
    pub streams: Option<Streams>,
}

impl Player {
    pub fn new(shown: usize, size: (u32, u32)) -> Self {
        Self {
            shown: shown.clamp(1, MAX_STREAMS),
            size,
            streams: None,
        }
    }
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

impl App for Player {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let Msg::Show(count) = msg;
        self.shown = count.clamp(1, MAX_STREAMS);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let gap = cx.space(Space::Sm);
        let columns = if self.shown > 1 { 2 } else { 1 };
        let rows = self.shown.div_ceil(columns);
        let grid = Element::container("streams")
            .layout(growing(FlexDirection::Column, gap))
            .with_children((0..rows).map(|r| {
                Element::container(format!("row-{r}"))
                    .layout(growing(FlexDirection::Row, gap))
                    .with_children((r * columns..((r + 1) * columns).min(self.shown)).map(|index| {
                        Element::video(format!("tile-{index}"), source(index))
                            .named(format!("Stream {}", index + 1))
                            .layout(growing(FlexDirection::Row, 0.0))
                            .style(Style::default().fit(MediaFit::Contain))
                    }))
            }));
        let toolbar = row(
            cx,
            "toolbar",
            Space::Sm,
            [1, 2, 4].map(|count| {
                let label = if count == 1 {
                    "1 stream".to_owned()
                } else {
                    format!("{count} streams")
                };
                button(cx, format!("show-{count}"), label).on_press(Msg::Show(count))
            }),
        );
        let status = format!(
            "{} streams, {}x{} NV12 from the decoder's own pools",
            self.shown, self.size.0, self.size.1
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
            .child(heading("title", "Decoder pool"))
            .child(toolbar)
            .child(grid)
            .child(muted("status", status))
    }
}
