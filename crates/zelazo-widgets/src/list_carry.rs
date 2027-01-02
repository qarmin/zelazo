//! Rows of a list carried to another place in it, and things of the window let go between them.

use std::ops::Range;

use zelazo_behavior::{MultiSelection, SelectStep};
use zelazo_ir::NodeKey;

use crate::row_drop::RowDrop;

/// How far the pointer goes from the press before the rows come along: a hand that shakes still clicks.
pub(crate) const SLOP: f32 = 4.0;
/// How far outside of the list the pointer still points between its rows; further away they stay where they were.
const REACH: f32 = 40.0;

/// Rows that went to another place of their list, all of them together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowsMoved {
    /// Where they were, in order.
    pub rows: Vec<Range<usize>>,
    /// They stand before the row that was here; the number of rows for the end of the list.
    pub before: usize,
}

impl RowsMoved {
    /// Does the same to what the rows show.
    pub fn apply<T>(&self, items: &mut Vec<T>) {
        let mut carried = Vec::new();
        let mut others = Vec::with_capacity(items.len());
        for (index, item) in items.drain(..).enumerate() {
            if self.takes(index) {
                carried.push(item);
            } else {
                others.push(item);
            }
        }
        let at = self.first().min(others.len());
        others.splice(at..at, carried);
        *items = others;
    }

    /// Where the row that was at `row` is now.
    pub fn place(&self, row: usize) -> usize {
        let carried_above = self.carried_before(row);
        if self.takes(row) {
            self.first() + carried_above
        } else {
            let left = row - carried_above;
            left + if row < self.before { 0 } else { self.count() }
        }
    }

    pub fn count(&self) -> usize {
        self.rows.iter().map(ExactSizeIterator::len).sum()
    }

    fn takes(&self, row: usize) -> bool {
        self.rows.iter().any(|range| range.contains(&row))
    }

    fn carried_before(&self, row: usize) -> usize {
        self.rows
            .iter()
            .map(|range| range.end.min(row).saturating_sub(range.start))
            .sum()
    }

    /// The place of the first of them.
    fn first(&self) -> usize {
        self.before - self.carried_before(self.before)
    }

    fn changes(&self) -> bool {
        match self.rows.as_slice() {
            [] => false,
            [one] => !(one.start..=one.end).contains(&self.before),
            _ => true,
        }
    }
}

/// A step of rows being carried, or of something carried over the list.
#[derive(Clone, Debug, PartialEq)]
pub struct CarryMove(pub(crate) CarryStep);

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CarryStep {
    /// A press on a selected row, which may begin to carry all of them, and what it does if it does not.
    Hold(SelectStep),
    LetGo,
    Drag {
        at: (f32, f32),
        /// On the first step: where the button went down and on which row.
        from: Option<((f32, f32), Option<usize>)>,
        /// The place between the rows the pointer is nearest to.
        gap: Option<usize>,
        count: usize,
    },
    Drop,
    GiveUp,
    Nudge {
        down: bool,
        count: usize,
    },
    /// Something from outside is over the list.
    Offer(usize),
    OfferLeft,
    Dropped {
        from: NodeKey,
        gap: usize,
    },
    /// Something an item, or the list as a whole, would take is over it.
    OverItem,
    DroppedOn(RowDrop),
}

/// What [`CarryState::apply`] asks for.
#[derive(Debug, PartialEq)]
pub(crate) enum Carried {
    Nothing,
    Select(SelectStep),
    Rows(RowsMoved),
    Dropped { from: NodeKey, before: usize },
    DroppedOn(RowDrop),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CarryState {
    held: Option<SelectStep>,
    drag: Option<Drag>,
    gap: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
struct Drag {
    from: (f32, f32),
    row: usize,
    /// With another number of rows the ones carried may be others, so the drag is given up.
    count: usize,
    moving: bool,
}

impl CarryState {
    pub(crate) fn apply(&mut self, step: CarryStep, chosen: &MultiSelection) -> Carried {
        match step {
            CarryStep::Hold(step) => self.held = Some(step),
            CarryStep::LetGo => {
                if let Some(step) = self.held.take() {
                    return Carried::Select(step);
                }
            }
            CarryStep::Drag { at, from, gap, count } => {
                if let Some((from, row)) = from {
                    self.drag = row.map(|row| Drag {
                        from,
                        row,
                        count,
                        moving: false,
                    });
                }
                self.drag = self.drag.take().filter(|drag| drag.count == count);
                if let Some(drag) = &mut self.drag {
                    drag.moving |= (at.0 - drag.from.0).hypot(at.1 - drag.from.1) >= SLOP;
                    if drag.moving {
                        self.held = None;
                    }
                }
                self.gap = gap.filter(|_| self.is_moving());
            }
            CarryStep::Drop => {
                let gap = self.gap.take();
                if let Some((drag, before)) = self.drag.take().zip(gap) {
                    let rows = carried_rows(chosen, drag.row);
                    return moved(RowsMoved { rows, before });
                }
            }
            CarryStep::GiveUp => *self = Self::default(),
            CarryStep::Nudge { down, count } => return nudged(chosen, down, count),
            CarryStep::Offer(gap) => self.gap = Some(gap),
            CarryStep::OverItem => {}
            CarryStep::DroppedOn(drop) => return Carried::DroppedOn(drop),
            CarryStep::OfferLeft => self.gap = None,
            CarryStep::Dropped { from, gap } => {
                self.gap = None;
                return Carried::Dropped { from, before: gap };
            }
        }
        Carried::Nothing
    }

    /// Where the line is drawn that says where the rows would land.
    pub(crate) fn gap(&self) -> Option<usize> {
        self.gap
    }

    pub(crate) fn is_moving(&self) -> bool {
        self.drag.as_ref().is_some_and(|drag| drag.moving)
    }

    /// The rows on their way.
    pub(crate) fn rows(&self, chosen: &MultiSelection) -> Vec<Range<usize>> {
        let drag = self.drag.as_ref().filter(|drag| drag.moving);
        drag.map_or_else(Vec::new, |drag| carried_rows(chosen, drag.row))
    }
}

/// All the selected rows, or the one that was pressed where it is not selected.
fn carried_rows(chosen: &MultiSelection, row: usize) -> Vec<Range<usize>> {
    if chosen.contains(row) {
        chosen.ranges().to_vec()
    } else {
        vec![Range {
            start: row,
            end: row + 1,
        }]
    }
}

fn moved(moved: RowsMoved) -> Carried {
    if moved.changes() {
        Carried::Rows(moved)
    } else {
        Carried::Nothing
    }
}

/// The selected rows go one row up or down; rows apart from each other come together first.
fn nudged(chosen: &MultiSelection, down: bool, count: usize) -> Carried {
    let rows = chosen.ranges().to_vec();
    let (Some(first), Some(last)) = (
        rows.first().map(|range| range.start),
        rows.last().map(|range| range.end),
    ) else {
        return Carried::Nothing;
    };
    let before = if down {
        last.saturating_add(1).min(count)
    } else {
        first.saturating_sub(1)
    };
    moved(RowsMoved { rows, before })
}

/// Whether a pointer at `(x, y)` of a box `(width, height)` large still means a place in it.
pub(crate) fn within_reach((x, y): (f32, f32), (width, height): (f32, f32)) -> bool {
    (-REACH..=width + REACH).contains(&x) && (-REACH..=height + REACH).contains(&y)
}

#[cfg(test)]
#[expect(clippy::single_range_in_vec_init, reason = "one run of rows is a list of one range")]
mod tests {
    use super::*;

    fn letters(moved: &RowsMoved) -> String {
        let mut items: Vec<char> = ('a'..='f').collect();
        let before = items.clone();
        moved.apply(&mut items);
        for (row, item) in before.iter().enumerate() {
            assert_eq!(items[moved.place(row)], *item, "{moved:?} row {row}");
        }
        items.into_iter().collect()
    }

    #[test]
    fn rows_apart_from_each_other_land_together() {
        let moved = |rows: &[Range<usize>], before| {
            letters(&RowsMoved {
                rows: rows.to_vec(),
                before,
            })
        };
        assert_eq!(moved(&[0..1, 3..5], 6), "bcfade");
        assert_eq!(moved(&[0..1, 3..5], 2), "badecf");
        assert_eq!(moved(&[4..6], 0), "efabcd");
        assert_eq!(moved(&[1..2], 3), "acbdef");
        assert_eq!(moved(&[1..2, 4..5], 1), "abecdf");
    }

    #[test]
    fn a_row_let_go_beside_itself_moves_nothing() {
        let moved = |before| {
            RowsMoved {
                rows: vec![2..4],
                before,
            }
            .changes()
        };
        assert_eq!([1, 2, 3, 4, 5].map(moved), [true, false, false, false, true]);
    }

    #[test]
    fn keys_stop_at_the_ends_and_bring_rows_together() {
        let mut chosen = MultiSelection::default();
        chosen.add(0..2);
        assert_eq!(nudged(&chosen, false, 6), Carried::Nothing);
        chosen.add(5..6);
        let gathered = |down| match nudged(&chosen, down, 6) {
            Carried::Rows(moved) => letters(&moved),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            (gathered(false).as_str(), gathered(true).as_str()),
            ("abfcde", "cdeabf")
        );
        assert_eq!(nudged(&MultiSelection::default(), true, 6), Carried::Nothing);
    }

    #[test]
    fn a_drag_is_given_up_when_rows_come_or_go() {
        let mut state = CarryState::default();
        let drag = |y: f32, first: bool, count| CarryStep::Drag {
            at: (0.0, y),
            from: first.then_some(((0.0, 10.0), Some(1))),
            gap: Some(4),
            count,
        };
        let chosen = MultiSelection::default();
        state.apply(drag(12.0, true, 6), &chosen);
        assert_eq!(state.gap(), None, "a hand that shakes");
        state.apply(drag(90.0, false, 6), &chosen);
        assert_eq!((state.gap(), state.rows(&chosen)), (Some(4), vec![1..2]));
        state.apply(drag(91.0, false, 5), &chosen);
        assert_eq!(state.apply(CarryStep::Drop, &chosen), Carried::Nothing);
    }
}
