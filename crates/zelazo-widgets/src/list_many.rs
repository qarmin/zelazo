//! Lists and grids where any number of items can be selected: by presses, keys and a rubber band.

use std::{mem, ops::Range, sync::Arc};

use zelazo_app::{DragMove, Element, EventData, Handler, Key, Modifiers, ScrollOffset, ViewCx};
use zelazo_behavior::{GridSelection, MultiSelection, SelectStep};
use zelazo_ir::{BORDER_WIDTH, EventKind, Extent, Role, Shown, tokens::color};

use crate::{
    row_heights::RowHeights,
    select_steps::{pressed_step, reached_step, select_key},
    selection_band::Band,
    style::{list_frame, token},
    table_state::table_key,
    virtual_grid::GridCells,
};

/// What the user did to a list or a grid built with `build_many`.
#[derive(Clone, Debug, PartialEq)]
pub enum ListInput {
    Choose(SelectStep),
    /// Enter at the cursor, or a double click on the item.
    Activate(usize),
    /// A step of a rubber band.
    Band(BandMove),
    /// The band was given up: Escape, or a finger taken away.
    DropBand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListOutcome {
    Changed,
    Activated(usize),
}

/// Where a rubber band was dragged to, over which list.
#[derive(Clone, Debug, PartialEq)]
pub struct BandMove {
    drag: DragMove,
    scroll: ScrollOffset,
    places: ItemPlaces,
    ended: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct HeldBand {
    band: Band,
    before: MultiSelection,
}

/// What a list or a grid with many selected items needs from its application: the selection, the request counter that
/// scrolls the item the keys reached into view, and the rubber band while it is dragged.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListState {
    pub chosen: MultiSelection,
    pub reveal: u64,
    band: Option<HeldBand>,
}

impl ListState {
    pub fn apply(&mut self, input: ListInput) -> ListOutcome {
        match input {
            ListInput::Choose(step) => {
                self.chosen.apply(step);
                if !matches!(step, SelectStep::All { .. } | SelectStep::Nothing) {
                    self.reveal += 1;
                }
            }
            ListInput::Activate(index) => {
                self.chosen.apply(SelectStep::Cursor(index));
                return ListOutcome::Activated(index);
            }
            ListInput::Band(step) => self.move_band(&step),
            ListInput::DropBand => {
                if let Some(held) = self.band.take() {
                    self.chosen = held.before;
                }
            }
        }
        ListOutcome::Changed
    }

    fn move_band(&mut self, step: &BandMove) {
        if step.drag.started {
            self.band = Some(HeldBand {
                band: Band::started(step.drag, step.scroll),
                before: self.chosen.clone(),
            });
        }
        let Some(held) = &mut self.band else { return };
        held.band.moved(step.drag, step.scroll);
        self.chosen = held.before.clone();
        if !held.band.additive {
            self.chosen.apply(SelectStep::Nothing);
        }
        for items in step.places.under(&held.band) {
            self.chosen.add(items);
        }
        if step.ended {
            self.band = None;
        }
    }

    pub(crate) fn band(&self) -> Option<&Band> {
        self.band.as_ref().map(|held| &held.band)
    }

    /// The items stand elsewhere now, as after a sort: the selection follows them to where `place` says (`None` for one
    /// that is gone) and the cursor is scrolled into view.
    pub fn items_moved(&mut self, place: impl Fn(usize) -> Option<usize>) {
        self.chosen.moved(place);
        self.band = None;
        self.reveal += 1;
    }
}

/// Where the items of a list stand in its content.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ItemPlaces {
    Rows { count: usize, height: f32 },
    Heights(RowHeights),
    Cells(GridCells),
}

impl ItemPlaces {
    pub(crate) fn count(&self) -> usize {
        match self {
            Self::Rows { count, .. } => *count,
            Self::Heights(heights) => heights.count(),
            Self::Cells(cells) => cells.count(),
        }
    }

    /// The item at a point of the list scrolled to `scroll_y`.
    fn at(&self, x: f32, y: f32, scroll_y: f64) -> Option<usize> {
        let in_content = f64::from(y - BORDER_WIDTH) + scroll_y;
        match self {
            Self::Rows { count, height } => {
                let row = in_content / f64::from(*height);
                (row >= 0.0 && row < *count as f64).then_some(row as usize)
            }
            Self::Heights(heights) => heights.at(in_content),
            Self::Cells(cells) => cells.in_content(x, in_content),
        }
    }

    fn under(&self, band: &Band) -> Vec<Range<usize>> {
        let (_, top, _, height) = band.rect();
        let (top, bottom) = (top - f64::from(BORDER_WIDTH), top + height - f64::from(BORDER_WIDTH));
        match self {
            Self::Rows { count, height } => vec![crossed(top, bottom, f64::from(*height), *count)],
            Self::Heights(heights) => vec![heights.crossed(top, bottom)],
            Self::Cells(cells) => cells.under(band),
        }
    }

    /// Where a key takes the cursor of a list that shows `page` rows.
    fn reached(&self, key: Key, cursor: Option<usize>, page: usize) -> Option<usize> {
        let count = self.count();
        let last = count.checked_sub(1)?;
        let Self::Cells(cells) = self else {
            return table_key(key, cursor, count, page);
        };
        let mut grid = GridSelection::new(count, cells.columns(), cursor.map(|cursor| cursor.min(last)));
        match key.along_text(cells.direction()) {
            Key::Left => grid.left(),
            Key::Right => grid.right(),
            Key::Up => grid.up(),
            Key::Down => grid.down(),
            Key::PageUp => grid.page_up(page),
            Key::PageDown => grid.page_down(page),
            Key::Home => grid.first(),
            Key::End => grid.last(),
            _ => return None,
        };
        grid.selected()
    }
}

/// Which of `count` equal steps of `size` the span from `start` to `end` crosses.
pub(crate) fn crossed(start: f64, end: f64, size: f64, count: usize) -> Range<usize> {
    let first = (start.max(0.0) / size).floor() as usize;
    let past = ((end.max(0.0) / size).ceil() as usize).min(count);
    first.min(past)..past
}

/// How the items of a list with many selected ones are drawn, and what the list hears.
pub(crate) struct Many<'a> {
    state: &'a ListState,
    places: ItemPlaces,
    scroll: ScrollOffset,
    page: usize,
    focused: bool,
    touched: Option<(usize, Shown)>,
}

impl<'a> Many<'a> {
    /// `built_at` is the offset the list is built for, `page` how many whole rows it shows.
    pub(crate) fn new(
        cx: &ViewCx,
        key: &str,
        state: &'a ListState,
        places: ItemPlaces,
        (built_at, page): (f64, usize),
    ) -> Self {
        let drawn_at = cx.scroll(key).y;
        let touched = (state.band.is_none())
            .then(|| cx.pointer_over(key))
            .flatten()
            .and_then(|(x, y)| places.at(x, y, drawn_at))
            .map(|index| {
                let pressed = cx.is_pressed(key);
                (index, if pressed { Shown::Pressed } else { Shown::Hovered })
            });
        Self {
            focused: cx.focused().is_some_and(|focused| focused.key == key),
            state,
            places,
            scroll: ScrollOffset { x: 0.0, y: built_at },
            page,
            touched,
        }
    }

    /// The node of item `index` with the look and the state of a selected one, or not.
    pub(crate) fn item<Msg: 'static>(&self, index: usize, element: Element<Msg>) -> Element<Msg> {
        let chosen = &self.state.chosen;
        let selected = chosen.contains(index);
        let at_cursor = chosen.cursor() == Some(index);
        let marked = at_cursor && self.focused && !(selected && chosen.len() == 1);
        let shown = self.touched.filter(|&(touched, _)| touched == index);
        element.map_node(|mut node| {
            node.role = Role::ListItem;
            node.state.selected = selected;
            node.state.current = at_cursor;
            node.style.fill = Some(token(color::SURFACE));
            node.style.border = marked.then(|| token(color::FOCUS_RING));
            if let Some((_, shown)) = shown {
                node.style = mem::take(&mut node.style).shown_as(shown);
            }
            node
        })
    }

    pub(crate) fn list<Msg: 'static>(
        self,
        list: Element<Msg>,
        rubber_band: bool,
        on_input: impl Fn(ListInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let on_input: Arc<dyn Fn(ListInput) -> Msg + Send + Sync> = Arc::new(on_input);
        let list = list
            .map_node(|mut node| {
                node.style = list_frame();
                if let Some(Extent::Items { many, .. }) = node.state.extent.as_deref_mut() {
                    *many = true;
                }
                node
            })
            .on_event(self.pressed(rubber_band, Arc::clone(&on_input)), EventKind::PointerDown)
            .on_key(self.keys(Arc::clone(&on_input)));
        if !rubber_band {
            return list;
        }
        let (scroll, places, given_up) = (self.scroll, self.places, on_input(ListInput::DropBand));
        let step = move |drag, ended| {
            on_input(ListInput::Band(BandMove {
                drag,
                scroll,
                places: places.clone(),
                ended,
            }))
        };
        let step = Arc::new(step);
        let end = Arc::clone(&step);
        list.on_drag(move |drag| step(drag, false))
            .on_drop(move |drop| end(drop, true))
            .on_drag_cancel(given_up)
            .drag_scrolls_at_edges()
            .drag_yields_to_scroll()
    }

    fn pressed<Msg: 'static>(
        &self,
        rubber_band: bool,
        on_input: Arc<dyn Fn(ListInput) -> Msg + Send + Sync>,
    ) -> Handler<Msg> {
        let (places, scroll_y) = (self.places.clone(), self.scroll.y);
        Handler::Map(Arc::new(move |data: &EventData| {
            let EventData::PointerDown(press) = data else {
                return None;
            };
            let changes_selection = press.modifiers.ctrl || press.modifiers.shift;
            let input = match places.at(press.x, press.y, scroll_y) {
                Some(index) if press.clicks == 2 && !changes_selection => ListInput::Activate(index),
                Some(index) => ListInput::Choose(pressed_step(index, press.modifiers)),
                None if rubber_band && !changes_selection => ListInput::Choose(SelectStep::Nothing),
                None => return None,
            };
            Some(on_input(input))
        }))
    }

    fn keys<Msg: 'static>(
        &self,
        on_input: Arc<dyn Fn(ListInput) -> Msg + Send + Sync>,
    ) -> impl Fn(Key, Modifiers) -> Option<Msg> + Send + Sync + 'static {
        let (places, cursor, page) = (self.places.clone(), self.state.chosen.cursor(), self.page);
        move |key, modifiers| {
            let count = places.count();
            let input = if key == Key::Enter {
                ListInput::Activate(cursor.filter(|&at| at < count)?)
            } else if let Some(step) = select_key(key, modifiers, cursor, count) {
                ListInput::Choose(step)
            } else {
                ListInput::Choose(reached_step(places.reached(key, cursor, page)?, modifiers))
            };
            Some(on_input(input))
        }
    }
}
