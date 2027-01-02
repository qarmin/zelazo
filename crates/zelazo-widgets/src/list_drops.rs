//! Things of the window let go on an item of a list or a grid, as files on the icon of a folder.

use std::ops::Range;

use zelazo_app::{DragOver, Element, ViewCx};
use zelazo_ir::{NodeKey, tokens::color};

use crate::{
    list_carry::{CarryMove, CarryStep},
    list_many::{ListInput, Many, OnInput, Takes},
    row_drop::{RowDrop, Takers, TakesOn},
    virtual_grid::VirtualGrid,
    virtual_list::VirtualList,
};

/// What of a list takes the thing carried now, and which part of it the pointer is over.
#[derive(Clone, Default)]
pub(crate) struct ItemDrops {
    /// Whether the items could take anything.
    pub listens: bool,
    pub takers: Option<Takers>,
    /// `Some(None)` for the list as a whole.
    pub under: Option<Option<usize>>,
}

impl<'a> VirtualList<'a> {
    /// With `build_many` or `build_keyed_many`: what is dragged from a node that [`Element::carries`] can be let go on the
    /// items `takes` says yes to, and with `None` on the list as a whole: beside the items and on those that do not take it.
    /// What would take it gets a frame, and a drop is told with [`crate::ListOutcome::DroppedOn`]. It is asked about the
    /// items in sight. The items of a list that [carries](Self::carries_rows) them can go into each other, a selected one
    /// never takes the selection it is in. Takes the place of `takes_dropped`.
    #[must_use]
    pub fn takes_on_items(mut self, takes: impl Fn(Option<usize>, &NodeKey) -> bool + 'a) -> Self {
        self.takes_on = Some(Box::new(takes));
        self
    }
}

impl<'a> VirtualGrid<'a> {
    /// With `build_many`: what is carried over the window can be let go on the cells (see [`VirtualList::takes_on_items`]).
    #[must_use]
    pub fn takes_on_cells(mut self, takes: impl Fn(Option<usize>, &NodeKey) -> bool + 'a) -> Self {
        self.list = self.list.takes_on_items(takes);
        self
    }
}

impl Many<'_> {
    pub(crate) fn with_drops(
        mut self,
        cx: &ViewCx,
        key: &str,
        takes: Option<&TakesOn<'_>>,
        in_sight: Range<usize>,
    ) -> Self {
        let Some(takes) = takes else { return self };
        let in_sight: Vec<usize> = in_sight.collect();
        let takers = Takers::new(cx, key, takes, &in_sight, |item| self.state.chosen.contains(item));
        let under = cx
            .carried_over(key)
            .and_then(|(x, y)| takers.as_ref()?.taker(self.places.at(x, y, self.scroll.y)));
        if takers.is_some() {
            self.touched = None;
        }
        self.drops = ItemDrops {
            listens: true,
            takers,
            under,
        };
        self
    }

    pub(crate) fn taking_on_items<Msg: 'static>(&self, list: Element<Msg>, on_input: OnInput<Msg>) -> Element<Msg> {
        let Some(takers) = self.drops.takers.clone() else {
            return list;
        };
        let (places, scroll_y) = (self.places.clone(), self.scroll.y);
        let list = list.on_drag_over(move |drag| {
            let step = match drag {
                DragOver::Over(offered) => {
                    takers.taker(places.at(offered.x, offered.y, scroll_y))?;
                    CarryStep::OverItem
                }
                DragOver::Dropped(offered) => CarryStep::DroppedOn(RowDrop {
                    from: offered.from.clone(),
                    row: takers.taker(places.at(offered.x, offered.y, scroll_y))?,
                    held: offered.held,
                }),
                DragOver::Left => return None,
            };
            Some(on_input(ListInput::Carry(CarryMove(step))))
        });
        if self.drops.under == Some(None) {
            list.style_with(|mut style| {
                style.border = Some(color::ACCENT.into());
                style
            })
        } else {
            list
        }
    }

    pub(crate) fn taking<Msg: 'static>(
        &self,
        list: Element<Msg>,
        takes: Takes,
        on_input: OnInput<Msg>,
    ) -> Element<Msg> {
        let (places, scroll_y) = (self.places.clone(), self.scroll.y);
        list.on_drag_over(move |drag| {
            let step = match drag {
                DragOver::Over(offered) if takes(&offered.from) => CarryStep::Offer(places.gap(offered.y, scroll_y)?),
                DragOver::Dropped(offered) if takes(&offered.from) => CarryStep::Dropped {
                    from: offered.from.clone(),
                    gap: places.gap(offered.y, scroll_y)?,
                },
                DragOver::Over(_) | DragOver::Dropped(_) => return None,
                DragOver::Left => CarryStep::OfferLeft,
            };
            Some(on_input(ListInput::Carry(CarryMove(step))))
        })
    }
}
