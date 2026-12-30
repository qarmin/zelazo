//! A table whose cells are selected and edited one by one, as in a spreadsheet.

use std::sync::Arc;

use zelazo_app::{DragMove, Element, EventData, Handler, Key, Modifiers, PointerPress};
use zelazo_behavior::ensure_visible;
use zelazo_ir::{Edges, EventKind, NodeKey, Role, Side, State, WritingDirection, tokens::color};

use super::{Table, columns::Place, header::fills, input::Spots};
use crate::{
    cell_selection::{Cell, CellArea, CellAsk, CellKeys, CellSelection, CellSpan, CellStep, EditEnd},
    direction::onward_and_back_keys,
    style::{colored, token},
    table_input::{TableInput, TableSpot},
    tree_state::typed_letter,
};

/// The border of the cell the keys go on from.
const CURSOR_WIDTH: f32 = 2.0;

type Heard<Msg> = Arc<dyn Fn(TableInput) -> Msg + Send + Sync>;

/// The cells of a table as the application selects and edits them.
#[derive(Clone, Copy)]
pub(super) struct Cells<'a> {
    pub selection: &'a CellSelection,
    pub edits: bool,
}

impl<'a> Table<'a> {
    /// Cells are selected in place of rows ([`crate::TableState::cells`]): the arrows walk them (with Ctrl to the edge,
    /// Home and End along the row, with Ctrl to the corners of the table), Shift or a drag selects a block, Ctrl+Space
    /// whole columns, Shift+Space or a press on the title of a row ([`crate::TableColumn::titles_rows`]) whole rows and Ctrl+A
    /// everything. Ctrl+C, X and V, Delete and Backspace arrive as [`TableInput::Ask`]. Tab leaves the table. With
    /// [`Self::reveal_selected`] the cursor is scrolled into view sideways too.
    #[must_use]
    pub fn selects_cells(mut self, selection: &'a CellSelection) -> Self {
        let edits = self.cells.is_some_and(|cells| cells.edits);
        self.cells = Some(Cells { selection, edits });
        if selection.returns {
            self.cx.focus_on_request(&self.key, selection.ended);
        }
        self
    }

    /// With [`Self::selects_cells`], asked after it: Enter, F2 or a double click begins an edit of the cell at the
    /// cursor, and so does a letter, which replaces its value ([`TableInput::EditCell`]). While
    /// [`CellSelection::edits`] says so of a cell, the application builds a text field there (with
    /// [`crate::FieldLook::in_cell`]); the table gives it the focus and ends the edit: Enter and Down keep the value and
    /// go down, Tab along the row, with Shift the other way, a press elsewhere keeps it and Escape gives it up.
    #[must_use]
    pub fn edits_cells(mut self, edits: bool) -> Self {
        if let Some(cells) = &mut self.cells {
            cells.edits = edits;
        }
        self
    }

    /// Thin lines between the cells.
    #[must_use]
    pub fn lines(mut self, lines: bool) -> Self {
        self.lines = lines;
        self
    }

    /// The columns whose cells can be selected, in the order they are shown.
    fn selectable(&self) -> Vec<usize> {
        let shown = self.shown();
        let cells = shown.iter().filter(|place| !place.column.titles);
        cells.map(|place| place.index).collect()
    }

    /// The cell with the field that is typed in: it is built also out of sight, or the field would lose the focus.
    pub(super) fn edited(&self) -> Option<Cell> {
        let edited = self.cells?.selection.edited()?;
        (edited.row < self.count).then_some(edited)
    }

    pub(super) fn selected_area(&self) -> CellArea {
        self.cells.map_or_else(CellArea::default, |cells| {
            cells.selection.area(self.count, &self.selectable())
        })
    }

    /// Where the rows scroll sideways to so that the cursor shows beside the columns that stand still.
    pub(super) fn revealed_x(&self, x: f64) -> Option<f64> {
        let selection = self.cells?.selection;
        if selection.span() == CellSpan::Rows {
            return None;
        }
        let cursor = selection.cursor()?;
        let shown = self.shown();
        let place = shown.iter().find(|place| place.index == cursor.column)?;
        let view = f64::from(self.cx.viewport(super::body_key(&self.key).as_str())?.width);
        let still = f64::from(self.still_width());
        if place.frozen || view <= still {
            return None;
        }
        let content = f64::from(self.total_width());
        let from_start = |x: f64| match self.cx.direction() {
            WritingDirection::Ltr => x,
            WritingDirection::Rtl => (content - view - x).max(0.0),
        };
        let (start, width) = (f64::from(place.start) - still, f64::from(place.width));
        Some(from_start(ensure_visible(
            from_start(x),
            start,
            width,
            content - still,
            view - still,
        )))
    }

    /// The cell of a row with what the application built for it.
    pub(super) fn data_cell<Msg: 'static>(
        &self,
        place: &Place<'_>,
        row: usize,
        content: Element<Msg>,
        on_input: &Heard<Msg>,
    ) -> Element<Msg> {
        let key = NodeKey::formatted(format_args!("{}-cell-{row}-{}", self.key, place.column.key));
        let cell = self.cell_box(key, place, place.at, self.rows.row).role(Role::Cell);
        let cell = self.with_mark(cell, place, row);
        if self.cells.is_none() && !self.lines && !place.frozen {
            return cell.child(content);
        }
        let at = Cell {
            row,
            column: place.index,
        };
        let selection = self.cells.map(|cells| cells.selection);
        let edited = selection.is_some_and(|selection| selection.edited() == Some(at));
        let selected = !place.column.titles && self.area.contains(at);
        let cursor = selected && selection.is_some_and(|selection| selection.cursor() == Some(at));
        let mut style = colored(None, None);
        if place.column.titles {
            let marked = self.area.rows.contains(&row) && !self.area.columns.is_empty();
            let letters = if marked {
                color::ON_SURFACE
            } else {
                color::ON_SURFACE_MUTED
            };
            style = colored(Some(color::SURFACE_VARIANT), Some(letters));
        } else if selected || place.frozen {
            style.fill = Some(token(color::SURFACE));
        }
        if place.frozen {
            style = style.part();
        }
        if cursor {
            let focused = edited || self.cx.focused().is_some_and(|focused| focused.key == self.key);
            let ring = if focused {
                color::FOCUS_RING
            } else {
                color::ON_SURFACE_MUTED
            };
            style.border = Some(token(ring));
            style = style.border_width(CURSOR_WIDTH);
        } else if self.lines {
            style.border = Some(token(color::BORDER));
            style = match self.cx.direction() {
                WritingDirection::Ltr => style.border_sides(Side::Right, Side::Bottom),
                WritingDirection::Rtl => style.border_sides(Side::Bottom, Side::Left),
            };
        }
        let cell = cell.style(style);
        if edited {
            return self.editor(cell, content, on_input);
        }
        cell.state(State {
            selected,
            current: cursor,
            ..State::default()
        })
        .child(content)
    }

    /// The field in the edited cell: it has the focus and the whole cell, and its end is the table's to tell.
    fn editor<Msg: 'static>(&self, cell: Element<Msg>, field: Element<Msg>, on_input: &Heard<Msg>) -> Element<Msg> {
        let key = field.node().key.clone();
        self.cx.focus_on_show(key.as_str());
        if self.cells.is_some_and(|cells| cells.selection.selects_value()) {
            self.cx.select_on_show(key.as_str());
        }
        let keys = self.cell_keys();
        let ends = Arc::clone(on_input);
        let field = fills(field)
            .on_key(move |key, modifiers| editor_key(&keys, key, modifiers).map(|end| ends(TableInput::EndEdit(end))))
            .on_blur(on_input(TableInput::EndEdit(EditEnd {
                keep: true,
                then: None,
                by_key: false,
            })));
        cell.map_node(|mut node| {
            node.layout.padding = Edges::default();
            node
        })
        .child(field)
    }

    fn cell_keys(&self) -> CellKeys {
        let (onward, back) = onward_and_back_keys(self.cx);
        CellKeys {
            cursor: self.cells.and_then(|cells| cells.selection.cursor()),
            count: self.count,
            page: (f64::from(self.rows_viewport()) / f64::from(self.rows.row)).floor() as usize,
            columns: self.selectable(),
            onward,
            back,
        }
    }

    /// What a key does to the cells; `None` where rows are selected.
    pub(super) fn cell_key_handler(
        &self,
    ) -> Option<impl Fn(Key, Modifiers) -> Option<TableInput> + Send + Sync + use<>> {
        let Cells { selection, edits } = self.cells?;
        let (keys, editing) = (self.cell_keys(), selection.edited().is_some());
        Some(move |key, modifiers: Modifiers| {
            if editing {
                return editor_key(&keys, key, modifiers).map(TableInput::EndEdit);
            }
            if let Some(input) = asked(&keys, key, modifiers) {
                return Some(input);
            }
            if let Some(step) = keys.step(key, modifiers) {
                return Some(TableInput::Cell(step));
            }
            let cell = keys.beside(0, 0)?;
            match key {
                Key::Enter | Key::F(2) if edits => Some(TableInput::EditCell { cell, typed: None }),
                Key::Enter => Some(TableInput::Activate(cell.row)),
                _ if edits => {
                    let typed = Some(typed_letter(key, modifiers)?);
                    Some(TableInput::EditCell { cell, typed })
                }
                _ => None,
            }
        })
    }

    /// What a press on a row does to the cells; `None` where rows are selected.
    pub(super) fn cell_press_handler(
        &self,
        spots: Arc<Spots>,
    ) -> Option<impl Fn(&PointerPress) -> Option<TableInput> + Send + Sync + use<>> {
        let edits = self.cells?.edits;
        let titles = self.titles_column();
        let columns = self.selectable();
        let last_row = self.count.checked_sub(1);
        Some(move |press: &PointerPress| {
            let column = spots.column(press);
            let on_titles = column.is_some() && column == titles;
            let first = *columns.first()?;
            let extends = press.modifiers.shift;
            match spots.at(press) {
                TableSpot::Header(_) if on_titles => {
                    let last = Cell {
                        row: last_row?,
                        column: *columns.last()?,
                    };
                    let first = Cell { row: 0, column: first };
                    Some(TableInput::AllCells { first, last })
                }
                TableSpot::Header(_) | TableSpot::Blank => None,
                TableSpot::Row(row) if on_titles => Some(TableInput::Cell(CellStep {
                    to: Cell { row, column: first },
                    extends,
                    span: Some(CellSpan::Rows),
                })),
                TableSpot::Row(row) => {
                    let cell = Cell { row, column: column? };
                    Some(match press.clicks {
                        2 if edits && !extends => TableInput::EditCell { cell, typed: None },
                        2 if !extends => TableInput::Activate(row),
                        _ => TableInput::Cell(CellStep {
                            extends,
                            ..CellStep::only(cell)
                        }),
                    })
                }
            }
        })
    }

    /// The column with the titles of the rows, if one is shown.
    pub(super) fn titles_column(&self) -> Option<usize> {
        let shown = self.shown();
        shown.iter().find(|place| place.column.titles).map(|place| place.index)
    }

    /// A drag over the cells selects the block from where it began.
    pub(super) fn with_cell_drag<Msg: 'static>(
        &self,
        table: Element<Msg>,
        spots: &Arc<Spots>,
        on_input: &Heard<Msg>,
    ) -> Element<Msg> {
        let Some(cells) = self.cells.filter(|_| !self.disabled) else {
            return table;
        };
        let (spots, on_input) = (Arc::clone(spots), Arc::clone(on_input));
        let (cursor, columns) = (cells.selection.cursor(), self.selectable());
        let step = move |data: &EventData| {
            let EventData::Drag(drag) = data else {
                return None;
            };
            let to = spots.nearest_cell(drag.x, drag.y, &columns)?;
            let begins = drag.started.then(|| spots.is_row(began(drag)));
            (begins.is_some() || cursor != Some(to)).then(|| on_input(TableInput::DragCells { to, begins }))
        };
        table
            .on_event(Handler::Map(Arc::new(step)), EventKind::Drag)
            .drag_scrolls_at_edges()
            .drag_yields_to_scroll()
    }
}

/// Where the button went down, told by the first step of a drag.
fn began(drag: &DragMove) -> f32 {
    drag.y - drag.dy
}

/// The keys that ask something of the application.
fn asked(keys: &CellKeys, key: Key, modifiers: Modifiers) -> Option<TableInput> {
    let ctrl = modifiers.ctrl && !modifiers.is_command() && !modifiers.shift;
    let ask = match key {
        Key::Char('c' | 'C') if ctrl => CellAsk::Copy,
        Key::Char('x' | 'X') if ctrl => CellAsk::Cut,
        Key::Char('v' | 'V') if ctrl => CellAsk::Paste,
        Key::Char('a' | 'A') if ctrl => {
            let first = Cell {
                row: 0,
                column: *keys.columns.first()?,
            };
            let last = Cell {
                row: keys.count.checked_sub(1)?,
                column: *keys.columns.last()?,
            };
            return Some(TableInput::AllCells { first, last });
        }
        Key::Delete | Key::Backspace if modifiers == Modifiers::NONE => CellAsk::Clear,
        _ => return None,
    };
    keys.cursor.map(|_| TableInput::Ask(ask))
}

/// What a key does to the field in an edited cell; the others are the field's own.
fn editor_key(keys: &CellKeys, key: Key, modifiers: Modifiers) -> Option<EditEnd> {
    if modifiers.ctrl || modifiers.is_command() {
        return None;
    }
    let back = if modifiers.shift { -1 } else { 1 };
    let (down, along) = match key {
        Key::Enter => (back, 0),
        Key::Tab => (0, back),
        Key::Down => (1, 0),
        Key::Up => (-1, 0),
        Key::Escape => (0, 0),
        _ => return None,
    };
    Some(EditEnd {
        keep: key != Key::Escape,
        then: keys.beside(down, along),
        by_key: true,
    })
}
