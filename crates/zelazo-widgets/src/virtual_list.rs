use std::{fmt::Display, sync::Arc};

use zelazo_app::{Element, ViewCx};
use zelazo_behavior::{ensure_visible, max_offset, visible_rows};
use zelazo_ir::{
    BORDER_WIDTH, Dimension, Edges, Extent, FlexDirection, LayoutStyle, NodeKey, Overflow, Position, Role, Size, State,
    Style, key_part,
    tokens::{color, motion, radius},
};

mod hold;
mod measured;
mod sticky;

use crate::{
    fill::Height,
    list_many::{Carries, Hears, ItemPlaces, ListInput, ListState, Many},
    list_marks::{GAP_LINE, Marks, gap_line},
    row_drop::TakesOn,
    row_heights::RowHeights,
    rows::{RowBlock, content_height, scrolled_height},
    selection_band::band_among_rows,
    sticky_rows::StickyRows,
    style::{boxed, token},
    tooltip::with_whole_text,
};

/// A scrolling list of uniform rows of which only the visible ones exist as nodes: the view reads the scroll offset
/// from the framework (`ViewCx::scroll`), so the application keeps no scroll state and a million rows cost as much as
/// twenty. It fills its parent and shows as many rows as its laid out height holds (`ViewCx::viewport`); `height` fixes
/// the height instead. Scroll it from code with `scroll_to`; `Element::on_visible` on the built list hears which rows
/// are in view. A text of its rows that ends in an ellipsis has a hint with the whole of it.
pub struct VirtualList<'a> {
    key: String,
    name: String,
    count: usize,
    row_height: f32,
    /// The rows are at least this wide, however narrow the list is.
    row_width: Option<f32>,
    height: Height,
    /// Where the rows are built for when not where the list is scrolled to: a request of this build, the kept end.
    goes_to: Option<f64>,
    keep_at_end: Option<u64>,
    holds_rows: bool,
    hears: Hears,
    pub(crate) takes_on: Option<TakesOn<'a>>,
    overscan: usize,
    reveal: Option<(u64, f64)>,
    /// The last `scroll_to_row`: with `measure_rows` where the row is turns out only while the list is built.
    reveal_row: Option<(u64, usize)>,
    /// `row_height` is a guess and the height of each row comes from its content.
    measures: bool,
    /// Whether rows glide to a new place (`build_keyed`); they do not where all of them wrap anew.
    glides: bool,
    /// Items per row and in all, when a row holds several items (`virtual_grid`): `on_visible` then counts items.
    items: Option<(usize, usize)>,
    /// Rows of different heights; `row_height` then only sizes the list when it fills an unsized parent.
    heights: Option<RowHeights>,
    /// The rows that stay at the top while their group is in sight.
    sticky: Option<StickyRows>,
    cx: ViewCx,
}

pub fn virtual_list<'a>(
    cx: &ViewCx,
    key: impl Into<String>,
    name: impl Into<String>,
    count: usize,
    row_height: f32,
) -> VirtualList<'a> {
    let key = key.into();
    VirtualList {
        goes_to: None,
        keep_at_end: None,
        holds_rows: false,
        hears: Hears::default(),
        takes_on: None,
        key,
        name: name.into(),
        count,
        row_height,
        row_width: None,
        height: Height::Fill,
        overscan: 2,
        reveal: None,
        reveal_row: None,
        measures: false,
        glides: true,
        items: None,
        heights: None,
        sticky: None,
        cx: cx.clone(),
    }
}

impl VirtualList<'_> {
    /// A fixed height in pixels, border included, instead of filling the parent.
    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.height = Height::Px(height);
        self
    }

    /// Scrolls the list to `y` whenever `request` differs from the number last used (see `Element::scroll_to`).
    #[must_use]
    pub fn scroll_to(mut self, request: u64, y: f64) -> Self {
        // Once applied, the offset rules: the user may have scrolled away since.
        if self.cx.is_new_scroll_request(&self.key, request) {
            self.goes_to = Some(y.max(0.0));
        }
        self.reveal = Some((request, y));
        self
    }

    /// Scrolls the least that shows the whole row `row` whenever `request` differs from the number last used.
    #[must_use]
    pub fn scroll_to_row(mut self, request: u64, row: usize) -> Self {
        self.reveal_row = Some((request, row));
        let y = self.offset_showing(row);
        self.scroll_to(request, y)
    }

    fn offset_showing(&self, row: usize) -> f64 {
        let viewport = if matches!(self.height, Height::Px(_)) || self.cx.viewport(&self.key).is_some() {
            f64::from(self.height.inner(&self.cx, &self.key))
        } else {
            0.0
        };
        let (row, total) = (row.min(self.count.saturating_sub(1)), self.total());
        let offset = self.offset().clamp(0.0, max_offset(total, viewport));
        // Not under the header that stays at the top.
        let top = self.row_top(row) - self.header_height(row);
        ensure_visible(offset, top, self.row_top(row + 1) - top, total, viewport)
    }

    /// With `build_many`: a drag, also one that starts beside the items, draws a rubber band and selects what it
    /// touches, with Ctrl or Shift besides what is selected; held at the edge it scrolls the list and Escape gives it
    /// up. A press beside the items selects nothing.
    #[must_use]
    pub fn rubber_band(mut self) -> Self {
        self.hears.rubber_band = true;
        self
    }

    /// With `build_many`: the other button of the mouse, a long press of a finger and the menu key ask for a menu
    /// ([`ListInput::Menu`]); without it they go on to whatever is around the list.
    #[must_use]
    pub fn hears_menu(mut self, hears: bool) -> Self {
        self.hears.menu = hears;
        self
    }

    /// With `build_many` or `build_keyed_many`: the rows can be put in another order. A drag carries the selected ones, a
    /// line shows where they would land, held at the edge it scrolls the list and Escape gives it up; Alt+Up and Alt+Down
    /// move them by one. The application does the same to its items when told so ([`ListOutcome::Moved`]). A finger
    /// scrolls the list, unless it takes a row by a part marked with [`Element::grip`] ([`crate::row_grip`]). The list
    /// [`Element::carries`], so other places of the window can take the rows (`ListState::carried` says which) and a
    /// `drag_picture` can show them. Takes the drags of a `rubber_band`.
    ///
    /// [`ListOutcome::Moved`]: crate::ListOutcome::Moved
    #[must_use]
    pub fn reorderable(mut self, reorders: bool) -> Self {
        self.hears.carries = if reorders { Carries::Within } else { Carries::Nothing };
        self
    }

    /// With `build_many` or `build_keyed_many`: a drag carries the selected rows out to other places of the window, which
    /// hear it with [`Element::on_drag_over`] under the key of the list, or are lists with `takes_dropped`;
    /// `ListState::carried` says which rows. A row that [`Element::carries`] by itself keeps the presses from the list, so
    /// that it cannot be selected. A finger scrolls, as with `reorderable`, which does this too.
    #[must_use]
    pub fn carries_rows(mut self) -> Self {
        self.hears.carries = Carries::Out;
        self
    }

    /// With `build_many` or `build_keyed_many`: what is dragged from a node that [`Element::carries`] can be let go
    /// between the rows, when `takes` says yes to its key; a line shows where, and the application is told with
    /// [`crate::ListOutcome::Dropped`].
    #[must_use]
    pub fn takes_dropped(mut self, takes: impl Fn(&NodeKey) -> bool + Send + Sync + 'static) -> Self {
        self.hears.takes = Some(Arc::new(takes));
        self
    }

    /// Shows the last rows and stays with them as rows are added, until the user scrolls away; back at the end, or when
    /// `request` is another number than the last time, it follows again (see `ViewCx::keep_at_end_on_request`, which
    /// answers whether it does under the key of the list).
    #[must_use]
    pub fn keep_at_end(mut self, request: u64) -> Self {
        self.keep_at_end = Some(request);
        self
    }

    /// With `build_keyed`: rows that come, go or change their height above the ones in view leave those where they are,
    /// as in GTK and browsers, and the offset goes on by what came. At the very start new rows show, and a
    /// `keep_at_end` that holds goes first. Not for a list that changes its order: it would follow the row at its top.
    #[must_use]
    pub fn keep_rows_in_view(mut self) -> Self {
        self.holds_rows = true;
        self
    }

    /// Rows built beyond the visible ones on each side, so a quick scroll does not show an empty gap.
    #[must_use]
    pub fn overscan(mut self, rows: usize) -> Self {
        self.overscan = rows;
        self
    }

    /// Each row holds `per_row` of `total` items, which is what `on_visible` reports instead of rows: for a grid whose cells have a fixed width and are laid out by the application (`virtual_grid` widens the cells to share the row).
    #[must_use]
    pub fn of_items(mut self, per_row: usize, total: usize) -> Self {
        self.items = Some((per_row, total));
        self
    }

    /// The rows are `width` wide, or as wide as the list where that is more, and a narrower list scrolls sideways too:
    /// lines of code, of a log or of a diff that do not wrap. The application says the width of the longest one, for a
    /// font of equal letters `ViewCx::text_width` of one times their number. What should stay in sight while the rows go
    /// sideways, such as line numbers, is moved by `ViewCx::scroll(key).x` in the row.
    #[must_use]
    pub fn row_width(mut self, width: f32) -> Self {
        self.row_width = Some(width);
        self
    }

    /// Rows of the heights given instead of `row_height` each; the list then has as many rows as there are heights.
    /// Rows that hold a line of text grow with the user's larger text: [`RowHeights::of_lines`].
    #[must_use]
    pub fn row_heights(mut self, heights: &RowHeights) -> Self {
        self.count = heights.count();
        self.heights = Some(heights.clone());
        self
    }

    /// Every row is as high as its content at the width of the list (messages of a chat, a feed of cards), and
    /// `row_height` is only the guess for the rows that were not in sight yet: the rows that come into sight are measured
    /// before they are shown and the ones in view stay where they are when the guess was wrong. What the application
    /// wants to know of the heights is not known before a row was seen; with heights known beforehand use `row_heights`.
    /// What is in a row must not take the height of the list or a typography from outside of the row
    /// (see [`ViewCx::measure`]).
    #[must_use]
    pub fn measure_rows(mut self) -> Self {
        self.measures = true;
        self
    }

    /// The indexes of the rows `build` will ask for.
    pub fn visible(&self) -> std::ops::Range<usize> {
        self.rows_with(self.overscan)
    }

    fn offset(&self) -> f64 {
        let kept = |request| self.cx.keep_at_end_on_request(&self.key, request);
        match self.goes_to {
            Some(y) => y,
            // The offset is left unread then: the list moving on with its end builds no view again.
            None if self.keep_at_end.is_some_and(kept) => self.total(),
            None => self.cx.scroll(&self.key).y,
        }
    }

    fn total(&self) -> f64 {
        self.heights
            .as_ref()
            .map_or(self.count as f64 * f64::from(self.row_height), RowHeights::total)
    }

    /// The rows that are built.
    pub(crate) fn rows_in_sight(&self) -> std::ops::Range<usize> {
        self.rows_with(self.overscan)
    }

    fn rows_with(&self, overscan: usize) -> std::ops::Range<usize> {
        if let Some(heights) = &self.heights {
            let viewport = f64::from(self.height.inner(&self.cx, &self.key));
            return heights.visible(viewport, self.offset(), overscan);
        }
        visible_rows(
            self.count,
            f64::from(self.row_height),
            f64::from(self.height.inner(&self.cx, &self.key)),
            self.offset(),
            overscan,
        )
    }

    /// Builds the list; `row(i)` makes the content of row `i`.
    pub fn build<Msg: 'static>(mut self, row: impl Fn(usize) -> Element<Msg>) -> Element<Msg> {
        let row = self.settle_rows(None::<fn(usize) -> usize>, row);
        self.build_slots(Marks::default(), |index| (self.slot(index), row(index)))
    }

    /// Like `build`, for a list of which any number of rows can be selected, as in a file manager: a press or an arrow
    /// selects one row, with Shift the rows from the last one, with Ctrl a press changes one row and an arrow only
    /// moves the cursor, Space selects at it, Ctrl+A selects all and Ctrl+Shift+A none; Enter or a double click
    /// activates. The list is one focus target and scrolls to the row the keys reached. A press on a control in a row
    /// is the control's alone.
    pub fn build_many<Msg: 'static>(
        mut self,
        state: &ListState,
        row: impl Fn(usize) -> Element<Msg>,
        on_input: impl Fn(ListInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        if let Some(cursor) = state.chosen.cursor() {
            self = self.scroll_to_row(state.reveal, cursor);
        }
        let row = self.settle_rows(None::<fn(usize) -> usize>, row);
        self.many(state, Self::slot, row, on_input)
    }

    /// `build_many` with the rows named as by `build_keyed`. The selection is of places: after a change of the order
    /// the application tells it where the rows went (`ListState::items_moved`).
    pub fn build_keyed_many<Msg: 'static, Id: Display>(
        mut self,
        state: &ListState,
        id: impl Fn(usize) -> Id,
        row: impl Fn(usize) -> Element<Msg>,
        on_input: impl Fn(ListInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        if let Some(cursor) = state.chosen.cursor() {
            self = self.scroll_to_row(state.reveal, cursor);
        }
        let row = self.settle_rows(Some(&id), row);
        self.many(state, |list, index| list.keyed_slot(&id(index)), row, on_input)
    }

    fn many<Msg: 'static>(
        self,
        state: &ListState,
        slot: impl Fn(&Self, usize) -> Element<Msg>,
        row: impl Fn(usize) -> Element<Msg>,
        on_input: impl Fn(ListInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let places = match &self.heights {
            Some(heights) => ItemPlaces::Heights(heights.clone()),
            None => ItemPlaces::Rows {
                count: self.count,
                height: self.row_height,
            },
        };
        let places = match &self.sticky {
            Some(sticky) => ItemPlaces::Sticky(Box::new(places), sticky.clone()),
            None => places,
        };
        let many = Many::new(&self.cx, &self.key, state, places, self.view()).with_drops(
            &self.cx,
            &self.key,
            self.takes_on.as_ref(),
            self.rows_in_sight(),
        );
        let band = state.band(&self.cx, &self.key);
        let marks = Marks {
            band,
            gap: state.gap(&self.cx),
        };
        let built = self.build_slots(marks, |index| (many.item(index, slot(&self, index)), row(index)));
        many.list(built, &self.hears, on_input)
    }

    /// The offset the list is built for and how many whole rows it shows then.
    pub(crate) fn view(&self) -> (f64, usize) {
        let viewport = f64::from(self.height.inner(&self.cx, &self.key));
        let offset = self.offset().clamp(0.0, max_offset(self.total(), viewport));
        let page = match self.heights {
            Some(_) => self.rows_with(0).len().saturating_sub(1),
            None => (viewport / f64::from(self.row_height)).floor() as usize,
        };
        (offset, page.max(1))
    }

    pub(crate) fn hears(&self) -> Hears {
        self.hears.clone()
    }

    pub(crate) fn slot<Msg: 'static>(&self, index: usize) -> Element<Msg> {
        let key = NodeKey::formatted(format_args!("{}-row-{index}", self.key));
        Element::new(key, Role::Group)
    }

    fn keyed_slot<Msg: 'static>(&self, id: &impl Display) -> Element<Msg> {
        let mut key = NodeKey::formatted(format_args!("{}-row-{id}", self.key));
        if !key.is_valid() {
            key = NodeKey::formatted(format_args!("{}-row-{}", self.key, key_part(&id.to_string())));
        }
        let mut style = Style::default();
        if self.glides {
            style = style.glides();
            style.effects.motion = Some(token(motion::QUICK));
        }
        Element::new(key, Role::Group).style(style)
    }

    /// Like `build`, for rows that come and go or change their order: `id(i)` names what row `i` shows, no two rows the
    /// same, and a row whose place changed glides there. Its node is `{key}-row-{id}`, with [`key_part`] of a name that a key
    /// may not hold. Rows that were not built (further
    /// out of sight than `overscan`) are at their place at once, as all of them are when the list is only scrolled.
    pub fn build_keyed<Msg: 'static, Id: Display>(
        mut self,
        id: impl Fn(usize) -> Id,
        row: impl Fn(usize) -> Element<Msg>,
    ) -> Element<Msg> {
        let row = self.settle_rows(Some(&id), row);
        self.build_slots(Marks::default(), |index| (self.keyed_slot(&id(index)), row(index)))
    }

    fn row_top(&self, row: usize) -> f64 {
        self.heights
            .as_ref()
            .map_or_else(|| row as f64 * f64::from(self.row_height), |heights| heights.top(row))
    }

    /// `slot(i)` makes the node of row `i` and what goes into it.
    pub(crate) fn build_slots<Msg: 'static>(
        &self,
        marks: Marks,
        slot: impl Fn(usize) -> (Element<Msg>, Element<Msg>),
    ) -> Element<Msg> {
        let slot = |index| {
            let (row, content) = slot(index);
            let place = match self.items {
                Some(_) => None,
                None => Some(Box::new(Extent::Item(index))),
            };
            let row = row.map_node(|mut node| {
                node.state.extent = place;
                node.covered_above = self.covered_above(index);
                node
            });
            let row = if self.is_sticky(index) {
                Self::without_travel(row)
            } else {
                row
            };
            (row, content)
        };
        let visible = self.visible();
        // A filling list that was not laid out yet builds for a tall window: its rows in view are not known.
        if matches!(self.height, Height::Px(_)) || self.cx.viewport(&self.key).is_some() {
            let rows = self.rows_with(0);
            let seen = match self.items {
                Some((per_row, total)) => rows.start * per_row..(rows.end * per_row).min(total),
                None => rows,
            };
            self.cx.report_visible(&self.key, seen);
        }
        let pinned = self.pinned();
        let rows = visible.len();
        let flows = |index: &usize| pinned.is_none_or(|pinned| pinned.row != *index);
        let (block, mut slots): (_, Vec<_>) = if let Some(heights) = &self.heights {
            let (block, tops) = RowBlock::spanning(heights, visible.clone());
            let slots = visible
                .zip(tops)
                .filter(|(index, _)| flows(index))
                .map(|(index, top)| placed(slot(index), top, heights.height(index)))
                .collect();
            (block, slots)
        } else {
            let block = RowBlock::new(visible.start, self.row_height).within(self.count);
            let slots = visible
                .filter(flows)
                .map(|index| placed(slot(index), block.row_top(index), self.row_height))
                .collect();
            (block, slots)
        };
        slots.extend(pinned.map(|pinned| Self::held_at_top(slot(pinned.row), pinned, &block)));
        slots.extend(marks.band.map(|band| {
            let inner = self.cx.viewport(&self.key);
            let width = inner.map_or(0.0, |size| (size.width - 2.0 * BORDER_WIDTH).max(0.0));
            let view = (width, self.height.inner(&self.cx, &self.key));
            let key = format!("{}-band", self.key);
            let across = if self.row_width.is_some() {
                self.cx.scroll(&self.key).x
            } else {
                0.0
            };
            band_among_rows(key, band, &block, (across, self.view().0), view, self.total())
        }));
        slots.extend(marks.gap.map(|gap| {
            let at = self.row_top(gap).min(self.total() - f64::from(GAP_LINE)).max(0.0);
            gap_line(format!("{}-gap", self.key), block.place(at))
        }));
        let total = self.total();
        let content = Element::new(NodeKey::formatted(format_args!("{}-content", self.key)), Role::Group)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(content_height(total)),
                },
                min_size: Size {
                    width: self.row_width.map_or(Dimension::Auto, Dimension::Px),
                    height: Dimension::Auto,
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(block.element_of_rows(NodeKey::joined(&self.key, "-rows"), slots, rows));
        let layout = LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(BORDER_WIDTH),
            overflow_x: if self.row_width.is_some() {
                Overflow::Scroll
            } else {
                Overflow::Clip
            },
            overflow_y: Overflow::Scroll,
            ..self
                .height
                .layout(self.row_height)
                .with_scrolled_height(scrolled_height(total, BORDER_WIDTH))
        };
        let list = Element::new(self.key.as_str(), Role::List)
            .named(self.name.as_str())
            .state(State {
                extent: Some(Box::new(Extent::Items {
                    count: self.items.map_or(self.count, |(_, total)| total),
                    many: false,
                })),
                ..State::default()
            })
            .layout(layout)
            .style(boxed(color::SURFACE, Some(color::BORDER), radius::SM))
            .child(content);
        let list = with_whole_text(&self.cx, self.cx.rested_text(&self.key), list);
        match self.reveal {
            Some((request, y)) => list.scroll_to(request, y),
            None => list,
        }
    }
}

/// A row `height` high at `top` of the built block.
fn placed<Msg: 'static>((slot, content): (Element<Msg>, Element<Msg>), top: f32, height: f32) -> Element<Msg> {
    slot.layout(LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(top),
            left: Some(0.0),
            right: Some(0.0),
            bottom: None,
        },
        size: Size {
            width: Dimension::Auto,
            height: Dimension::Px(height),
        },
        direction: FlexDirection::Column,
        overflow_y: Overflow::Clip,
        ..LayoutStyle::default()
    })
    .child(content)
}

#[cfg(test)]
#[path = "virtual_list_tests.rs"]
mod tests;
