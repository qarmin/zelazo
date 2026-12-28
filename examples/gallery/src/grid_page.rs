//! The Grid page: a virtual grid of 5000 cells of which any number can be selected, by presses, keys and a rubber band,
//! and a line telling which cells are in view.

use std::ops::Range;

use zelazo_app::{Element, ViewCx};
use zelazo_ir::{Align, Dimension, Justify, LayoutStyle, Size};
use zelazo_widgets::{ListInput, ListState, label, muted, virtual_grid};

use crate::{Gallery, Msg};

const CELLS: usize = 5000;
const CELL_WIDTH: f32 = 96.0;
const CELL_HEIGHT: f32 = 56.0;
const GRID_HEIGHT: f32 = 320.0;

/// What the Grid page reports.
#[derive(Clone, Debug, PartialEq)]
pub enum GridInput {
    Photos(ListInput),
    Visible(Range<usize>),
}

/// The state of the Grid page.
#[derive(Default)]
pub struct GridState {
    pub photos: ListState,
    pub visible: Range<usize>,
}

impl GridState {
    pub fn apply(&mut self, input: GridInput) {
        match input {
            GridInput::Photos(input) => {
                self.photos.apply(input);
            }
            GridInput::Visible(range) => self.visible = range,
        }
    }
}

fn photo(index: usize) -> Element<Msg> {
    Element::container(format!("photo-{index}"))
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Percent(100.0),
            },
            align_items: Align::Center,
            justify: Justify::Center,
            ..LayoutStyle::default()
        })
        .child(label(&format!("photo-{index}-label"), format!("IMG {index}")))
}

impl Gallery {
    pub(crate) fn grid_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let state = &self.grid;
        let grid = virtual_grid(cx, "photos", "Photos", CELLS, CELL_WIDTH, CELL_HEIGHT)
            .height(GRID_HEIGHT)
            .rubber_band()
            .build_many(&state.photos, photo, |input| Msg::Grid(GridInput::Photos(input)))
            .on_visible(|cells| Msg::Grid(GridInput::Visible(cells)));
        let (chosen, seen) = (&state.photos.chosen, &state.visible);
        vec![
            muted(
                "grid-hint",
                "Arrow keys, Home, End and Page keys move the selection, with Shift they grow it; drag a band over cells to pick them, Ctrl adds",
            ),
            grid,
            muted(
                "grid-status",
                format!(
                    "{CELLS} cells, {} selected, cursor at {}, cells in view {}..{}",
                    chosen.len(),
                    chosen.cursor().map_or("none".to_owned(), |i| i.to_string()),
                    seen.start,
                    seen.end
                ),
            ),
        ]
    }
}
