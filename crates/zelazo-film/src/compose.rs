//! The picture of a film at one moment: the shown part of each variant's frame, enlarged, under its label, and the
//! caption below them all, drawn by a small zelazo application of its own so the text looks as the screens do.

use std::sync::Arc;

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{
    Dimension, Edges, LayoutStyle, Position, Size, Style, TextAlign, TextOverflow, TextPlacement, Token,
    tokens::typography,
};
use zelazo_raster_cpu::SharedAssets;
use zelazo_scene::Rgba8Image;
use zelazo_test::Harness;

use crate::{
    FilmError,
    shoot::{Frame, PixelRect},
};

const PAD: u32 = 12;
const LABEL_HEIGHT: u32 = 36;
const CAPTION_HEIGHT: u32 = 64;
const BACKGROUND: &str = "#15181c";
const CAPTION_FILL: &str = "#262b33";
const TEXT: &str = "#eceff3";

/// Where everything of a film's picture lies, in pixels; the sides are even, as yuv420p needs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Board {
    pub width: u32,
    pub height: u32,
    pub cell: (u32, u32),
    pub columns: u32,
    pub pad: u32,
    pub label: u32,
    pub caption: u32,
}

impl Board {
    pub fn new(cell: (u32, u32), tiles: u32, columns: u32, labels: bool, captions: bool) -> Self {
        let columns = columns.clamp(1, tiles.max(1));
        let rows = tiles.div_ceil(columns).max(1);
        let pad = if tiles > 1 || labels || captions { PAD } else { 0 };
        let label = if labels { LABEL_HEIGHT } else { 0 };
        let caption = if captions { CAPTION_HEIGHT } else { 0 };
        let width = columns * cell.0 + (columns + 1) * pad;
        let height = rows * (label + cell.1) + (rows + 1) * pad + caption;
        Self {
            width: width.next_multiple_of(2),
            height: height.next_multiple_of(2),
            cell,
            columns,
            pad,
            label,
            caption,
        }
    }

    /// The top left corner of tile `index`, its label included.
    fn tile(&self, index: u32) -> (u32, u32) {
        let (column, row) = (index % self.columns, index / self.columns);
        (
            self.pad + column * (self.cell.0 + self.pad),
            self.pad + row * (self.label + self.cell.1 + self.pad),
        )
    }
}

#[derive(Clone, Debug)]
pub(crate) enum BoardMsg {
    Show { sources: Vec<String>, caption: String },
}

struct BoardView {
    board: Board,
    labels: Vec<String>,
    sources: Vec<String>,
    caption: String,
}

impl App for BoardView {
    type Msg = BoardMsg;

    fn update(&mut self, msg: BoardMsg) -> Task<BoardMsg> {
        let BoardMsg::Show { sources, caption } = msg;
        self.sources = sources;
        self.caption = caption;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<BoardMsg> {
        let board = &self.board;
        let mut children = Vec::with_capacity(self.sources.len() * 2 + 1);
        for (index, source) in (0..).zip(&self.sources) {
            let (x, y) = board.tile(index);
            if board.label > 0 {
                let label = self.labels.get(index as usize).cloned().unwrap_or_default();
                let place = at(x, y, board.cell.0, board.label);
                children.push(
                    Element::text(format!("label-{index}"), label)
                        .layout(place)
                        .style(text_style()),
                );
            }
            let image = at(x, y + board.label, board.cell.0, board.cell.1);
            children.push(Element::image(format!("tile-{index}"), source.clone()).layout(image));
        }
        if board.caption > 0 {
            let top = board.height - board.caption;
            let bar = Element::container("caption-bar")
                .layout(at(0, top, board.width, board.caption))
                .style(Style {
                    fill: Some(Token::new(CAPTION_FILL)),
                    ..Style::default()
                });
            let text = Element::text("caption", self.caption.clone())
                .layout(at(board.pad, top, board.width - 2 * board.pad, board.caption))
                .style(text_style());
            children.extend([bar, text]);
        }
        Element::container("board")
            .layout(at(0, 0, board.width, board.height))
            .style(Style {
                fill: Some(Token::new(BACKGROUND)),
                ..Style::default()
            })
            .with_children(children)
    }
}

fn at(x: u32, y: u32, width: u32, height: u32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(y as f32),
            left: Some(x as f32),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width as f32),
            height: Dimension::Px(height as f32),
        },
        ..LayoutStyle::default()
    }
}

fn text_style() -> Style {
    let mut style = Style {
        foreground: Some(Token::new(TEXT)),
        typography: Some(Token::new(typography::HEADING)),
        ..Style::default()
    };
    style.effects.text = Some(TextPlacement {
        align: TextAlign::Center,
        vertical: TextAlign::Center,
        overflow: TextOverflow::Ellipsis,
        direction: None,
    });
    style
}

/// Draws the pictures of one film.
pub(crate) struct Composer {
    harness: Harness<BoardView>,
    assets: SharedAssets,
    pub board: Board,
    crops: Vec<PixelRect>,
    scale: u32,
}

impl Composer {
    /// `crops` holds the shown part of each tile's variant, all the same size.
    pub fn new(crops: Vec<PixelRect>, labels: Vec<String>, columns: u32, scale: u32, captions: bool) -> Self {
        let first = crops.first().copied().unwrap_or(PixelRect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        });
        let cell = (first.width * scale, first.height * scale);
        let shows_labels = labels.iter().any(|label| !label.is_empty());
        let board = Board::new(cell, crops.len() as u32, columns, shows_labels, captions);
        let assets = SharedAssets::new();
        let view = BoardView {
            board: board.clone(),
            labels,
            sources: Vec::new(),
            caption: String::new(),
        };
        let harness = Harness::new(view)
            .size(board.width, board.height)
            .assets(assets.clone())
            .incremental();
        Self {
            harness,
            assets,
            board,
            crops,
            scale,
        }
    }

    /// The picture of `frames`, one per tile, with `caption` under them: RGBA, `board.width` by `board.height`.
    pub fn compose(&mut self, frames: &[Arc<Frame>], caption: &str) -> Result<&[u8], FilmError> {
        let sources = frames
            .iter()
            .zip(&self.crops)
            .enumerate()
            .map(|(index, (frame, crop))| {
                self.assets
                    .replace(&format!("tile-{index}"), cut(frame, *crop, self.scale))
            })
            .collect();
        self.harness.send(BoardMsg::Show {
            sources,
            caption: caption.to_owned(),
        });
        let frame = self
            .harness
            .frame()
            .map_err(|error| FilmError::Render(error.to_string()))?;
        Ok(frame.data())
    }
}

/// `crop` of `frame`, each pixel made a square `scale` wide.
pub(crate) fn cut(frame: &Frame, crop: PixelRect, scale: u32) -> Rgba8Image {
    let (width, height) = (crop.width * scale, crop.height * scale);
    let mut data = Vec::with_capacity((width * height * 4) as usize);
    let stride = frame.width as usize * 4;
    for y in 0..crop.height {
        let start = (crop.y + y) as usize * stride + crop.x as usize * 4;
        let row = frame
            .data
            .get(start..start + crop.width as usize * 4)
            .unwrap_or_default();
        let wide: Vec<u8> = row
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| std::iter::repeat_n(pixel, scale as usize).flatten().copied())
            .collect();
        for _ in 0..scale {
            data.extend_from_slice(&wide);
        }
    }
    Rgba8Image { width, height, data }
}

#[cfg(test)]
#[path = "compose_tests.rs"]
mod tests;
