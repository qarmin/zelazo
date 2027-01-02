//! Lists and grids where any number of items can be selected: by presses, keys and a rubber band.

use std::{mem, ops::Range, sync::Arc};

use zelazo_app::{DragMove, Element, EventData, Handler, Key, Modifiers, ScrollOffset, ViewCx};
use zelazo_behavior::{GridSelection, MultiSelection, SelectStep};
use zelazo_ir::{BORDER_WIDTH, EventKind, Extent, NodeKey, Role, Shown, tokens::color};

use crate::{
    held_band::{BandHold, BandStep, held},
    list_carry::{Carried, CarryMove, CarryState, CarryStep, RowsMoved, within_reach},
    list_drops::ItemDrops,
    row_drop::{AtRelease, RowDrop},
    row_heights::RowHeights,
    select_steps::{pressed_step, reached_step, select_key},
    selection_band::Band,
    sticky_rows::StickyRows,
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
    /// A menu of a list with [`crate::VirtualList::hears_menu`]. On an item that is not selected it selects that item
    /// first.
    Menu(ListMenu),
    /// Rows of a list with [`crate::VirtualList::reorderable`] on their way, or something over a list with
    /// [`crate::VirtualList::takes_dropped`] or [`crate::VirtualList::takes_on_items`].
    Carry(CarryMove),
}

/// Where a menu of a list was asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListMenu {
    /// `None` beside the items.
    pub item: Option<usize>,
    /// In the window, for a `context_menu` that is a child of the root.
    pub x: f32,
    pub y: f32,
}

/// What a list with many selected items listens to besides presses and keys.
#[derive(Clone, Default)]
pub(crate) struct Hears {
    pub rubber_band: bool,
    pub menu: bool,
    pub carries: Carries,
    pub takes: Option<Takes>,
}

/// What a drag of the items does.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Carries {
    #[default]
    Nothing,
    /// Takes them to other places of the window.
    Out,
    /// And to another place among the items.
    Within,
}

/// Whether a list takes what is carried from the node of this key.
pub(crate) type Takes = Arc<dyn Fn(&NodeKey) -> bool + Send + Sync>;

pub(crate) type OnInput<Msg> = Arc<dyn Fn(ListInput) -> Msg + Send + Sync>;

#[derive(Clone, Debug, PartialEq)]
pub enum ListOutcome {
    Changed,
    Activated(usize),
    /// Show the menu of what is selected.
    Menu(ListMenu),
    /// Do the same to the items ([`RowsMoved::apply`]); the selection has gone along already.
    Moved(RowsMoved),
    /// What the node `from` stands for was let go before the row `before`, or after the last one.
    Dropped {
        from: NodeKey,
        before: usize,
    },
    /// What the node `from` stands for was let go on an item, or on the list as a whole
    /// ([`crate::VirtualList::takes_on_items`]).
    DroppedOn(RowDrop),
}

/// Where a rubber band was dragged to, over which list.
#[derive(Clone, Debug, PartialEq)]
pub struct BandMove {
    step: BandStep,
    places: ItemPlaces,
}

/// What a list or a grid with many selected items needs from its application: the selection, the request counter that
/// scrolls the item the keys reached into view, and the rubber band while it is dragged.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListState {
    pub chosen: MultiSelection,
    pub reveal: u64,
    band: BandHold,
    carry: CarryState,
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
            ListInput::Band(BandMove { step, places }) => {
                if step.drag.started {
                    self.band.begin(step, &self.chosen);
                }
                self.band.follow(step, &mut self.chosen, |band| places.under(band));
            }
            ListInput::DropBand => self.band.give_up(&mut self.chosen),
            ListInput::Menu(menu) => {
                if let Some(item) = menu.item.filter(|&item| !self.chosen.contains(item)) {
                    self.chosen.apply(SelectStep::Only(item));
                }
                return ListOutcome::Menu(menu);
            }
            ListInput::Carry(CarryMove(step)) => return self.carry(step),
        }
        ListOutcome::Changed
    }

    fn carry(&mut self, step: CarryStep) -> ListOutcome {
        match self.carry.apply(step, &self.chosen) {
            Carried::Nothing => ListOutcome::Changed,
            Carried::Select(step) => self.apply(ListInput::Choose(step)),
            Carried::Rows(moved) => {
                self.items_moved(|row| Some(moved.place(row)));
                ListOutcome::Moved(moved)
            }
            Carried::Dropped { from, before } => ListOutcome::Dropped { from, before },
            Carried::DroppedOn(drop) => ListOutcome::DroppedOn(drop),
        }
    }

    /// The items being dragged, in order: what a `drag_picture` tells of and a place of the window is given, also while it
    /// hears of the drop.
    pub fn carried(&self) -> Vec<Range<usize>> {
        self.carry.rows(&self.chosen)
    }

    /// The place between the rows where what is dragged would land.
    pub(crate) fn gap(&self, cx: &ViewCx) -> Option<usize> {
        self.carry.gap().filter(|_| cx.carried().is_some())
    }

    pub(crate) fn band(&self, cx: &ViewCx, key: &str) -> Option<&Band> {
        held(cx, key, self.band.band())
    }

    /// Nothing is selected and the keys start anew, as when the list shows other items.
    pub fn deselect(&mut self) {
        *self = Self {
            reveal: self.reveal,
            ..Self::default()
        };
    }

    /// The items stand elsewhere now, as after a sort: the selection follows them to where `place` says (`None` for one
    /// that is gone) and the cursor is scrolled into view.
    pub fn items_moved(&mut self, place: impl Fn(usize) -> Option<usize>) {
        self.chosen.moved(place);
        self.band.forget();
        self.reveal += 1;
    }
}

/// Where the items of a list stand in its content.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ItemPlaces {
    Rows {
        count: usize,
        height: f32,
    },
    Heights(RowHeights),
    Cells(GridCells),
    /// With headers that stay at the top, over the items under them.
    Sticky(Box<Self>, StickyRows),
}

impl ItemPlaces {
    pub(crate) fn count(&self) -> usize {
        match self {
            Self::Rows { count, .. } => *count,
            Self::Heights(heights) => heights.count(),
            Self::Cells(cells) => cells.count(),
            Self::Sticky(places, _) => places.count(),
        }
    }

    /// Where row `row` starts in a list; a grid has no such rows.
    fn top(&self, row: usize) -> f64 {
        match self {
            Self::Rows { height, .. } => row as f64 * f64::from(*height),
            Self::Heights(heights) => heights.top(row),
            Self::Sticky(places, _) => places.top(row),
            Self::Cells(_) => 0.0,
        }
    }

    /// The item at a point of the list scrolled to `scroll_y`.
    pub(crate) fn at(&self, x: f32, y: f32, scroll_y: f64) -> Option<usize> {
        let in_content = f64::from(y - BORDER_WIDTH) + scroll_y;
        match self {
            Self::Rows { count, height } => {
                let row = in_content / f64::from(*height);
                (row >= 0.0 && row < *count as f64).then_some(row as usize)
            }
            Self::Heights(heights) => heights.at(in_content),
            Self::Cells(cells) => cells.in_content(x, in_content),
            Self::Sticky(places, sticky) => {
                let pinned = sticky.pinned(scroll_y, |row| places.top(row));
                match pinned.filter(|pinned| pinned.covers(in_content)) {
                    Some(pinned) => Some(pinned.row),
                    None => places.at(x, y, scroll_y),
                }
            }
        }
    }

    /// The place between two rows nearest to `y` of a list scrolled to `scroll_y`; none in a grid.
    pub(crate) fn gap(&self, y: f32, scroll_y: f64) -> Option<usize> {
        let in_content = f64::from(y - BORDER_WIDTH) + scroll_y;
        match self {
            Self::Rows { count, height } => {
                Some(((in_content / f64::from(*height)).round().max(0.0) as usize).min(*count))
            }
            Self::Heights(heights) => Some(match heights.at(in_content) {
                Some(row) => row + usize::from(in_content >= f64::midpoint(heights.top(row), heights.top(row + 1))),
                None if in_content < 0.0 => 0,
                None => heights.count(),
            }),
            Self::Cells(_) => None,
            Self::Sticky(places, _) => places.gap(y, scroll_y),
        }
    }

    fn under(&self, band: &Band) -> Vec<Range<usize>> {
        let (_, top, _, height) = band.rect();
        let (top, bottom) = (top - f64::from(BORDER_WIDTH), top + height - f64::from(BORDER_WIDTH));
        match self {
            Self::Rows { count, height } => vec![crossed(top, bottom, f64::from(*height), *count)],
            Self::Heights(heights) => vec![heights.crossed(top, bottom)],
            Self::Cells(cells) => cells.under(band),
            Self::Sticky(places, _) => places.under(band),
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
    pub(crate) state: &'a ListState,
    pub(crate) places: ItemPlaces,
    pub(crate) scroll: ScrollOffset,
    page: usize,
    focused: bool,
    pub(crate) touched: Option<(usize, Shown)>,
    carried: Vec<Range<usize>>,
    pub(crate) drops: ItemDrops,
}

/// Of the rows on their way, in percent.
const CARRIED_OPACITY: u8 = 45;

impl<'a> Many<'a> {
    /// `built_at` is the offset the list is built for, `page` how many whole rows it shows.
    pub(crate) fn new(
        cx: &ViewCx,
        key: &str,
        state: &'a ListState,
        places: ItemPlaces,
        (built_at, page): (f64, usize),
    ) -> Self {
        let ScrollOffset { x, y: drawn_at } = cx.scroll(key);
        let touched = (state.band(cx, key).is_none())
            .then(|| {
                let places = places.clone();
                cx.pointed_part(key, move |x, y| places.at(x, y, drawn_at))
            })
            .flatten()
            .map(|index| {
                let pressed = cx.is_pressed(key);
                (index, if pressed { Shown::Pressed } else { Shown::Hovered })
            });
        let carried = cx.carried().map_or_else(Vec::new, |_| state.carried());
        Self {
            carried,
            drops: ItemDrops::default(),
            focused: cx.is_focused(key),
            state,
            places,
            scroll: ScrollOffset { x, y: built_at },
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
            node.style.border = if self.drops.under == Some(Some(index)) {
                Some(token(color::ACCENT))
            } else {
                marked.then(|| token(color::FOCUS_RING))
            };
            if let Some((_, shown)) = shown {
                node.style = mem::take(&mut node.style).shown_as(shown);
            }
            if self.carried.iter().any(|rows| rows.contains(&index)) {
                node.style.effects.opacity = Some(CARRIED_OPACITY);
            }
            node
        })
    }

    pub(crate) fn list<Msg: 'static>(
        self,
        list: Element<Msg>,
        hears: &Hears,
        on_input: impl Fn(ListInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let on_input: OnInput<Msg> = Arc::new(on_input);
        let list = list
            .map_node(|mut node| {
                node.style = list_frame();
                if let Some(Extent::Items { many, .. }) = node.state.extent.as_deref_mut() {
                    *many = true;
                }
                node
            })
            .on_event(self.pressed(hears, Arc::clone(&on_input)), EventKind::PointerDown)
            .on_key(self.keys(hears.carries == Carries::Within, Arc::clone(&on_input)));
        let list = if hears.menu {
            let (places, scroll_y, on_input) = (self.places.clone(), self.scroll.y, Arc::clone(&on_input));
            list.on_context_menu(move |press| {
                on_input(ListInput::Menu(ListMenu {
                    item: places.at(press.x, press.y, scroll_y),
                    x: press.window_x,
                    y: press.window_y,
                }))
            })
        } else {
            list
        };
        let list = match &hears.takes {
            Some(takes) if !self.drops.listens => self.taking(list, Arc::clone(takes), Arc::clone(&on_input)),
            _ => self.taking_on_items(list, Arc::clone(&on_input)),
        };
        if hears.carries != Carries::Nothing {
            return self.carrying(list, hears.carries, on_input);
        }
        if !hears.rubber_band {
            return list;
        }
        let (scroll, places, given_up) = (self.scroll, self.places, on_input(ListInput::DropBand));
        let step = move |drag, ended| {
            on_input(ListInput::Band(BandMove {
                step: BandStep { drag, scroll, ended },
                places: places.clone(),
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

    fn carrying<Msg: 'static>(self, list: Element<Msg>, carries: Carries, on_input: OnInput<Msg>) -> Element<Msg> {
        let within = self.drops.listens;
        let (places, scroll_y) = (self.places, self.scroll.y);
        let told = |step| on_input(ListInput::Carry(CarryMove(step)));
        let (let_go, dropped, given_up) = (told(CarryStep::LetGo), on_input.clone(), told(CarryStep::GiveUp));
        let list = list
            .on_pointer_up(let_go)
            .on_drag(move |drag: DragMove| {
                let from = (drag.x - drag.dx, drag.y - drag.dy);
                let at = (drag.x, drag.y);
                on_input(ListInput::Carry(CarryMove(CarryStep::Drag {
                    at,
                    from: drag.started.then(|| (from, places.at(from.0, from.1, scroll_y))),
                    gap: (carries == Carries::Within && within_reach(at, (drag.width, drag.height)))
                        .then(|| places.gap(drag.y, scroll_y))
                        .flatten(),
                    count: places.count(),
                })))
            })
            .on_drop(move |_| dropped(ListInput::Carry(CarryMove(CarryStep::Drop))))
            .on_drag_cancel(given_up)
            .carries()
            .drag_yields_to_scroll();
        match carries {
            Carries::Within => list.drag_scrolls_at_edges(),
            Carries::Out if within => list.carries_within().drag_scrolls_at_edges(),
            _ => list,
        }
    }

    fn pressed<Msg: 'static>(&self, hears: &Hears, on_input: OnInput<Msg>) -> Handler<Msg> {
        let rubber_band = hears.rubber_band && hears.carries == Carries::Nothing;
        // A press on one of them may begin to carry them all, so it changes the selection only with the release.
        let held = (hears.carries != Carries::Nothing).then(|| self.state.chosen.clone());
        let (places, scroll_y) = (self.places.clone(), self.scroll.y);
        Handler::Map(Arc::new(move |data: &EventData| {
            let EventData::PointerDown(press) = data else {
                return None;
            };
            let changes_selection = press.modifiers.ctrl || press.modifiers.shift;
            let at_release = |index: usize| {
                let held = held.as_ref().filter(|held| held.contains(index))?;
                Some(AtRelease::of(press.modifiers, held.len() > 1)?.step(index))
            };
            let input = match places.at(press.x, press.y, scroll_y) {
                Some(index) if press.clicks == 2 && !changes_selection => ListInput::Activate(index),
                Some(index) => match at_release(index) {
                    Some(step) => ListInput::Carry(CarryMove(CarryStep::Hold(step))),
                    None => ListInput::Choose(pressed_step(index, press.modifiers)),
                },
                None if rubber_band && !changes_selection => ListInput::Choose(SelectStep::Nothing),
                None => return None,
            };
            Some(on_input(input))
        }))
    }

    fn keys<Msg: 'static>(
        &self,
        reorders: bool,
        on_input: OnInput<Msg>,
    ) -> impl Fn(Key, Modifiers) -> Option<Msg> + Send + Sync + 'static {
        let (places, cursor, page) = (self.places.clone(), self.state.chosen.cursor(), self.page);
        move |key, modifiers| {
            let count = places.count();
            let input = if reorders && modifiers == Modifiers::ALT && matches!(key, Key::Up | Key::Down) {
                let down = key == Key::Down;
                ListInput::Carry(CarryMove(CarryStep::Nudge { down, count }))
            } else if key == Key::Enter {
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
