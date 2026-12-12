use zelazo_app::{Element, ViewCx};
use zelazo_behavior::{ensure_visible, max_offset};
use zelazo_ir::{BORDER_WIDTH, Dimension, Edges, FlexDirection, LayoutStyle, Role, Size};

use crate::virtual_list::{VirtualList, virtual_list};

/// A scrolling grid of equal cells of which only the visible rows of cells exist as nodes, such as a wall of thumbnails:
/// a `virtual_list` whose rows hold as many cells as the laid out width fits, at least `min_cell_width` wide, widened
/// to share the row. The application keeps no scroll state; `scroll_to_item` brings a cell into view and
/// `Element::on_visible` on the built grid reports the cells in view. The arrow keys are `GridSelection`, with the
/// `columns` of this grid. A cell is keyed `{key}-cell-{index}` and a row `{key}-row-{index}`.
pub struct VirtualGrid {
    key: String,
    count: usize,
    columns: usize,
    cell_height: f32,
    list: VirtualList,
    cx: ViewCx,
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
        cell_height,
        list,
        cx: cx.clone(),
    }
}

impl VirtualGrid {
    /// How many cells a row holds with the width of the last layout: what the arrow keys of `GridSelection` need.
    pub fn columns(&self) -> usize {
        self.columns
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
        let Self {
            key,
            count,
            columns,
            cell_height,
            list,
            ..
        } = self;
        list.build(|row| {
            let first = row * columns;
            let cells = (first..(first + columns).min(count)).map(|index| {
                Element::new(format!("{key}-cell-{index}"), Role::Group)
                    .layout(LayoutStyle {
                        grow: 1.0,
                        shrink: 0.0,
                        basis: Dimension::Px(0.0),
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
                    direction: FlexDirection::Row,
                    padding: Edges::default(),
                    ..LayoutStyle::default()
                })
                .with_children(cells)
        })
    }
}
