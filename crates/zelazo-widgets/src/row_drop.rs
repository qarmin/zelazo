//! Rows of a table or a tree carried away by the pointer, and things of the window let go on a row.

use std::sync::Arc;

use zelazo_app::{DragMove, DragOver, Element, EventData, Handler, Modifiers, ViewCx};
use zelazo_behavior::SelectStep;
use zelazo_ir::{EventKind, NodeKey};

use crate::list_carry::SLOP;

/// Something carried was let go on a table or a tree with `takes_on_rows`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowDrop {
    /// The node it comes from ([`Element::carries`]), by its key in the window; the key of the table itself for its own
    /// rows.
    pub from: NodeKey,
    /// The row it was let go on; `None` beside the rows, or on one that takes nothing while the table as a whole does.
    pub row: Option<usize>,
    /// The modifiers held then (Ctrl to copy instead of moving).
    pub held: Modifiers,
}

/// A step of rows that are carried away, or of something carried over the rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowCarry {
    /// A press on a selected row, which may begin to carry all of them: it changes the selection only with the release.
    Hold(usize, AtRelease),
    /// The button came up.
    LetGo,
    /// The pointer went away with the rows, so the release is no click.
    Away,
    /// Something that would be taken is over this row, or over the whole.
    Over(Option<usize>),
    Dropped(RowDrop),
}

/// What a press on a selected row does to the selection once the button comes up where it went down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtRelease {
    /// The others are let go.
    Alone,
    /// The row is let go, as Ctrl asks.
    Toggled,
}

impl AtRelease {
    /// Of a press on a selected row, `several` of them or this one only; `None` when the press acts at once.
    pub(crate) fn of(modifiers: Modifiers, several: bool) -> Option<Self> {
        match (modifiers.ctrl, modifiers.shift) {
            (false, false) => several.then_some(Self::Alone),
            (true, false) => Some(Self::Toggled),
            (_, true) => None,
        }
    }

    pub(crate) fn step(self, row: usize) -> SelectStep {
        match self {
            Self::Alone => SelectStep::Only(row),
            Self::Toggled => SelectStep::Toggle(row),
        }
    }
}

/// The selected rows in sight of a table or a tree that carries them, for a press on one.
#[derive(Default)]
pub(crate) struct Together {
    pub rows: Vec<usize>,
    /// Whether more than one is selected, in sight or not.
    pub several: bool,
}

impl Together {
    /// The step of a press on `row` that may begin to carry what is selected.
    pub(crate) fn held(&self, row: usize, modifiers: Modifiers) -> Option<RowCarry> {
        let at_release = self.rows.contains(&row).then(|| AtRelease::of(modifiers, self.several));
        at_release.flatten().map(|at_release| RowCarry::Hold(row, at_release))
    }
}

/// The row under the last press, by its place or its id: what a drag from there carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowGrab<Row> {
    row: Option<Row>,
    press: Press,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Press {
    #[default]
    Done,
    Held(AtRelease),
    /// The pointer went away with the rows.
    Away,
}

impl<Row> Default for RowGrab<Row> {
    fn default() -> Self {
        Self {
            row: None,
            press: Press::Done,
        }
    }
}

impl<Row: Clone> RowGrab<Row> {
    pub(crate) fn take(&mut self, row: Option<Row>) {
        *self = Self {
            row,
            press: Press::Done,
        };
    }

    pub(crate) fn hold(&mut self, row: Option<Row>, at_release: AtRelease) {
        *self = Self {
            row,
            press: Press::Held(at_release),
        };
    }

    pub(crate) fn away(&mut self) {
        self.press = Press::Away;
    }

    /// A branch opened or closed: by a press on its mark, which takes no row, or under rows that are on their way.
    pub(crate) fn toggled(&mut self) {
        if self.press != Press::Away {
            self.take(None);
        }
    }

    /// What the press left to do to its row now that the button is up.
    pub(crate) fn let_go(&mut self) -> Option<(Row, AtRelease)> {
        match std::mem::take(&mut self.press) {
            Press::Held(at_release) => self.row.clone().zip(Some(at_release)),
            Press::Done | Press::Away => None,
        }
    }

    pub(crate) fn moved(&mut self, place: impl Fn(Row) -> Option<Row>) {
        self.row = self.row.take().and_then(place);
    }

    pub(crate) fn row(&self) -> Option<&Row> {
        self.row.as_ref()
    }
}

/// Whether the row, or the whole with `None`, takes what is carried from the node of this key.
pub(crate) type TakesOn<'a> = Box<dyn Fn(Option<usize>, &NodeKey) -> bool + 'a>;

/// What of the rows in sight takes the thing that is carried now.
#[derive(Clone, Debug)]
pub(crate) struct Takers {
    rows: Vec<usize>,
    whole: bool,
}

impl Takers {
    /// `None` while nothing is carried. `own` says which rows are on their way when the thing comes from here: none of
    /// them takes itself.
    pub(crate) fn new(
        cx: &ViewCx,
        key: &str,
        takes: &TakesOn<'_>,
        in_sight: &[usize],
        own: impl Fn(usize) -> bool,
    ) -> Option<Self> {
        let from = &cx.carried()?.from;
        let within = cx.carries(key);
        let taken = |&row: &usize| !(within && own(row)) && takes(Some(row), from);
        Some(Self {
            rows: in_sight.iter().copied().filter(taken).collect(),
            whole: takes(None, from),
        })
    }

    /// What takes a thing over `row`: that row, else the whole (`Some(None)`), else nothing.
    pub(crate) fn taker(&self, row: Option<usize>) -> Option<Option<usize>> {
        match row.filter(|row| self.rows.contains(row)) {
            Some(row) => Some(Some(row)),
            None => self.whole.then_some(None),
        }
    }
}

type OnCarry<Msg> = Arc<dyn Fn(RowCarry) -> Msg + Send + Sync>;

/// The node hears what is carried over its rows; `row_at` gives the row at a height of the node.
pub(crate) fn taking<Msg: 'static>(
    node: Element<Msg>,
    takers: Takers,
    row_at: impl Fn(f32) -> Option<usize> + Send + Sync + 'static,
    told: OnCarry<Msg>,
) -> Element<Msg> {
    node.on_drag_over(move |drag| {
        let step = match drag {
            DragOver::Over(offered) => RowCarry::Over(takers.taker(row_at(offered.y))?),
            DragOver::Dropped(offered) => RowCarry::Dropped(RowDrop {
                from: offered.from.clone(),
                row: takers.taker(row_at(offered.y))?,
                held: offered.held,
            }),
            DragOver::Left => return None,
        };
        Some(told(step))
    })
}

/// A drag from the rows of the node carries them over the window.
pub(crate) fn carrying<Msg: 'static>(node: Element<Msg>, told: &OnCarry<Msg>) -> Element<Msg> {
    let away = Arc::clone(told);
    let drag = Handler::Map(Arc::new(move |data: &EventData| match data {
        EventData::Drag(DragMove { way: (x, y), .. }) => (x.hypot(*y) >= SLOP).then(|| away(RowCarry::Away)),
        _ => None,
    }));
    node.on_pointer_up(told(RowCarry::LetGo))
        .on_event(drag, EventKind::Drag)
        .carries_within()
        .drag_scrolls_at_edges()
        .drag_yields_to_scroll()
}

/// The row that would take what the pointer holds over the node `key`, or the whole (`Some(None)`).
pub(crate) fn taker_under(
    cx: &ViewCx,
    key: &str,
    takers: Option<&Takers>,
    row_at: impl Fn(f32) -> Option<usize>,
) -> Option<Option<usize>> {
    let (_, y) = cx.carried_over(key)?;
    takers?.taker(row_at(y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_that_takes_nothing_leaves_it_to_the_whole() {
        let takers = |whole| Takers { rows: vec![2], whole };
        assert_eq!(takers(false).taker(Some(2)), Some(Some(2)));
        assert_eq!(takers(false).taker(Some(1)), None);
        assert_eq!(takers(true).taker(Some(1)), Some(None));
        assert_eq!(takers(true).taker(None), Some(None));
    }

    #[test]
    fn a_held_row_changes_the_selection_only_when_it_went_nowhere() {
        let mut grab = RowGrab::default();
        grab.hold(Some(3), AtRelease::Alone);
        grab.away();
        assert_eq!((grab.let_go(), grab.row()), (None, Some(&3)));
        grab.hold(Some(4), AtRelease::Toggled);
        assert_eq!((grab.let_go(), grab.let_go()), (Some((4, AtRelease::Toggled)), None));
    }
}
