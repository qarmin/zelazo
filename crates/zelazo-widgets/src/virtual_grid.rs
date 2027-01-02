use std::ops::Range;

use zelazo_app::{Element, ViewCx};
use zelazo_behavior::{ensure_visible, max_offset};
use zelazo_ir::{
    BORDER_WIDTH, Dimension, Edges, Extent, FlexDirection, LayoutStyle, Role, Size, State, WritingDirection,
};

use crate::{
    list_many::{ItemPlaces, ListInput, ListState, Many, crossed},
    list_marks::Marks,
    selection_band::Band,
    virtual_list::{VirtualList, virtual_list},
};

/// A scrolling grid of equal cells of which only the visible rows of cells exist as nodes, such as a wall of thumbnails:
/// a `virtual_list` whose rows hold as many cells as the laid out width fits, at least `min_cell_width` wide, widened
/// to share the row (or exactly that wide with `fixed_width`). The application keeps no scroll state; `scroll_to_item`
/// brings a cell into view and `Element::on_visible` on the built grid reports the cells in view. A new width, and with it
/// another number of columns, leaves about the same cells in view. With `build_many` any
/// number of cells can be selected by presses, keys and a rubber band. For a selection of the application's own the arrow keys are `GridSelection`, with the
/// `columns` of this grid (`Key::along_text` turns them round where the text runs from the right), and `cells` says
/// which cell is under the pointer. A cell is keyed `{key}-cell-{index}` and a row `{key}-row-{index}`.
pub struct VirtualGrid<'a> {
    key: String,
    count: usize,
    columns: usize,
    min_cell_width: f32,
    /// Between the borders of the grid, as it was last laid out.
    inner: f32,
    cell_width: CellWidth,
    cell_height: f32,
    pub(crate) list: VirtualList<'a>,
    cx: ViewCx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellWidth {
    Shared,
    Fixed,
}

pub fn virtual_grid<'a>(
    cx: &ViewCx,
    key: impl Into<String>,
    name: impl Into<String>,
    count: usize,
    min_cell_width: f32,
    cell_height: f32,
) -> VirtualGrid<'a> {
    let key = key.into();
    let inner = cx
        .viewport(&key)
        .map_or(min_cell_width, |size| (size.width - 2.0 * BORDER_WIDTH).max(0.0));
    let columns = if min_cell_width > 0.0 {
        ((inner / min_cell_width).floor() as usize).max(1)
    } else {
        1
    };
    let list = virtual_list(cx, key.as_str(), name, count.div_ceil(columns), cell_height).of_items(columns, count);
    VirtualGrid {
        key,
        count,
        columns,
        min_cell_width,
        inner,
        cell_width: CellWidth::Shared,
        cell_height,
        list,
        cx: cx.clone(),
    }
}

/// Where the cells of a [`VirtualGrid`] are, for what handles the pointer of the box around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridCells {
    columns: usize,
    count: usize,
    cell: (f32, f32),
    /// Between the borders of the grid.
    inner: f32,
    scroll_y: f64,
    direction: WritingDirection,
}

impl GridCells {
    /// The cell at a point given from the top left corner of the grid; `None` past its cells.
    pub fn at(self, x: f32, y: f32) -> Option<usize> {
        self.in_content(x, f64::from(y - BORDER_WIDTH) + self.scroll_y)
    }

    /// The cell `x` from the left edge of the grid and `y` from the top of its first row.
    pub(crate) fn in_content(self, x: f32, y: f64) -> Option<usize> {
        let (width, height) = self.cell;
        let from_start = match self.direction {
            WritingDirection::Ltr => x - BORDER_WIDTH,
            WritingDirection::Rtl => self.inner - (x - BORDER_WIDTH),
        };
        let column = (from_start / width).floor();
        let row = (y / f64::from(height)).floor();
        if !(column >= 0.0 && column < self.columns as f32 && row >= 0.0 && row < self.count as f64) {
            return None;
        }
        let index = row as usize * self.columns + column as usize;
        (index < self.count).then_some(index)
    }

    /// The cells a rubber band dragged over the grid touches, as ranges in order.
    pub fn under(self, band: &Band) -> Vec<Range<usize>> {
        let border = f64::from(BORDER_WIDTH);
        let (x, y, width, height) = band.rect();
        let (left, right) = match self.direction {
            WritingDirection::Ltr => (x - border, x + width - border),
            WritingDirection::Rtl => {
                let inner = f64::from(self.inner);
                (inner - (x + width - border), inner - (x - border))
            }
        };
        let (cell_width, cell_height) = (f64::from(self.cell.0), f64::from(self.cell.1));
        let columns = crossed(left, right, cell_width, self.columns);
        let rows = crossed(
            y - border,
            y + height - border,
            cell_height,
            self.count.div_ceil(self.columns),
        );
        let range = |rows: Range<usize>, columns: Range<usize>| {
            let last = (rows.end.saturating_sub(1) * self.columns + columns.end).min(self.count);
            (rows.start * self.columns + columns.start).min(last)..last
        };
        if columns.is_empty() || rows.is_empty() {
            Vec::new()
        } else if columns.len() == self.columns {
            vec![range(rows, columns)]
        } else {
            rows.map(|row| range(row..row + 1, columns.clone()))
                .filter(|cells| !cells.is_empty())
                .collect()
        }
    }

    pub(crate) fn columns(self) -> usize {
        self.columns
    }

    pub(crate) fn count(self) -> usize {
        self.count
    }

    pub(crate) fn direction(self) -> WritingDirection {
        self.direction
    }
}

impl VirtualGrid<'_> {
    pub fn cells(&self) -> GridCells {
        let inner = self
            .cx
            .viewport(&self.key)
            .map_or(0.0, |size| size.width - 2.0 * BORDER_WIDTH);
        let width = match self.cell_width {
            CellWidth::Shared => inner / self.columns as f32,
            CellWidth::Fixed => self.fixed(),
        };
        GridCells {
            columns: self.columns,
            count: self.count,
            cell: (width, self.cell_height),
            inner,
            scroll_y: self.cx.scroll(&self.key).y,
            direction: self.cx.direction(),
        }
    }

    /// How many cells a row holds with the width of the last layout: what the arrow keys of `GridSelection` need.
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// Cells exactly `min_cell_width` wide, with what is left of the row empty at its end, as the icons of a file manager
    /// stand: they keep their size and the space between them while the window is resized.
    #[must_use]
    pub fn fixed_width(mut self) -> Self {
        self.cell_width = CellWidth::Fixed;
        self
    }

    /// The width of a cell that keeps it: a grid narrower than one shows it as wide as the grid.
    fn fixed(&self) -> f32 {
        self.min_cell_width.min(self.inner)
    }

    /// A fixed height in pixels, border included, instead of filling the parent.
    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.list = self.list.height(height);
        self
    }

    /// Rows of cells built beyond the visible ones on each side.
    #[must_use]
    pub fn overscan(mut self, rows: usize) -> Self {
        self.list = self.list.overscan(rows);
        self
    }

    /// With `build_many`: a drag draws a rubber band and selects the cells it touches (see
    /// [`VirtualList::rubber_band`]).
    #[must_use]
    pub fn rubber_band(mut self) -> Self {
        self.list = self.list.rubber_band();
        self
    }

    /// With `build_many`: a menu can be asked for (see [`VirtualList::hears_menu`]).
    #[must_use]
    pub fn hears_menu(mut self, hears: bool) -> Self {
        self.list = self.list.hears_menu(hears);
        self
    }

    /// With `build_many`: a drag carries the selected cells out to other places of the window (see
    /// [`VirtualList::carries_rows`]).
    #[must_use]
    pub fn carries_cells(mut self) -> Self {
        self.list = self.list.carries_rows();
        self
    }

    /// Scrolls the least that shows the cell `index` whenever `request` differs from the number last used.
    #[must_use]
    pub fn scroll_to_item(mut self, request: u64, index: usize) -> Self {
        let row = index.min(self.count.saturating_sub(1)) / self.columns;
        let height = f64::from(self.cell_height);
        let viewport = self
            .cx
            .viewport(&self.key)
            .map_or(0.0, |size| f64::from(size.height) - 2.0 * f64::from(BORDER_WIDTH));
        let content = self.count.div_ceil(self.columns) as f64 * height;
        let offset = self.cx.scroll(&self.key).y.clamp(0.0, max_offset(content, viewport));
        let y = ensure_visible(offset, row as f64 * height, height, content, viewport);
        self.list = self.list.scroll_to(request, y);
        self
    }

    /// Builds the grid; `cell(i)` makes the content of cell `i`.
    pub fn build<Msg: 'static>(mut self, cell: impl Fn(usize) -> Element<Msg>) -> Element<Msg> {
        self.list.keep_first_row();
        self.assemble(None, |_, holder| holder, cell)
    }

    /// Like `build`, for a grid of which any number of cells can be selected; presses and keys do what they do in
    /// [`VirtualList::build_many`], and Left and Right go from cell to cell.
    pub fn build_many<Msg: 'static>(
        mut self,
        state: &ListState,
        cell: impl Fn(usize) -> Element<Msg>,
        on_input: impl Fn(ListInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        if let Some(cursor) = state.chosen.cursor() {
            self = self.scroll_to_item(state.reveal, cursor);
        }
        self.list.keep_first_row();
        let places = ItemPlaces::Cells(self.cells());
        let in_sight = self.list.rows_in_sight();
        let in_sight = in_sight.start * self.columns..(in_sight.end * self.columns).min(self.count);
        let many = Many::new(&self.cx, &self.key, state, places, self.list.view()).with_drops(
            &self.cx,
            &self.key,
            self.list.takes_on.as_ref(),
            in_sight,
        );
        let hears = self.list.hears();
        let band = state.band(&self.cx, &self.key);
        let built = self.assemble(band, |index, holder| many.item(index, holder), cell);
        many.list(built, &hears, on_input)
    }

    /// `finish(i, node)` completes the node of cell `i`.
    fn assemble<Msg: 'static>(
        self,
        band: Option<&Band>,
        finish: impl Fn(usize, Element<Msg>) -> Element<Msg>,
        cell: impl Fn(usize) -> Element<Msg>,
    ) -> Element<Msg> {
        let (grow, basis) = match self.cell_width {
            CellWidth::Shared => (1.0, 0.0),
            CellWidth::Fixed => (0.0, self.fixed()),
        };
        let Self {
            key,
            count,
            columns,
            cell_width,
            cell_height,
            list,
            cx,
            ..
        } = self;
        let line = |row: usize| {
            let first = row * columns;
            let end = (first + columns).min(count);
            let missing = (first + columns).saturating_sub(end);
            // The cells of a last row that is not full would share its whole width otherwise.
            let rest = (missing > 0 && cell_width == CellWidth::Shared).then(|| {
                Element::container(format!("{key}-rest")).layout(LayoutStyle {
                    grow: missing as f32,
                    shrink: 0.0,
                    basis: Dimension::Px(0.0),
                    ..LayoutStyle::default()
                })
            });
            let cells = (first..end).map(|index| {
                let holder = Element::new(format!("{key}-cell-{index}"), Role::Group)
                    .state(State {
                        extent: Some(Box::new(Extent::Item(index))),
                        ..State::default()
                    })
                    .layout(LayoutStyle {
                        grow,
                        shrink: 0.0,
                        basis: Dimension::Px(basis),
                        size: Size {
                            width: Dimension::Auto,
                            height: Dimension::Px(cell_height),
                        },
                        // Else wide content makes its cell wider and pushes the last ones out of the row.
                        min_size: Size {
                            width: Dimension::Px(0.0),
                            height: Dimension::Auto,
                        },
                        direction: FlexDirection::Column,
                        ..LayoutStyle::default()
                    });
                finish(index, holder).child(cell(index))
            });
            Element::new(format!("{key}-line-{row}"), Role::Group)
                .layout(LayoutStyle {
                    direction: cx.row_direction(),
                    padding: Edges::default(),
                    ..LayoutStyle::default()
                })
                .with_children(cells)
                .with_children(rest)
        };
        list.build_slots(Marks { band, gap: None }, |row| (list.slot(row), line(row)))
    }
}
