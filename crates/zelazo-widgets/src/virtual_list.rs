use std::fmt::Display;

use zelazo_app::{Element, HeldRows, ViewCx};
use zelazo_behavior::{ensure_visible, max_offset, visible_rows};
use zelazo_ir::{
    BORDER_WIDTH, Dimension, Edges, Extent, FlexDirection, LayoutStyle, NodeKey, Overflow, Position, Role, Size, State,
    Style,
    tokens::{color, motion, radius},
};

use crate::{
    fill::Height,
    list_many::{ItemPlaces, ListInput, ListState, Many},
    row_heights::RowHeights,
    rows::RowBlock,
    selection_band::{Band, band_among_rows},
    style::{boxed, token},
};

/// A scrolling list of uniform rows of which only the visible ones exist as nodes: the view reads the scroll offset
/// from the framework (`ViewCx::scroll`), so the application keeps no scroll state and a million rows cost as much as
/// twenty. It fills its parent and shows as many rows as its laid out height holds (`ViewCx::viewport`); `height` fixes
/// the height instead. Scroll it from code with `scroll_to`; `Element::on_visible` on the built list hears which rows
/// are in view.
pub struct VirtualList {
    key: String,
    name: String,
    count: usize,
    row_height: f32,
    height: Height,
    /// Where the rows are built for when not where the list is scrolled to: a request of this build, the kept end.
    goes_to: Option<f64>,
    keep_at_end: Option<u64>,
    holds_rows: bool,
    rubber_band: bool,
    overscan: usize,
    reveal: Option<(u64, f64)>,
    /// Items per row and in all, when a row holds several items (`virtual_grid`): `on_visible` then counts items.
    items: Option<(usize, usize)>,
    /// Rows of different heights; `row_height` then only sizes the list when it fills an unsized parent.
    heights: Option<RowHeights>,
    cx: ViewCx,
}

pub fn virtual_list(
    cx: &ViewCx,
    key: impl Into<String>,
    name: impl Into<String>,
    count: usize,
    row_height: f32,
) -> VirtualList {
    let key = key.into();
    VirtualList {
        goes_to: None,
        keep_at_end: None,
        holds_rows: false,
        rubber_band: false,
        key,
        name: name.into(),
        count,
        row_height,
        height: Height::Fill,
        overscan: 2,
        reveal: None,
        items: None,
        heights: None,
        cx: cx.clone(),
    }
}

impl VirtualList {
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
    pub fn scroll_to_row(self, request: u64, row: usize) -> Self {
        let viewport = if matches!(self.height, Height::Px(_)) || self.cx.viewport(&self.key).is_some() {
            f64::from(self.height.inner(&self.cx, &self.key))
        } else {
            0.0
        };
        let (row, total) = (row.min(self.count.saturating_sub(1)), self.total());
        let offset = self.offset().clamp(0.0, max_offset(total, viewport));
        let top = self.row_top(row);
        let y = ensure_visible(offset, top, self.row_top(row + 1) - top, total, viewport);
        self.scroll_to(request, y)
    }

    /// With `build_many`: a drag, also one that starts beside the items, draws a rubber band and selects what it
    /// touches, with Ctrl or Shift besides what is selected; held at the edge it scrolls the list and Escape gives it
    /// up. A press beside the items selects nothing.
    #[must_use]
    pub fn rubber_band(mut self) -> Self {
        self.rubber_band = true;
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

    /// Rows of the heights given instead of `row_height` each; the list then has as many rows as there are heights.
    #[must_use]
    pub fn row_heights(mut self, heights: &RowHeights) -> Self {
        self.count = heights.count();
        self.heights = Some(heights.clone());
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
    pub fn build<Msg: 'static>(self, row: impl Fn(usize) -> Element<Msg>) -> Element<Msg> {
        self.build_slots(None, |index| (self.slot(index), row(index)))
    }

    /// Like `build`, for a list of which any number of rows can be selected, as in a file manager: a press or an arrow
    /// selects one row, with Shift the rows from the last one, with Ctrl a press changes one row and an arrow only
    /// moves the cursor, Space selects at it, Ctrl+A selects all and Ctrl+Shift+A none; Enter or a double click
    /// activates. The list is one focus target and scrolls to the row the keys reached. A press on a control in a row
    /// is the control's alone.
    pub fn build_many<Msg: 'static>(
        self,
        state: &ListState,
        row: impl Fn(usize) -> Element<Msg>,
        on_input: impl Fn(ListInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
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
        if self.holds_rows {
            self.hold_rows(&id);
        }
        self.many(state, |list, index| list.keyed_slot(&id(index)), row, on_input)
    }

    fn many<Msg: 'static>(
        mut self,
        state: &ListState,
        slot: impl Fn(&Self, usize) -> Element<Msg>,
        row: impl Fn(usize) -> Element<Msg>,
        on_input: impl Fn(ListInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        if let Some(cursor) = state.chosen.cursor() {
            self = self.scroll_to_row(state.reveal, cursor);
        }
        let places = match &self.heights {
            Some(heights) => ItemPlaces::Heights(heights.clone()),
            None => ItemPlaces::Rows {
                count: self.count,
                height: self.row_height,
            },
        };
        let many = Many::new(&self.cx, &self.key, state, places, self.view());
        let built = self.build_slots(state.band(), |index| (many.item(index, slot(&self, index)), row(index)));
        many.list(built, self.rubber_band, on_input)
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

    pub(crate) fn has_rubber_band(&self) -> bool {
        self.rubber_band
    }

    pub(crate) fn slot<Msg: 'static>(&self, index: usize) -> Element<Msg> {
        let key = NodeKey::formatted(format_args!("{}-row-{index}", self.key));
        Element::new(key, Role::Group)
    }

    fn keyed_slot<Msg: 'static>(&self, id: &impl Display) -> Element<Msg> {
        let key = NodeKey::formatted(format_args!("{}-row-{id}", self.key));
        let mut style = Style::default().glides();
        style.effects.motion = Some(token(motion::QUICK));
        Element::new(key, Role::Group).style(style)
    }

    /// Like `build`, for rows that come and go or change their order: `id(i)` names what row `i` shows, no two rows the
    /// same, and a row whose place changed glides there. Its node is `{key}-row-{id}`. Rows that were not built (further
    /// out of sight than `overscan`) are at their place at once, as all of them are when the list is only scrolled.
    pub fn build_keyed<Msg: 'static, Id: Display>(
        mut self,
        id: impl Fn(usize) -> Id,
        row: impl Fn(usize) -> Element<Msg>,
    ) -> Element<Msg> {
        if self.holds_rows {
            self.hold_rows(&id);
        }
        self.build_slots(None, |index| (self.keyed_slot(&id(index)), row(index)))
    }

    /// Scrolls on by how much the rows in view moved since the last build, unless the list goes somewhere anyway.
    fn hold_rows<Id: Display>(&mut self, id: &impl Fn(usize) -> Id) {
        let follows = self.goes_to.is_some()
            || self
                .keep_at_end
                .is_some_and(|request| self.cx.keep_at_end_on_request(&self.key, request));
        let offset = self.cx.scroll(&self.key).y;
        let moved = match self.cx.held_rows(&self.key) {
            Some(held) if !follows => held.shift(offset, self.count, id, |row| self.row_top(row)),
            _ => 0.0,
        };
        let viewport = f64::from(self.height.inner(&self.cx, &self.key));
        let to = (offset + moved).clamp(0.0, (self.total() - viewport).max(0.0));
        let by = if moved == 0.0 { 0.0 } else { to - offset };
        if by != 0.0 {
            self.goes_to = Some(to);
        }
        let rows = HeldRows::new(self.count, self.visible(), id, |row| self.row_top(row));
        self.cx.hold_rows(&self.key, rows, by);
    }

    fn row_top(&self, row: usize) -> f64 {
        self.heights
            .as_ref()
            .map_or_else(|| row as f64 * f64::from(self.row_height), |heights| heights.top(row))
    }

    /// `slot(i)` makes the node of row `i` and what goes into it.
    pub(crate) fn build_slots<Msg: 'static>(
        &self,
        band: Option<&Band>,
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
                node
            });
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
        let (block, mut slots): (_, Vec<_>) = if let Some(heights) = &self.heights {
            let (block, tops) = RowBlock::spanning(heights, visible.clone());
            let slots = visible
                .zip(tops)
                .map(|(index, top)| placed(slot(index), top, heights.height(index)))
                .collect();
            (block, slots)
        } else {
            let block = RowBlock::new(visible.start, self.row_height).within(self.count);
            let slots = visible
                .map(|index| placed(slot(index), block.row_top(index), self.row_height))
                .collect();
            (block, slots)
        };
        let rows = slots.len();
        slots.extend(band.map(|band| {
            let inner = self.cx.viewport(&self.key);
            let width = inner.map_or(0.0, |size| (size.width - 2.0 * BORDER_WIDTH).max(0.0));
            let view = (width, self.height.inner(&self.cx, &self.key));
            let key = format!("{}-band", self.key);
            band_among_rows(key, band, &block, self.view().0, view, self.total())
        }));
        let total = self
            .heights
            .as_ref()
            .map_or(self.count as f32 * self.row_height, |heights| heights.total() as f32);
        let content = Element::new(NodeKey::formatted(format_args!("{}-content", self.key)), Role::Group)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(total),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(block.element_of_rows(NodeKey::joined(&self.key, "-rows"), slots, rows));
        let layout = LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(BORDER_WIDTH),
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Scroll,
            ..self.height.layout(self.row_height)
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
mod tests {
    use super::*;

    fn built(count: usize, scroll_y: f64) -> zelazo_app::Built<u8> {
        let cx = ViewCx::default();
        virtual_list(&cx, "log", "Log", count, 20.0)
            .height(100.0)
            .scroll_to(1, scroll_y)
            .overscan(1)
            .build(|i| Element::text(format!("cell{i}"), format!("Row {i}")))
            .build()
    }

    #[test]
    fn only_the_visible_rows_and_the_overscan_become_nodes() {
        let built = built(1_000_000, 0.0);
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        let content = built.node.children.first().map(|c| c.children[0].children.len());
        assert_eq!(content, Some(6));
    }

    #[test]
    fn rows_of_different_heights_stand_at_their_summed_tops() {
        let cx = ViewCx::default();
        let heights = RowHeights::new([28.0, 64.0, 28.0, 64.0]);
        let built = virtual_list(&cx, "tags", "Tags", 0, 28.0)
            .row_heights(&heights)
            .height(100.0)
            .overscan(0)
            .build(|i| Element::<u8>::text(format!("cell{i}"), format!("Row {i}")))
            .build();
        let rows = &built.node.children[0].children[0].children;
        let tops: Vec<_> = rows
            .iter()
            .map(|row| (row.layout.inset.top, row.layout.size.height))
            .collect();
        assert_eq!(
            tops,
            [
                (Some(0.0), Dimension::Px(28.0)),
                (Some(28.0), Dimension::Px(64.0)),
                (Some(92.0), Dimension::Px(28.0)),
            ]
        );
    }

    #[test]
    fn a_requested_scroll_builds_the_rows_around_it_under_stable_keys() {
        let built = built(1_000_000, 20_000.0);
        let keys: Vec<&str> = built.node.children[0].children[0]
            .children
            .iter()
            .map(|r| r.key.as_str())
            .collect();
        assert_eq!(keys.first(), Some(&"log-row-999"));
        assert_eq!(
            built.scroll_requests.get(&zelazo_ir::NodeKey::new("log")),
            Some(&zelazo_app::ScrollRequest {
                request: 1,
                x: None,
                y: 20_000.0
            })
        );
    }
}
