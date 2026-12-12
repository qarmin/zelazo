use std::sync::Arc;

use zelazo_app::{Element, EventData, Handler, Space, ViewCx};
use zelazo_behavior::{ensure_visible, visible_rows};
use zelazo_ir::tokens::{color, typography};
use zelazo_ir::{
    Align, BORDER_WIDTH, Cursor, Dimension, Edges, EventKind, FlexDirection, LayoutStyle, Overflow, Position, Role,
    Shown, Size, State, Style,
};

use crate::rows::RowBlock;
use crate::style::{colored, list_frame, token};
use crate::table_state::{MIN_COLUMN_WIDTH, SortOrder, TableColumn, TableInput, table_key};

/// Width of the grip on a column's right edge that a drag resizes it with.
const GRIP: f32 = 7.0;
const OVERSCAN: usize = 2;

/// A table of text cells over any number of rows: only the visible rows exist as nodes, the header stays put while
/// the rows scroll and follows them sideways. The table keeps no state: widths, sort and selection come from the
/// application (see [`crate::TableState`]) and everything the user does arrives as one [`TableInput`].
pub struct Table<'a> {
    cx: &'a ViewCx,
    key: String,
    name: String,
    columns: &'a [TableColumn],
    count: usize,
    height: f32,
    selected: Option<usize>,
    sort: Option<(usize, SortOrder)>,
    reveal: Option<u64>,
    in_selection: Option<Box<dyn Fn(usize) -> bool + 'a>>,
    disabled: bool,
    rows: Rows,
}

/// The column a cell of [`Table::build_cells`] is in.
#[derive(Clone, Copy, Debug)]
pub struct CellAt<'a> {
    pub index: usize,
    pub key: &'a str,
}

/// The heights of a table's header and of each of its rows.
#[derive(Clone, Copy)]
struct Rows {
    header: f32,
    row: f32,
}

impl Rows {
    /// The row at `y` below the table's border, or `None` over the header or below the last row.
    fn at(self, y: f32, scroll_y: f64, count: usize) -> Option<usize> {
        if y < self.header {
            return None;
        }
        let row = ((f64::from(y - self.header) + scroll_y) / f64::from(self.row)).floor();
        (row >= 0.0 && row < count as f64).then_some(row as usize)
    }
}

pub fn table<'a>(
    cx: &'a ViewCx,
    key: impl Into<String>,
    name: impl Into<String>,
    columns: &'a [TableColumn],
    count: usize,
    height: f32,
) -> Table<'a> {
    Table {
        cx,
        key: key.into(),
        name: name.into(),
        columns,
        count,
        height,
        selected: None,
        sort: None,
        reveal: None,
        in_selection: None,
        disabled: false,
        rows: Rows {
            header: cx.controls().table_header,
            row: cx.controls().table_row,
        },
    }
}

/// Where the rows of a table scroll; the header reads its sideways offset.
fn body_key(key: &str) -> String {
    format!("{key}-body")
}

impl<'a> Table<'a> {
    /// A disabled table looks muted and ignores the pointer and the keys; it still scrolls.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The height of every row instead of the theme's `space.table_row`.
    #[must_use]
    pub fn row_height(mut self, height: f32) -> Self {
        self.rows.row = height;
        self
    }

    /// The height of the header instead of the theme's `space.table_header`.
    #[must_use]
    pub fn header_height(mut self, height: f32) -> Self {
        self.rows.header = height;
        self
    }

    #[must_use]
    pub fn selected(mut self, row: Option<usize>) -> Self {
        self.selected = row;
        self
    }

    /// Rows that are selected besides `selected` (the row the keys move from): the application keeps the set and
    /// grows it from the `modifiers` of `TableInput::Select`.
    #[must_use]
    pub fn selection(mut self, in_selection: impl Fn(usize) -> bool + 'a) -> Self {
        self.in_selection = Some(Box::new(in_selection));
        self
    }

    #[must_use]
    pub fn sorted(mut self, sort: Option<(usize, SortOrder)>) -> Self {
        self.sort = sort;
        self
    }

    /// Scrolls the selected row into view whenever `request` changes (see `Element::scroll_to`).
    #[must_use]
    pub fn reveal_selected(mut self, request: u64) -> Self {
        self.reveal = Some(request);
        self
    }

    fn rows_viewport(&self) -> f32 {
        (self.height - self.rows.header - 2.0 * BORDER_WIDTH).max(self.rows.row)
    }

    fn total_width(&self) -> f32 {
        self.columns.iter().map(|column| column.width).sum()
    }

    /// Left edge of every column inside the scrolled content.
    fn lefts(&self) -> Vec<f32> {
        self.columns
            .iter()
            .scan(0.0, |left, column| {
                let at = *left;
                *left += column.width;
                Some(at)
            })
            .collect()
    }

    /// `cell(row, column)` gives the text of a cell; `on_input` turns what the user did into the application's message.
    pub fn build<Msg: 'static>(
        self,
        cell: impl Fn(usize, usize) -> String,
        on_input: impl Fn(TableInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let key = self.key.clone();
        self.build_cells(
            move |row, column| {
                let text_key = format!("{key}-cell-{row}-{}-text", column.key);
                Element::text(text_key, cell(row, column.index))
            },
            on_input,
        )
    }

    /// Like [`Self::build`], with an element for each cell (an icon beside a name, a progress bar, a button) instead
    /// of text; `cell` gets the row and the column, and the keys of what it builds must be unique in the window.
    pub fn build_cells<Msg: 'static>(
        self,
        cell: impl Fn(usize, CellAt<'_>) -> Element<Msg>,
        on_input: impl Fn(TableInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let on_input: Arc<dyn Fn(TableInput) -> Msg + Send + Sync> = Arc::new(on_input);
        let scroll = self.cx.scroll(&body_key(&self.key));
        let header = self.header(scroll.x as f32, &on_input);
        let body = self.body(&cell, self.touched_row(scroll.y));
        let layout = LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Px(self.height),
            },
            padding: Edges::all(BORDER_WIDTH),
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            shrink: 0.0,
            ..LayoutStyle::default()
        };
        let pointer = self.pointer_handler(scroll.x, scroll.y, Arc::clone(&on_input));
        let (selected, count) = (self.selected, self.count);
        let page = (f64::from(self.rows_viewport()) / f64::from(self.rows.row)).floor() as usize;
        Element::new(self.key, Role::Table)
            .named(self.name)
            .state(State {
                disabled: self.disabled,
                ..State::default()
            })
            .layout(layout)
            .style(list_frame())
            .on_event(pointer, EventKind::PointerDown)
            .on_key(move |key, modifiers| match key {
                zelazo_app::Key::Enter => selected.map(|row| on_input(TableInput::Activate(row))),
                _ => table_key(key, selected, count, page).map(|row| on_input(TableInput::Select { row, modifiers })),
            })
            .child(header)
            .child(body)
    }

    /// The row under the pointer and whether a press is down on it, shown with the theme's `-hover` and `-pressed`
    /// colors; the rows themselves do not hear the pointer, the table does.
    fn touched_row(&self, scroll_y: f64) -> Option<(usize, Shown)> {
        if self.disabled {
            return None;
        }
        let (_, y) = self.cx.pointer_over(&self.key)?;
        let row = self.rows.at(y - BORDER_WIDTH, scroll_y, self.count)?;
        let shown = if self.cx.is_pressed(&self.key) {
            Shown::Pressed
        } else {
            Shown::Hovered
        };
        Some((row, shown))
    }

    /// A press anywhere on the table: a header sorts, a row is selected (a double click activates it).
    fn pointer_handler<Msg: 'static>(
        &self,
        scroll_x: f64,
        scroll_y: f64,
        on_input: Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> Handler<Msg> {
        let lefts = self.lefts();
        let widths: Vec<f32> = self.columns.iter().map(|column| column.width).collect();
        let (count, rows) = (self.count, self.rows);
        Handler::Map(Arc::new(move |data: &EventData| {
            let EventData::PointerDown(press) = data else {
                return None;
            };
            let x = f64::from(press.x - BORDER_WIDTH) + scroll_x;
            let y = press.y - BORDER_WIDTH;
            if y < rows.header {
                let column = lefts
                    .iter()
                    .zip(&widths)
                    .position(|(&left, &width)| x >= f64::from(left) && x < f64::from(left + width))?;
                return Some(on_input(TableInput::Sort(column)));
            }
            let row = rows.at(y, scroll_y, count)?;
            Some(on_input(if press.clicks >= 2 {
                TableInput::Activate(row)
            } else {
                TableInput::Select {
                    row,
                    modifiers: press.modifiers,
                }
            }))
        }))
    }

    fn header<Msg: 'static>(
        &self,
        scroll_x: f32,
        on_input: &Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> Element<Msg> {
        let mut cells = Vec::with_capacity(self.columns.len() * 2);
        for (index, (column, left)) in self.columns.iter().zip(self.lefts()).enumerate() {
            // Noto Sans has no arrows and there is no font fallback; the mono face has small triangles.
            let mark = match self.sort {
                Some((sorted, SortOrder::Ascending)) if sorted == index => Some("\u{25B2}"),
                Some((sorted, SortOrder::Descending)) if sorted == index => Some("\u{25BC}"),
                _ => None,
            };
            let mut head = self
                .cell_box(
                    format!("{}-head-{}", self.key, column.key),
                    left,
                    column.width,
                    self.rows.header,
                )
                .role(Role::ColumnHeader)
                .named(column.title.clone())
                .state(State {
                    selected: mark.is_some(),
                    ..State::default()
                })
                .child(Element::text(
                    format!("{}-title-{}", self.key, column.key),
                    column.title.clone(),
                ));
            if let Some(mark) = mark {
                head = head.child(
                    Element::text(format!("{}-sort-{}", self.key, column.key), mark)
                        .layout(LayoutStyle {
                            margin: Edges {
                                left: self.cx.space(Space::Xs),
                                ..Edges::default()
                            },
                            ..LayoutStyle::default()
                        })
                        .style(Style {
                            typography: Some(token(typography::MONO)),
                            ..Style::default()
                        }),
                );
            }
            cells.push(head);
        }
        let grips = if self.disabled { 0 } else { self.columns.len() };
        for (index, (column, left)) in self.columns.iter().zip(self.lefts()).enumerate().take(grips) {
            let (on_input, width) = (Arc::clone(on_input), column.width);
            cells.push(
                Element::container(format!("{}-resize-{}", self.key, column.key))
                    .layout(absolute(left + width - GRIP / 2.0, 0.0, GRIP, self.rows.header))
                    .cursor(Cursor::ColResize)
                    .keeps_focus()
                    .child(
                        Element::container(format!("{}-edge-{}", self.key, column.key))
                            .layout(absolute((GRIP - 1.0) / 2.0, 7.0, 1.0, self.rows.header - 14.0))
                            .style(colored(Some(color::BORDER), None)),
                    )
                    .on_drag(move |drag| {
                        on_input(TableInput::Resize {
                            column: index,
                            width: (width + drag.dx).max(MIN_COLUMN_WIDTH),
                        })
                    }),
            );
        }
        let strip = Element::container(format!("{}-header-strip", self.key))
            .layout(absolute(-scroll_x, 0.0, self.total_width() + GRIP, self.rows.header))
            .with_children(cells);
        Element::container(format!("{}-header", self.key))
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(self.rows.header),
                },
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(colored(Some(color::SURFACE_VARIANT), None))
            .child(strip)
    }

    fn body<Msg: 'static>(
        &self,
        cell: &impl Fn(usize, CellAt<'_>) -> Element<Msg>,
        touched: Option<(usize, Shown)>,
    ) -> Element<Msg> {
        let key = body_key(&self.key);
        let scroll = self.cx.scroll(&key);
        let row = f64::from(self.rows.row);
        let viewport = f64::from(self.rows_viewport());
        // Only for a new request: rebuilt after the user's wheel, the rows follow the offset, not the selection.
        let new_request = self
            .reveal
            .filter(|&request| self.cx.is_new_scroll_request(&key, request));
        let wanted = new_request.zip(self.selected).map(|(request, selected)| {
            let top = selected as f64 * row;
            (
                request,
                ensure_visible(scroll.y, top, row, self.count as f64 * row, viewport),
            )
        });
        let scroll_y = wanted.map_or(scroll.y, |(_, y)| y);
        let visible = visible_rows(self.count, row, viewport, scroll_y, OVERSCAN);
        self.cx
            .report_visible(&self.key, visible_rows(self.count, row, viewport, scroll_y, 0));
        let block = RowBlock::new(visible.start, self.rows.row).within(self.count);
        let lefts = self.lefts();
        let rows: Vec<Element<Msg>> = visible
            .map(|index| {
                let shown = touched.filter(|&(row, _)| row == index).map(|(_, shown)| shown);
                self.row(&block, index, &lefts, cell, shown)
            })
            .collect();
        let content = Element::new(format!("{}-content", self.key), Role::Group)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(self.total_width()),
                    height: Dimension::Px(self.count as f32 * self.rows.row),
                },
                min_size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Auto,
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(block.element(format!("{}-rows", self.key), rows));
        let body = Element::new(key, Role::Group)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                grow: 1.0,
                basis: Dimension::Px(0.0),
                overflow_x: Overflow::Scroll,
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .child(content);
        match wanted {
            Some((request, y)) => body.scroll_to_point(request, scroll.x, y),
            None => body,
        }
    }

    fn row<Msg: 'static>(
        &self,
        block: &RowBlock,
        index: usize,
        lefts: &[f32],
        cell: &impl Fn(usize, CellAt<'_>) -> Element<Msg>,
        shown: Option<Shown>,
    ) -> Element<Msg> {
        let selected = self.selected == Some(index) || self.in_selection.as_ref().is_some_and(|chosen| chosen(index));
        let cells = self
            .columns
            .iter()
            .zip(lefts)
            .enumerate()
            .map(|(column_index, (column, &left))| {
                let key = format!("{}-cell-{index}-{}", self.key, column.key);
                self.cell_box(key, left, column.width, self.rows.row)
                    .role(Role::Cell)
                    .child(cell(
                        index,
                        CellAt {
                            index: column_index,
                            key: &column.key,
                        },
                    ))
            });
        Element::new(format!("{}-row-{index}", self.key), Role::Row)
            .state(State {
                selected,
                ..State::default()
            })
            .layout(LayoutStyle {
                inset: Edges {
                    top: Some(block.row_top(index)),
                    left: Some(0.0),
                    right: Some(0.0),
                    bottom: None,
                },
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(self.rows.row),
                },
                position: Position::Absolute,
                overflow_x: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .style(match shown {
                Some(shown) => colored(Some(color::SURFACE), None).shown_as(shown),
                None => colored(Some(color::SURFACE), None),
            })
            .with_children(cells)
    }

    /// A clipped box with room on the sides and its text centred vertically.
    fn cell_box<Msg: 'static>(&self, key: String, left: f32, width: f32, height: f32) -> Element<Msg> {
        Element::container(key).layout(LayoutStyle {
            padding: Edges::symmetric(0.0, self.cx.space(Space::Sm)),
            align_items: Align::Center,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..absolute(left, 0.0, width, height)
        })
    }
}

fn absolute(left: f32, top: f32, width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(top),
            left: Some(left),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    }
}
