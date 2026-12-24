use zelazo_app::{Element, ViewCx};
use zelazo_behavior::{ensure_visible, max_offset};
use zelazo_ir::{
    BORDER_WIDTH, Dimension, Edges, Extent, FlexDirection, LayoutStyle, Role, Size, State, WritingDirection,
};

use crate::virtual_list::{VirtualList, virtual_list};

/// A scrolling grid of equal cells of which only the visible rows of cells exist as nodes, such as a wall of thumbnails:
/// a `virtual_list` whose rows hold as many cells as the laid out width fits, at least `min_cell_width` wide, widened
/// to share the row (or exactly that wide with `fixed_width`). The application keeps no scroll state; `scroll_to_item`
/// brings a cell into view and `Element::on_visible` on the built grid reports the cells in view. The arrow keys are `GridSelection`, with the
/// `columns` of this grid (`Key::along_text` turns them round where the text runs from the right), and `cells` says
/// which cell is under the pointer. A cell is keyed `{key}-cell-{index}` and a row `{key}-row-{index}`.
pub struct VirtualGrid {
    key: String,
    count: usize,
    columns: usize,
    min_cell_width: f32,
    /// Between the borders of the grid, as it was last laid out.
    inner: f32,
    cell_width: CellWidth,
    cell_height: f32,
    list: VirtualList,
    cx: ViewCx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellWidth {
    Shared,
    Fixed,
}

pub fn virtual_grid(
    cx: &ViewCx,
    key: impl Into<String>,
    name: impl Into<String>,
    count: usize,
    min_cell_width: f32,
    cell_height: f32,
) -> VirtualGrid {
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
#[derive(Clone, Copy, Debug)]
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
        let (width, height) = self.cell;
        let from_start = match self.direction {
            WritingDirection::Ltr => x - BORDER_WIDTH,
            WritingDirection::Rtl => self.inner - (x - BORDER_WIDTH),
        };
        let column = (from_start / width).floor();
        let row = ((f64::from(y - BORDER_WIDTH) + self.scroll_y) / f64::from(height)).floor();
        if !(column >= 0.0 && column < self.columns as f32 && row >= 0.0 && row < self.count as f64) {
            return None;
        }
        let index = row as usize * self.columns + column as usize;
        (index < self.count).then_some(index)
    }
}

impl VirtualGrid {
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
    pub fn build<Msg: 'static>(self, cell: impl Fn(usize) -> Element<Msg>) -> Element<Msg> {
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
        list.build(|row| {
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
                Element::new(format!("{key}-cell-{index}"), Role::Group)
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
                        direction: FlexDirection::Column,
                        ..LayoutStyle::default()
                    })
                    .child(cell(index))
            });
            Element::new(format!("{key}-line-{row}"), Role::Group)
                .layout(LayoutStyle {
                    direction: cx.row_direction(),
                    padding: Edges::default(),
                    ..LayoutStyle::default()
                })
                .with_children(cells)
                .with_children(rest)
        })
    }
}
