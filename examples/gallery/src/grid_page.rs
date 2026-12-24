//! The Grid page: a virtual grid of 5000 cells with a keyboard selection, a rubber band that picks the cell it ends on
//! and a line telling which cells are in view.

use std::ops::Range;

use zelazo_app::{DragMove, Element, Key, PointerPress, ScrollOffset, ViewCx};
use zelazo_behavior::GridSelection;
use zelazo_ir::{Dimension, LayoutStyle, Overflow, Size, Style, tokens::color};
use zelazo_widgets::{Band, label, muted, scrolled_band, virtual_grid};

use crate::{Gallery, Msg};

pub(crate) const CELLS: usize = 5000;
const CELL_WIDTH: f32 = 96.0;
const CELL_HEIGHT: f32 = 56.0;

/// What the Grid page reports.
#[derive(Clone, Debug, PartialEq)]
pub enum GridInput {
    /// A key with the columns the grid had when it was pressed.
    Key(Key, usize),
    Visible(Range<usize>),
    /// The button went down on the cell at this position of the grid's content.
    Down(PointerPress, ScrollOffset, Option<usize>),
    Moved(DragMove, ScrollOffset),
    /// The band ended on the cell at this position of the grid's content.
    Up(DragMove, ScrollOffset, Option<usize>),
    /// The band was given up.
    Cancel,
}

/// The state of the Grid page.
pub struct GridState {
    pub selection: GridSelection,
    pub visible: Range<usize>,
    pub band: Option<Band>,
    reveal: u64,
}

impl Default for GridState {
    fn default() -> Self {
        Self {
            selection: GridSelection::new(CELLS, 1, Some(0)),
            visible: 0..0,
            band: None,
            reveal: 0,
        }
    }
}

impl GridState {
    pub fn apply(&mut self, input: GridInput) {
        match input {
            GridInput::Key(key, columns) => {
                self.selection.set_columns(columns);
                let moved = match key {
                    Key::Left => self.selection.left(),
                    Key::Right => self.selection.right(),
                    Key::Up => self.selection.up(),
                    Key::Down => self.selection.down(),
                    Key::PageDown => self.selection.page_down(3),
                    Key::PageUp => self.selection.page_up(3),
                    Key::Home => self.selection.first(),
                    Key::End => self.selection.last(),
                    _ => false,
                };
                if moved {
                    self.reveal += 1;
                }
            }
            GridInput::Visible(range) => self.visible = range,
            GridInput::Down(press, scroll, index) => {
                if let Some(index) = index {
                    self.selection.select(index);
                }
                self.band = Some(Band::begin(press, scroll));
            }
            GridInput::Moved(drag, scroll) => {
                if let Some(band) = &mut self.band {
                    band.moved(drag, scroll);
                }
            }
            GridInput::Cancel => self.band = None,
            GridInput::Up(drop, scroll, index) => {
                if let Some(mut band) = self.band.take() {
                    band.end(drop, scroll);
                    if let Some(index) = index {
                        self.selection.select(index);
                    }
                }
            }
        }
    }
}

impl Gallery {
    pub(crate) fn grid_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let state = &self.grid;
        let selected = state.selection.selected();
        let grid = virtual_grid(cx, "photos", "Photos", CELLS, CELL_WIDTH, CELL_HEIGHT)
            .scroll_to_item(state.reveal, selected.unwrap_or(0));
        let columns = grid.columns();
        let scroll = cx.scroll("photos");
        let (cells, direction) = (grid.cells(), cx.direction());
        let grid = grid
            .build(|i| {
                let mut cell = Element::container(format!("photo-{i}")).layout(LayoutStyle {
                    direction: cx.row_direction(),
                    size: Size {
                        width: Dimension::Percent(100.0),
                        height: Dimension::Percent(100.0),
                    },
                    ..LayoutStyle::default()
                });
                if selected == Some(i) {
                    cell = cell.style(Style {
                        fill: Some(color::SELECTION.into()),
                        ..Style::default()
                    });
                }
                cell.child(label(&format!("photo-{i}-label"), format!("IMG {i}")))
            })
            .on_visible(|rows| Msg::Grid(GridInput::Visible(rows)));
        let boxed = Element::container("photos-box")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(320.0),
                },
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .child(grid)
            .with_children(
                state
                    .band
                    .iter()
                    .map(|band| scrolled_band(cx, "photos-band", band, "photos")),
            )
            .on_key(move |key, _| {
                matches!(
                    key,
                    Key::Left | Key::Right | Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End
                )
                .then_some(Msg::Grid(GridInput::Key(key.along_text(direction), columns)))
            })
            .on_pointer_down(move |press| Msg::Grid(GridInput::Down(press, scroll, cells.at(press.x, press.y))))
            .on_drag(move |drag| Msg::Grid(GridInput::Moved(drag, scroll)))
            .on_drop(move |drop| Msg::Grid(GridInput::Up(drop, scroll, cells.at(drop.x, drop.y))))
            .on_drag_cancel(Msg::Grid(GridInput::Cancel))
            .drag_scrolls_at_edges();
        let seen = &state.visible;
        vec![
            muted(
                "grid-hint",
                "Arrow keys, Home, End and Page keys move the selection; drag a band and let go over a cell to pick it, click to pick",
            ),
            boxed,
            muted(
                "grid-status",
                format!(
                    "{} cells, selected {}, rows in view {}..{}",
                    CELLS,
                    selected.map_or("none".to_owned(), |i| i.to_string()),
                    seen.start,
                    seen.end
                ),
            ),
        ]
    }
}
