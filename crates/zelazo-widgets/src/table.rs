use std::sync::Arc;

use cells::Cells;
use columns::Place;
use levels::Levels;
use zelazo_app::{Element, ScrollOffset, Space, ViewCx};
use zelazo_behavior::MultiSelection;
use zelazo_ir::{
    Align, BORDER_WIDTH, Dimension, Edges, EventKind, Extent, FlexDirection, Justify, LayoutStyle, NodeKey, Overflow,
    Position, Role, Size, State, WritingDirection,
};
use zelazo_layout::SCROLL_BAR;

use crate::{
    cell_selection::{Cell, CellArea},
    direction::sides,
    held_parents::HeldParents,
    selection_band::Band,
    style::list_frame,
    table_column::TableColumn,
    table_input::{CellAt, SortOrder, TableInput, TableMenu},
    tooltip::with_whole_text,
};

mod band;
mod cells;
mod columns;
mod fit;
mod header;
mod header_keys;
mod input;
mod levels;
mod rows;

/// Width of the grip on a column's right edge that a drag resizes it with.
const GRIP: f32 = 7.0;
const OVERSCAN: usize = 2;

/// A table of text cells over any number of rows: only the visible rows exist as nodes, the header stays put while
/// the rows scroll and follows them sideways. The table keeps no state: widths, sort and selection come from the
/// application (see [`crate::TableState`]) and everything the user does arrives as one [`TableInput`]. The edge of a
/// column is dragged to resize it, and a double click there makes it as wide as its title and its cells in sight. A text of one line that a cell or a title is too narrow for
/// ends in an ellipsis and a hint says the whole. After the rows Tab stops once at the titles: the arrows walk them, Enter
/// sorts, an arrow with Shift moves the edge of the column and Down goes back to the rows.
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
    /// The table hears a rubber band, and this one is held.
    rubber_band: Option<Option<&'a Band>>,
    disabled: bool,
    takes_rest: bool,
    rows: Rows,
    order: Option<&'a [usize]>,
    reorderable: bool,
    hears_letters: bool,
    hears_menu: bool,
    /// The rows are the application's own, so nothing tells what of them belongs to a column.
    whole_rows: bool,
    tree: Option<Levels<'a>>,
    sticky_parents: bool,
    /// Those at the top at the offset the table is built for.
    held: HeldParents,
    cells: Option<Cells<'a>>,
    /// The selected cells, known once the table is built.
    area: CellArea,
    lines: bool,
}

/// The heights of a table's header and of each of its rows.
#[derive(Clone, Copy)]
struct Rows {
    header: f32,
    /// What the application has under the titles.
    under: f32,
    row: f32,
}

impl Rows {
    /// How high all that is over the rows is.
    fn head(self) -> f32 {
        self.header + self.under
    }

    /// The row at `y` below the table's border, or `None` over the header or below the last row.
    fn at(self, y: f32, scroll_y: f64, count: usize) -> Option<usize> {
        if y < self.head() {
            return None;
        }
        let row = ((f64::from(y - self.head()) + scroll_y) / f64::from(self.row)).floor();
        (row >= 0.0 && row < count as f64).then_some(row as usize)
    }

    /// Like [`Self::at`], with the parents that stay at the top over the rows.
    fn at_or_held(self, y: f32, scroll_y: f64, count: usize, held: &HeldParents) -> Option<usize> {
        let over = (y >= self.head()).then(|| held.at(f64::from(y - self.head()) + scroll_y));
        over.flatten().or_else(|| self.at(y, scroll_y, count))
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
        rubber_band: None,
        disabled: false,
        takes_rest: false,
        rows: Rows {
            header: cx.controls().table_header,
            under: 0.0,
            row: cx.controls().table_row,
        },
        order: None,
        reorderable: false,
        hears_letters: false,
        hears_menu: false,
        whole_rows: false,
        tree: None,
        sticky_parents: false,
        held: HeldParents::default(),
        cells: None,
        area: CellArea::default(),
        lines: false,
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

    /// A header dragged sideways takes its column along ([`TableInput::MoveColumn`]). So
    /// does an arrow with Alt on the header that has the focus ([`TableInput::PutColumn`]).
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

    /// The other button of the mouse, a long press of a finger and the menu key ask for a menu
    /// ([`TableInput::Menu`]); without it they go on to whatever is around the table.
    #[must_use]
    pub fn hears_menu(mut self, hears: bool) -> Self {
        self.hears_menu = hears;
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

    /// With [`Self::selects_many`]: a drag from the rows or from below them draws a rubber band and selects the rows it
    /// touches, with Ctrl or Shift besides what is selected; held at the edge it scrolls the rows and Escape gives it up.
    /// `band` is the one held now ([`crate::TableState::band`]), the steps arrive as [`TableInput::Band`]. A press below
    /// the rows selects nothing. A row that hears drags itself, to be carried somewhere, keeps them.
    #[must_use]
    pub fn rubber_band(mut self, band: Option<&'a Band>) -> Self {
        self.rubber_band = Some(band);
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

    /// As high as the room its column has left, like `Element::takes_rest`; the height given to [`table`] is only the
    /// first guess, for a table that was not laid out yet.
    #[must_use]
    pub fn takes_rest(mut self) -> Self {
        self.takes_rest = true;
        if let Some(size) = self.cx.size(&self.key) {
            self.height = size.height;
        }
        self
    }

    fn rows_viewport(&self) -> f32 {
        (self.height - self.rows.head() - 2.0 * BORDER_WIDTH).max(self.rows.row)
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
        self.build_cells_under(0.0, |_| None, cell, on_input)
    }

    /// Like [`Self::build_cells`], with a strip `height` high under the titles that stays put with them: `under` gives
    /// what each column has there, such as the field that filters by it. The keyboard focus coming to one that is out
    /// of sight scrolls the table sideways to it.
    pub fn build_cells_under<Msg: 'static>(
        mut self,
        height: f32,
        under: impl Fn(CellAt<'_>) -> Option<Element<Msg>>,
        cell: impl Fn(usize, CellAt<'_>) -> Element<Msg>,
        on_input: impl Fn(TableInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let on_input: Arc<dyn Fn(TableInput) -> Msg + Send + Sync> = Arc::new(on_input);
        self.rows.under = height;
        self.area = self.selected_area();
        let (shown, sight, heard) = (self.shown(), self.sight(), Arc::clone(&on_input));
        let edited = self.edited();
        let cells = move |this: &Self, row: usize, only: Option<usize>| {
            let is_edited = |column: usize| edited == Some(Cell { row, column });
            let in_sight = |place: &&Place<'_>| match (only, sight) {
                (Some(only), _) => place.index == only,
                (None, Some(sight)) => place.is_in(sight) || is_edited(place.index),
                (None, None) => true,
            };
            let (still, moving): (Vec<_>, Vec<_>) = shown.iter().filter(in_sight).partition(|place| place.frozen);
            // Those that stand still are drawn over the others.
            moving
                .into_iter()
                .chain(still)
                .map(|place| {
                    let at = CellAt {
                        index: place.index,
                        key: &place.column.key,
                    };
                    this.data_cell(place, row, cell(row, at), &heard)
                })
                .collect()
        };
        self.build_with(
            cells,
            |place| {
                under(CellAt {
                    index: place.index,
                    key: &place.column.key,
                })
            },
            &on_input,
        )
    }

    /// Like [`Self::build_cells`], with the whole content of each row in the application's hands: `row` gets the row
    /// index and gives the element that fills the row (its box, `table_row` high and as wide as the columns' sum,
    /// is the table's: it carries the selection and hover colors and the `Row` role). The header still follows the
    /// columns' widths; the row's own layout decides where its parts sit (`ViewCx::row_direction` turns it round in a
    /// right-to-left area with the header; [`Self::shown_widths`] has the widths of columns that grow), and only the visible rows are built. A double click on the edge of a column
    /// does not fit it here, since the table does not know which part of a row is in it, and the marks and the indent of
    /// a [tree](Self::tree) are the row's own.
    pub fn build_rows<Msg: 'static>(
        mut self,
        row: impl Fn(usize) -> Element<Msg>,
        on_input: impl Fn(TableInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        self.whole_rows = true;
        self.build_with(|_, index, _| vec![row(index)], |_| None, &(Arc::new(on_input) as _))
    }

    /// Where the rows are built for: on with the row they began with after all of them got another height.
    fn scroll(&self) -> ScrollOffset {
        let body = body_key(&self.key);
        let mut scroll = self.cx.scroll(body.as_str());
        if let Some(y) = self.cx.hold_equal_rows(body.as_str(), self.rows.row, true) {
            scroll.y = y;
        }
        scroll
    }

    fn build_with<Msg: 'static>(
        mut self,
        cells: impl Fn(&Self, usize, Option<usize>) -> Vec<Element<Msg>>,
        under: impl Fn(&Place<'_>) -> Option<Element<Msg>>,
        on_input: &Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> Element<Msg> {
        let body = body_key(&self.key);
        self.cx.scrolls_with_text(body.as_str());
        let scroll = self.scroll();
        self.held = self.held_parents(scroll.y);
        let fitted = self.fitted(&cells, scroll.y);
        let header = self.header(under, fitted, on_input);
        let touched = self.touched_row(scroll.y);
        let body = self.body(&cells, touched, on_input);
        let layout = LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Percent(100.0),
                height: if self.takes_rest {
                    Dimension::Auto
                } else {
                    Dimension::Px(self.height)
                },
            },
            padding: Edges::all(BORDER_WIDTH),
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            shrink: 0.0,
            ..LayoutStyle::default()
        };
        let spots = Arc::new(self.spots(scroll));
        let pointer = self.pointer_handler(Arc::clone(&spots), Arc::clone(on_input));
        let opens_menu = self.hears_menu && !self.disabled;
        let keys = self.key_handler(Arc::clone(on_input));
        let of_cells = self.cells.is_some();
        let band = self.hears_band().then(|| self.band_handler(scroll));
        let takes_rest = self.takes_rest;
        let many = self.selects_any_number() || self.in_selection.is_some() || of_cells;
        let drags = |table| self.with_cell_drag(table, &spots, on_input);
        let table = Element::new(self.key.as_str(), Role::Table)
            .named(self.name.as_str())
            .state(State {
                extent: Some(Box::new(Extent::Items {
                    count: self.count,
                    many,
                })),
                disabled: self.disabled,
                ..State::default()
            })
            .layout(layout)
            .style(list_frame())
            .on_event(pointer, EventKind::PointerDown)
            .on_key(keys)
            .child(header)
            .child(body);
        let table = with_whole_text(self.cx, self.cx.rested_text(&self.key), table);
        let table = drags(if takes_rest { table.takes_rest() } else { table });
        let table = if opens_menu {
            let on_input = Arc::clone(on_input);
            table.on_context_menu(move |press| {
                on_input(TableInput::Menu(TableMenu {
                    on: spots.at(&press),
                    column: spots.column(&press),
                    of_cells,
                    x: press.window_x,
                    y: press.window_y,
                }))
            })
        } else {
            table
        };
        match band {
            Some(band) => band::heard(table, band, on_input),
            None => table,
        }
    }

    /// A clipped box with room on the sides and its text centred vertically.
    fn cell_box<Msg: 'static>(&self, key: NodeKey, place: &Place<'_>, start: f32, height: f32) -> Element<Msg> {
        let room = self.cx.space(Space::Sm);
        let beside_bar = place.last && place.column.align == Justify::End;
        let (left, right) = sides(self.cx, room, if beside_bar { room + SCROLL_BAR } else { room });
        Element::container(key).layout(LayoutStyle {
            padding: Edges {
                left,
                right,
                ..Edges::default()
            },
            align_items: Align::Center,
            justify: place.column.align,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            direction: self.cx.row_direction(),
            ..self.placed(start, place.width, height)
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
