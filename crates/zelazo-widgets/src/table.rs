use std::sync::Arc;

use zelazo_app::{Element, Space, ViewCx};
use zelazo_behavior::{MultiSelection, ensure_visible, visible_rows};
use zelazo_ir::{
    Align, BORDER_WIDTH, Dimension, Edges, EventKind, Extent, FlexDirection, LayoutStyle, NodeKey, Overflow, Position,
    Role, Shown, Size, State, WritingDirection, tokens::color,
};

use crate::{
    direction::sides,
    rows::RowBlock,
    style::{colored, list_frame},
    table_state::{CellAt, SortOrder, TableColumn, TableInput},
};

mod fit;
mod header;
mod input;

/// Width of the grip on a column's right edge that a drag resizes it with.
const GRIP: f32 = 7.0;
const OVERSCAN: usize = 2;

/// A table of text cells over any number of rows: only the visible rows exist as nodes, the header stays put while
/// the rows scroll and follows them sideways. The table keeps no state: widths, sort and selection come from the
/// application (see [`crate::TableState`]) and everything the user does arrives as one [`TableInput`]. The edge of a
/// column is dragged to resize it, and a double click there makes it as wide as its title and its cells in sight.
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
    chosen: Option<&'a MultiSelection>,
    disabled: bool,
    rows: Rows,
    order: Option<&'a [usize]>,
    reorderable: bool,
    hears_letters: bool,
    /// The rows are the application's own, so nothing tells what of them belongs to a column.
    whole_rows: bool,
}

/// A column where it is shown.
struct Place<'a> {
    /// Its place in the columns of the application.
    index: usize,
    column: &'a TableColumn,
    /// How far it begins from the edge the text runs from, inside the scrolled content.
    start: f32,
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
        chosen: None,
        disabled: false,
        rows: Rows {
            header: cx.controls().table_header,
            row: cx.controls().table_row,
        },
        order: None,
        reorderable: false,
        hears_letters: false,
        whole_rows: false,
    }
}

/// Where the rows of a table scroll; the header reads its sideways offset.
fn body_key(key: &str) -> NodeKey {
    NodeKey::joined(key, "-body")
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

    /// Which columns are shown and in what order, by their places in the columns given (`TableState::order`). The
    /// indexes in [`TableInput`], `sorted` and the cells stay those of the columns given, whatever the order.
    #[must_use]
    pub fn order(mut self, order: &'a [usize]) -> Self {
        self.order = Some(order);
        self
    }

    /// A header dragged sideways takes its column along ([`TableInput::MoveColumn`]). A press on a header then sorts
    /// when it is let go and not when it goes down.
    #[must_use]
    pub fn reorderable(mut self, reorderable: bool) -> Self {
        self.reorderable = reorderable;
        self
    }

    /// Letters go to a row by its name, as in a file manager ([`TableInput::Letter`]); without it they go on to
    /// whatever is around the table.
    #[must_use]
    pub fn hears_letters(mut self, hears: bool) -> Self {
        self.hears_letters = hears;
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

    /// Any number of rows can be selected, as in a file manager, and these are (`TableState::chosen`): a press or an
    /// arrow selects one, with Shift the rows from the last one, with Ctrl a press changes one row and an arrow only
    /// moves the cursor, Space selects at it, Ctrl+A selects all and Ctrl+Shift+A none. All of them arrive as
    /// [`TableInput::Choose`]. It takes the place of `selected` and `selection`.
    #[must_use]
    pub fn selects_many(mut self, chosen: &'a MultiSelection) -> Self {
        self.selected = chosen.cursor();
        self.chosen = Some(chosen);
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

    /// Says what the table shows, so that each content keeps the place it was scrolled to (see `ViewCx::scroll_place`).
    #[must_use]
    pub fn scroll_place(self, name: impl Into<String>) -> Self {
        self.cx.scroll_place(body_key(&self.key).as_str(), name);
        self
    }

    fn rows_viewport(&self) -> f32 {
        (self.height - self.rows.header - 2.0 * BORDER_WIDTH).max(self.rows.row)
    }

    fn total_width(&self) -> f32 {
        self.shown()
            .last()
            .map_or(0.0, |place| place.start + place.column.width)
    }

    /// The columns from the first shown to the last.
    fn shown(&self) -> Vec<Place<'a>> {
        let columns = self.columns;
        let count = self.order.map_or(columns.len(), <[usize]>::len);
        let index_at = |place: usize| self.order.map_or(Some(place), |order| order.get(place).copied());
        (0..count)
            .filter_map(index_at)
            .filter_map(|index| Some((index, columns.get(index)?)))
            .scan(0.0, |end, (index, column)| {
                let start = *end;
                *end += column.width;
                Some(Place { index, column, start })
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
                let text_key = NodeKey::formatted(format_args!("{key}-cell-{row}-{}-text", column.key));
                Element::text(text_key, cell(row, column.index)).ellipsis()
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
        let shown = self.shown();
        let cells = move |this: &Self, index: usize| {
            shown
                .iter()
                .map(|place| {
                    let column = place.column;
                    let key = NodeKey::formatted(format_args!("{}-cell-{index}-{}", this.key, column.key));
                    this.cell_box(key, place.start, column.width, this.rows.row)
                        .role(Role::Cell)
                        .child(cell(
                            index,
                            CellAt {
                                index: place.index,
                                key: &column.key,
                            },
                        ))
                })
                .collect()
        };
        self.build_with(cells, on_input)
    }

    /// Like [`Self::build_cells`], with the whole content of each row in the application's hands: `row` gets the row
    /// index and gives the element that fills the row (its box, `table_row` high and as wide as the columns' sum,
    /// is the table's: it carries the selection and hover colors and the `Row` role). The header still follows the
    /// columns' widths; the row's own layout decides where its parts sit (`ViewCx::row_direction` turns it round in a
    /// right-to-left area with the header), and only the visible rows are built. A double click on the edge of a column
    /// does not fit it here, since the table does not know which part of a row is in it.
    pub fn build_rows<Msg: 'static>(
        mut self,
        row: impl Fn(usize) -> Element<Msg>,
        on_input: impl Fn(TableInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        self.whole_rows = true;
        self.build_with(|_, index| vec![row(index)], on_input)
    }

    fn build_with<Msg: 'static>(
        self,
        cells: impl Fn(&Self, usize) -> Vec<Element<Msg>>,
        on_input: impl Fn(TableInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let on_input: Arc<dyn Fn(TableInput) -> Msg + Send + Sync> = Arc::new(on_input);
        let body = body_key(&self.key);
        self.cx.scrolls_with_text(body.as_str());
        let scroll = self.cx.scroll(body.as_str());
        let fitted = self.fitted(&cells, scroll.y);
        let header = self.header(scroll.x as f32, fitted, &on_input);
        let body = self.body(&cells, self.touched_row(scroll.y));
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
        let keys = self.key_handler(Arc::clone(&on_input));
        Element::new(self.key, Role::Table)
            .named(self.name)
            .state(State {
                extent: Some(Box::new(Extent::Items {
                    count: self.count,
                    many: self.chosen.is_some() || self.in_selection.is_some(),
                })),
                disabled: self.disabled,
                ..State::default()
            })
            .layout(layout)
            .style(list_frame())
            .on_event(pointer, EventKind::PointerDown)
            .on_key(keys)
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

    fn body<Msg: 'static>(
        &self,
        cells: &impl Fn(&Self, usize) -> Vec<Element<Msg>>,
        touched: Option<(usize, Shown)>,
    ) -> Element<Msg> {
        let key = body_key(&self.key);
        let scroll = self.cx.scroll(key.as_str());
        let row = f64::from(self.rows.row);
        let viewport = f64::from(self.rows_viewport());
        // Only for a new request: rebuilt after the user's wheel, the rows follow the offset, not the selection.
        let new_request = self
            .reveal
            .filter(|&request| self.cx.is_new_scroll_request(key.as_str(), request));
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
        let rows: Vec<Element<Msg>> = visible
            .map(|index| {
                let shown = touched.filter(|&(row, _)| row == index).map(|(_, shown)| shown);
                self.row(&block, index, cells, shown)
            })
            .collect();
        let content = Element::new(NodeKey::joined(&self.key, "-content"), Role::Group)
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
            .child(block.element(NodeKey::joined(&self.key, "-rows"), rows));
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
            Some((request, y)) => body.scroll_to(request, y),
            None => body,
        }
    }

    fn row<Msg: 'static>(
        &self,
        block: &RowBlock,
        index: usize,
        cells: &impl Fn(&Self, usize) -> Vec<Element<Msg>>,
        shown: Option<Shown>,
    ) -> Element<Msg> {
        let selected = match self.chosen {
            Some(chosen) => chosen.contains(index),
            None => self.selected == Some(index) || self.in_selection.as_ref().is_some_and(|chosen| chosen(index)),
        };
        let mut style = colored(Some(color::SURFACE), None);
        style.border = self.shows_cursor_at(index).then(|| color::FOCUS_RING.into());
        Element::new(NodeKey::formatted(format_args!("{}-row-{index}", self.key)), Role::Row)
            .state(State {
                selected,
                current: self.chosen.is_some_and(|chosen| chosen.cursor() == Some(index)),
                extent: Some(Box::new(Extent::Item(index))),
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
                direction: self.cx.row_direction(),
                overflow_x: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .style(match shown {
                Some(shown) => style.shown_as(shown),
                None => style,
            })
            .with_children(cells(self, index))
    }

    /// Whether the row the keys go on from needs a mark of its own: a row selected alone is seen without one.
    fn shows_cursor_at(&self, index: usize) -> bool {
        self.chosen.is_some_and(|chosen| {
            chosen.cursor() == Some(index)
                && !(chosen.len() == 1 && chosen.contains(index))
                && self.cx.focused().is_some_and(|focused| focused.key == self.key)
        })
    }

    /// A clipped box with room on the sides and its text centred vertically.
    fn cell_box<Msg: 'static>(&self, key: NodeKey, start: f32, width: f32, height: f32) -> Element<Msg> {
        Element::container(key).layout(LayoutStyle {
            padding: Edges::symmetric(0.0, self.cx.space(Space::Sm)),
            align_items: Align::Center,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            direction: self.cx.row_direction(),
            ..self.placed(start, width, height)
        })
    }

    /// A box `start` units from the edge the text runs from.
    fn placed(&self, start: f32, width: f32, height: f32) -> LayoutStyle {
        let (left, right) = sides(self.cx, Some(start), None);
        LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(0.0),
                left,
                right,
                bottom: None,
            },
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(height),
            },
            ..LayoutStyle::default()
        }
    }

    /// How wide the scrolled content is where the columns run from its right edge; `None` where they run from the left.
    fn content_width_from_right(&self) -> Option<f32> {
        (self.cx.direction() == WritingDirection::Rtl).then(|| {
            let body = self.cx.viewport(body_key(&self.key).as_str());
            self.total_width().max(body.map_or(0.0, |body| body.width))
        })
    }
}
