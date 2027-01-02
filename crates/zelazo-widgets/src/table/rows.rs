//! The rows of a table: the ones in sight, where they are scrolled to, and how each of them looks.

use std::sync::Arc;

use zelazo_app::{Element, ScrollOffset};
use zelazo_behavior::visible_rows;
use zelazo_ir::{
    Dimension, Edges, Extent, FlexDirection, LayoutStyle, NodeKey, Overflow, Position, Role, Shown, Size, State, Token,
    tokens::color,
};
use zelazo_layout::{SCROLL_BAR_MARGIN, SCROLL_BAR_THICKNESS, ScrollBarLook};

use super::{OVERSCAN, Table, body_key};
use crate::{
    cell_selection::CellSpan,
    held_parents::{RowsInView, covered_by},
    held_rows::hold_named_rows,
    rows::{RowBlock, content_height, scrolled_height},
    selection_band::band_among_rows,
    style::colored,
    table_input::{SortOrder, TableInput},
};

/// Where a request scrolls the rows to; sideways only for a cell that is to show.
#[derive(Clone, Copy)]
pub(super) struct NewPlace {
    request: u64,
    pub x: Option<f64>,
    y: f64,
}

impl<'a> Table<'a> {
    /// Rows that come or go above the ones in view leave those where they are, and the offset goes on by what came (see
    /// [`crate::VirtualList::keep_rows_in_view`]); `name` tells the rows apart, as the id of a record does. At the very
    /// start new rows show. Another order ([`Self::sorted`]) is shown from the same offset on.
    #[must_use]
    pub fn keep_rows_in_view(mut self, name: impl Fn(usize) -> String + 'a) -> Self {
        self.row_name = Some(Box::new(name));
        self
    }
}

impl Table<'_> {
    /// Where the rows are built for: on with the row they began with after all of them got another height, or after others
    /// came above it.
    pub(super) fn scroll(&self) -> ScrollOffset {
        *self.scrolled.get_or_init(|| {
            let body = body_key(&self.key);
            let mut scroll = self.cx.scroll(body.as_str());
            if let Some(name) = &self.row_name {
                let view = (self.rows_in_view(), OVERSCAN);
                scroll.y = hold_named_rows(self.cx, body.as_str(), view, self.arranged(), name);
            } else if let Some(y) = self.cx.hold_equal_rows(body.as_str(), self.rows.row, true) {
                scroll.y = y;
            }
            scroll
        })
    }

    /// The order of the rows as a number.
    fn arranged(&self) -> u64 {
        self.sort.map_or(0, |(column, order)| {
            1 + 2 * column as u64 + u64::from(order == SortOrder::Descending)
        })
    }

    /// Where a new request to show what is selected scrolls the rows to. Only for a new one: rebuilt after the user's
    /// wheel, the rows follow the offset, not the selection.
    pub(super) fn new_place(&self) -> Option<NewPlace> {
        let key = body_key(&self.key);
        let request = self
            .reveal
            .filter(|&request| self.cx.is_new_scroll_request(key.as_str(), request))?;
        // Met also with nothing selected: a row selected later for a menu is not to be scrolled to by an old request.
        let scroll = self.scroll();
        let selected = match self.cells {
            Some(cells) if cells.selection.span() == CellSpan::Columns => None,
            Some(cells) => cells.selection.cursor().map(|cell| cell.row),
            None => self.selected,
        };
        let view = self.rows_in_view();
        let y = selected.map_or(scroll.y, |row| view.showing(scroll.y, row, self.sticky_levels()));
        let x = self.revealed_x(scroll.x);
        Some(NewPlace { request, x, y })
    }

    pub(super) fn rows_in_view(&self) -> RowsInView {
        RowsInView {
            row: f64::from(self.rows.row),
            count: self.count,
            viewport: f64::from(self.rows_viewport() - self.room_for_bar()),
        }
    }

    /// What the scroll bar under the rows takes where the columns are wider than the table: the last row ends above it.
    fn room_for_bar(&self) -> f32 {
        let body = self.cx.viewport(body_key(&self.key).as_str());
        if body.is_none_or(|body| self.total_width() <= body.width) {
            return 0.0;
        }
        let theme = self.cx.theme();
        let look = ScrollBarLook::default();
        let space = |name, fallback| theme.optional_space(&Token::new(name)).unwrap_or(fallback);
        let thickness = space(SCROLL_BAR_THICKNESS, look.thickness);
        if thickness > 0.0 {
            thickness + 2.0 * space(SCROLL_BAR_MARGIN, look.margin)
        } else {
            0.0
        }
    }

    pub(super) fn body<Msg: 'static>(
        &self,
        cells: &impl Fn(&Self, usize, Option<usize>) -> Vec<Element<Msg>>,
        touched: Option<(usize, Shown)>,
        on_input: &Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> Element<Msg> {
        let key = body_key(&self.key);
        let scroll = self.scroll();
        let row = f64::from(self.rows.row);
        let viewport = f64::from(self.rows_viewport());
        let wanted = self.new_place();
        let scroll_y = wanted.map_or(scroll.y, |to| to.y);
        let visible = visible_rows(self.count, row, viewport, scroll_y, OVERSCAN);
        self.cx
            .report_visible(&self.key, visible_rows(self.count, row, viewport, scroll_y, 0));
        let block = RowBlock::new(visible.start, self.rows.row).within(self.count);
        let built = visible.len();
        let edited = (self.edited().map(|cell| cell.row)).filter(|row| !visible.contains(row));
        let held = wanted.map_or_else(|| self.held.clone(), |to| self.held_parents(to.y));
        let flowing = visible.chain(edited).filter(|index| held.get(*index).is_none());
        let places = flowing.map(|index| (index, block.place(index as f64 * row)));
        let (view, levels) = (self.rows_in_view(), self.sticky_levels());
        let mut rows: Vec<Element<Msg>> = places
            .chain((held.painted()).map(|parent| (parent.row, block.place(parent.top))))
            .map(|(index, top)| {
                let shown = touched.filter(|&(row, _)| row == index).map(|(_, shown)| shown);
                let covered = view.parents_over(index, levels);
                self.row((index, top), cells, shown, on_input, held.get(index).is_some())
                    .map_node(|mut node| {
                        node.covered_above = covered_by(covered, 0.0);
                        node
                    })
            })
            .collect();
        rows.extend(self.held_band().map(|band| {
            let laid = self.cx.viewport(key.as_str()).map_or(0.0, |body| body.width);
            let view = (laid.max(self.total_width()), self.rows_viewport());
            let key = format!("{}-band", self.key);
            band_among_rows(key, band, &block, (0.0, scroll_y), view, self.count as f64 * row)
        }));
        let scrolled = self.count as f64 * row + f64::from(self.room_for_bar());
        let content = Element::new(NodeKey::joined(&self.key, "-content"), Role::Group)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(self.total_width()),
                    // With no rows the titles still scroll sideways.
                    height: Dimension::Px(content_height(scrolled).max(1.0)),
                },
                min_size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Auto,
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(block.element_of_rows(NodeKey::joined(&self.key, "-rows"), rows, built));
        let body = Element::new(key, Role::Group)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                grow: 1.0,
                basis: Dimension::Px(0.0),
                overflow_x: Overflow::Scroll,
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default().with_scrolled_height(scrolled_height(scrolled, 0.0))
            })
            .child(content);
        match wanted {
            Some(NewPlace { request, x: Some(x), y }) => body.scroll_to_point(request, x, y),
            Some(NewPlace { request, y, .. }) => body.scroll_to(request, y),
            None => body,
        }
    }

    fn row<Msg: 'static>(
        &self,
        (index, top): (usize, f32),
        cells: &impl Fn(&Self, usize, Option<usize>) -> Vec<Element<Msg>>,
        shown: Option<Shown>,
        on_input: &Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
        held: bool,
    ) -> Element<Msg> {
        let selected = self.is_selected(index);
        let level = self.tree.and_then(|tree| tree.rows.get(index));
        let mut style = colored(Some(color::SURFACE), None);
        style.border = if self.drops.under == Some(Some(index)) {
            Some(color::ACCENT.into())
        } else {
            self.shows_cursor_at(index).then(|| color::FOCUS_RING.into())
        };
        let row = Element::new(NodeKey::formatted(format_args!("{}-row-{index}", self.key)), Role::Row)
            .state(State {
                selected,
                current: self.selects_any_number() && self.selected == Some(index),
                expanded: level.filter(|row| row.has_children).map(|row| row.expanded),
                extent: Some(Box::new(match level {
                    Some(row) => Extent::Branch {
                        at: index,
                        level: row.depth,
                    },
                    None => Extent::Item(index),
                })),
                ..State::default()
            })
            .layout(LayoutStyle {
                inset: Edges {
                    top: Some(top),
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
            .with_children(cells(self, index, None));
        let Some(level) = level.filter(|level| level.has_children && !self.disabled) else {
            return row;
        };
        let toggle = || {
            on_input(if held {
                TableInput::CloseHeld(index)
            } else {
                TableInput::Toggle(index)
            })
        };
        let row = row.on_expand(toggle());
        if level.expanded {
            row
        } else {
            row.on_drag_rest(toggle())
        }
    }

    pub(super) fn is_selected(&self, index: usize) -> bool {
        if let Some(chosen) = self.chosen {
            return chosen.contains(index);
        }
        if let Some((tree, chosen)) = self.tree.and_then(|tree| Some((tree, tree.chosen?))) {
            return tree.rows.get(index).is_some_and(|row| chosen.contains(&row.id));
        }
        self.selected == Some(index) || self.in_selection.as_ref().is_some_and(|chosen| chosen(index))
    }

    /// Whether the row the keys go on from needs a mark of its own: a row selected alone is seen without one.
    fn shows_cursor_at(&self, index: usize) -> bool {
        let selected = match (self.chosen, self.tree.and_then(|tree| tree.chosen)) {
            (Some(chosen), _) => chosen.len(),
            (None, Some(chosen)) => chosen.len(),
            (None, None) => return false,
        };
        self.selected == Some(index) && !(selected == 1 && self.is_selected(index)) && self.cx.is_focused(&self.key)
    }
}
