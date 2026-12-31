//! A list whose rows the user puts in another order: by dragging a row's grip, the others making room for it, or with
//! Up and Down on the grip.

use std::sync::Arc;

use zelazo_app::{DragMove, Element, Key, Space, ViewCx};
use zelazo_ir::{
    Align, Cursor, Dimension, Edges, FlexDirection, Layer, LayoutStyle, NodeKey, Role, Style,
    tokens::{color, elevation, motion, radius},
};

use crate::{
    icons::{Glyph, glyph},
    style::{boxed, token, veiled},
};

const GRIP: f32 = 16.0;
/// Around the picture, so a pointer finds the grip easily.
const GRIP_ROOM: f32 = 4.0;
/// The same for a finger.
const FINGER_ROOM: f32 = 12.0;

/// A row that went from one place of the list to another, counted from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moved {
    pub from: usize,
    pub to: usize,
}

impl Moved {
    /// Does the same to what the rows show. Places past the end leave it as it is.
    pub fn apply<T>(self, items: &mut [T]) {
        let Self { from, to } = self;
        if from < to {
            if let Some(range) = items.get_mut(from..=to) {
                range.rotate_left(1);
            }
        } else if let Some(range) = items.get_mut(to..=from) {
            range.rotate_right(1);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ReorderInput {
    /// The grip of the row at `place`, counted as the list shows them now, was dragged.
    Drag {
        place: usize,
        /// Where the pointer is in the grip as it is drawn.
        y: f32,
        /// Where in the grip the pointer went down, on the first step of a drag.
        grabbed: Option<f32>,
        row_height: f32,
    },
    Drop,
    /// Escape, or a finger that was taken away: the row goes back.
    Cancel,
    /// Up or Down on the grip of the row at `place`.
    Step {
        place: usize,
        down: bool,
    },
}

/// The row being dragged, if any.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReorderState {
    dragged: Option<Dragged>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Dragged {
    from: usize,
    /// How many rows there were: with another number `from` may be another row, so the drag is given up.
    count: usize,
    /// The place it would take now.
    to: usize,
    /// Where in the grip the pointer took it.
    grabbed: f32,
    /// Where the row is drawn, down from the place it would take.
    offset: f32,
}

impl ReorderState {
    /// What changed the order for good: the application does it to its items with [`Moved::apply`]. `count` is how
    /// many rows the list has.
    pub fn apply(&mut self, input: ReorderInput, count: usize) -> Option<Moved> {
        match input {
            ReorderInput::Drag {
                place,
                y,
                grabbed,
                row_height,
            } => {
                if let Some(grabbed) = grabbed {
                    self.dragged = Some(Dragged {
                        from: place,
                        count,
                        to: place,
                        grabbed,
                        offset: 0.0,
                    });
                }
                self.dragged = self.dragged_of(count);
                if let Some(dragged) = &mut self.dragged {
                    dragged.follow(y, row_height, count);
                }
                None
            }
            ReorderInput::Drop => {
                let dragged = self.dragged_of(count);
                self.dragged = None;
                let Dragged { from, to, .. } = dragged?;
                (from != to).then_some(Moved { from, to })
            }
            ReorderInput::Cancel => {
                self.dragged = None;
                None
            }
            ReorderInput::Step { place, down } => {
                let to = if down { place + 1 } else { place.checked_sub(1)? };
                (to < count && self.dragged_of(count).is_none()).then_some(Moved { from: place, to })
            }
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.dragged.is_some()
    }

    fn dragged_of(&self, count: usize) -> Option<Dragged> {
        self.dragged.filter(|dragged| dragged.count == count)
    }

    /// The rows in the order they are shown, by where they are in the application's items.
    fn order(&self, count: usize) -> Vec<usize> {
        let mut order: Vec<usize> = (0..count).collect();
        if let Some(Dragged { from, to, .. }) = self.dragged_of(count) {
            Moved { from, to }.apply(&mut order);
        }
        order
    }
}

impl Dragged {
    /// The pointer is at `y` of the grip as drawn: the row goes along, and takes the place its middle is over.
    fn follow(&mut self, y: f32, row_height: f32, count: usize) {
        let drawn = self.to as f32 * row_height + self.offset;
        let last = (count.saturating_sub(1) as f32 * row_height).max(0.0);
        let top = (drawn + y - self.grabbed).clamp(0.0, last);
        self.to = ((top / row_height).round() as usize).min(count.saturating_sub(1));
        self.offset = top - self.to as f32 * row_height;
    }
}

/// A row of a [`reorder_list`].
pub struct ReorderRow<Msg> {
    /// What keeps the row itself wherever it is, such as the id of what it shows.
    pub id: String,
    /// What a screen reader calls it.
    pub name: String,
    pub content: Element<Msg>,
}

/// The rows, each `row_height` tall with a grip before its content. While a row is dragged the others make room where
/// it would land; the application changes its items when it is dropped (`ReorderState::apply`). The keys are
/// `<key>-row-<id>` and `<key>-grip-<id>`.
pub fn reorder_list<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    name: impl Into<String>,
    row_height: f32,
    rows: impl IntoIterator<Item = ReorderRow<Msg>>,
    state: &ReorderState,
    on_input: impl Fn(ReorderInput) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let on_input: Arc<dyn Fn(ReorderInput) -> Msg + Send + Sync> = Arc::new(on_input);
    let mut rows: Vec<Option<ReorderRow<Msg>>> = rows.into_iter().map(Some).collect();
    let order = state.order(rows.len());
    let held = state.dragged_of(rows.len());
    let shown = order.into_iter().enumerate().filter_map(|(place, index)| {
        let row = rows.get_mut(index)?.take()?;
        let dragged = held.filter(|dragged| dragged.from == index);
        Some(shown_row(
            cx,
            key,
            (place, row_height),
            row,
            (held.is_some(), dragged),
            &on_input,
        ))
    });
    Element::new(key, Role::List)
        .named(name.into())
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .with_children(shown)
}

/// The part of a row a finger takes it by in a list with [`crate::VirtualList::reorderable`], where a drag of the rest of
/// the row scrolls; a mouse takes the row anywhere.
pub fn row_grip<Msg: 'static>(key: impl Into<NodeKey>) -> Element<Msg> {
    let key = key.into();
    let picture = glyph(NodeKey::joined(key.as_str(), "-icon").as_str(), Glyph::Grip, GRIP);
    Element::container(key)
        .layout(LayoutStyle {
            padding: Edges::all(FINGER_ROOM),
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .cursor(Cursor::Grab)
        .child(picture)
        .grip()
}

fn shown_row<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    (place, height): (usize, f32),
    row: ReorderRow<Msg>,
    (reordering, dragged): (bool, Option<Dragged>),
    on_input: &Arc<dyn Fn(ReorderInput) -> Msg + Send + Sync>,
) -> Element<Msg> {
    let mut style = match dragged {
        Some(_) => boxed(color::SURFACE, Some(color::BORDER), radius::SM),
        None => Style::default(),
    };
    let mut layout = LayoutStyle {
        direction: cx.row_direction(),
        align_items: Align::Center,
        gap: cx.space(Space::Sm),
        shrink: 0.0,
        ..LayoutStyle::default()
    };
    layout.size.height = Dimension::Px(height);
    let grip = grip(cx, key, (place, height), &row, dragged.is_some(), on_input);
    let element = Element::new(format!("{key}-row-{}", row.id), Role::ListItem).named(row.name);
    let element = match dragged {
        Some(dragged) => {
            style = style.translate(0.0, dragged.offset);
            style.effects.elevation = Some(token(elevation::HIGH));
            element.layer(Layer::Drag)
        }
        // Only while the order changes under the pointer: a list changed by anything else shows it at once.
        None if reordering => {
            style.effects.motion = Some(token(motion::QUICK));
            style = style.travels();
            element
        }
        None => element,
    };
    element.layout(layout).style(style).child(grip).child(row.content)
}

fn grip<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    (place, row_height): (usize, f32),
    row: &ReorderRow<Msg>,
    dragged: bool,
    on_input: &Arc<dyn Fn(ReorderInput) -> Msg + Send + Sync>,
) -> Element<Msg> {
    let key = NodeKey::formatted(format_args!("{key}-grip-{}", row.id));
    let (on_drag, on_key) = (Arc::clone(on_input), Arc::clone(on_input));
    let picture = glyph(NodeKey::joined(key.as_str(), "-icon").as_str(), Glyph::Grip, GRIP);
    let mut style = veiled(cx);
    style.foreground = Some(token(color::ON_SURFACE_MUTED));
    Element::new(key, Role::Button)
        .named(row.name.clone())
        .layout(LayoutStyle {
            padding: Edges::all(GRIP_ROOM),
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(style)
        .cursor(if dragged { Cursor::Grabbing } else { Cursor::Grab })
        .child(picture)
        .on_drag(move |drag: DragMove| {
            on_drag(ReorderInput::Drag {
                place,
                y: drag.y,
                grabbed: drag.started.then_some(drag.y - drag.dy),
                row_height,
            })
        })
        .drag_scrolls_at_edges()
        .on_drop({
            let dropped = on_input(ReorderInput::Drop);
            move |_| dropped.clone()
        })
        .on_drag_cancel(on_input(ReorderInput::Cancel))
        .on_key(move |key, modifiers| match key {
            Key::Up | Key::Down if modifiers == zelazo_app::Modifiers::NONE => Some(on_key(ReorderInput::Step {
                place,
                down: key == Key::Down,
            })),
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: f32 = 40.0;

    /// Takes the row at `place` and moves the pointer by each of `steps`, the grip going along with it as on screen.
    fn drag(state: &mut ReorderState, place: usize, steps: &[f32]) {
        let top = |state: &ReorderState| {
            let Dragged { to, offset, .. } = state.dragged.unwrap();
            to as f32 * ROW + offset
        };
        let mut pointer = place as f32 * ROW + 10.0;
        let mut grabbed = Some(10.0);
        for step in steps {
            pointer += step;
            let grip = if grabbed.is_some() {
                place as f32 * ROW
            } else {
                top(state)
            };
            let y = pointer - grip;
            assert_eq!(
                state.apply(
                    ReorderInput::Drag {
                        place,
                        y,
                        grabbed,
                        row_height: ROW
                    },
                    4
                ),
                None
            );
            grabbed = None;
        }
    }

    #[test]
    fn a_row_takes_the_place_its_middle_is_over() {
        let mut state = ReorderState::default();
        drag(&mut state, 0, &[19.0]);
        assert_eq!(state.order(4), [0, 1, 2, 3], "not half way yet");
        drag(&mut state, 0, &[19.0, 2.0]);
        assert_eq!(state.order(4), [1, 0, 2, 3]);
        assert_eq!(state.dragged.unwrap().offset, -19.0);
        drag(&mut state, 0, &[21.0, 60.0, 3.0]);
        assert_eq!(state.order(4), [1, 2, 0, 3]);
        assert_eq!(state.apply(ReorderInput::Drop, 4), Some(Moved { from: 0, to: 2 }));
        assert!(!state.is_dragging());
    }

    #[test]
    fn a_row_stays_in_the_list_and_is_under_the_pointer_again_when_that_comes_back() {
        let mut state = ReorderState::default();
        drag(&mut state, 3, &[900.0]);
        assert_eq!((state.order(4), state.dragged.unwrap().offset), (vec![0, 1, 2, 3], 0.0));
        drag(&mut state, 3, &[900.0, -905.0]);
        assert_eq!(state.dragged.unwrap().offset, -5.0);
        drag(&mut state, 3, &[-900.0]);
        assert_eq!(state.order(4), [3, 0, 1, 2]);
    }

    #[test]
    fn a_height_that_is_none_does_not_panic() {
        for row_height in [0.0, -20.0, f32::NAN] {
            let mut state = ReorderState::default();
            let (place, grabbed) = (1, Some(5.0));
            state.apply(
                ReorderInput::Drag {
                    place,
                    y: 40.0,
                    grabbed,
                    row_height,
                },
                4,
            );
            assert!(state.is_dragging());
        }
    }

    #[test]
    fn a_drag_given_up_moves_nothing_more() {
        let mut state = ReorderState::default();
        drag(&mut state, 3, &[-60.0]);
        state.apply(ReorderInput::Cancel, 4);
        let rest = ReorderInput::Drag {
            place: 3,
            y: -40.0,
            grabbed: None,
            row_height: ROW,
        };
        state.apply(rest, 4);
        assert_eq!(state.order(4), [0, 1, 2, 3]);
        assert_eq!(state.apply(ReorderInput::Drop, 4), None);
    }

    #[test]
    fn a_drag_is_given_up_when_rows_come_or_go() {
        let mut state = ReorderState::default();
        drag(&mut state, 1, &[60.0]);
        assert_eq!(state.order(3), [0, 1, 2], "the row at that place may be another one");
        assert_eq!(state.apply(ReorderInput::Drop, 3), None);
        drag(&mut state, 1, &[60.0]);
        let step = ReorderInput::Step { place: 0, down: true };
        assert_eq!(
            state.apply(step, 3),
            Some(Moved { from: 0, to: 1 }),
            "nothing holds the grip"
        );
    }

    #[test]
    fn keys_move_a_row_by_one_and_stop_at_the_ends() {
        let mut state = ReorderState::default();
        let mut step = |place, down| state.apply(ReorderInput::Step { place, down }, 4);
        assert_eq!(step(1, true), Some(Moved { from: 1, to: 2 }));
        assert_eq!(step(1, false), Some(Moved { from: 1, to: 0 }));
        assert_eq!((step(0, false), step(3, true)), (None, None));
    }

    #[test]
    fn moving_an_item_shifts_only_those_between() {
        let moved = |from, to| {
            let mut items = ['a', 'b', 'c', 'd'];
            Moved { from, to }.apply(&mut items);
            items.iter().collect::<String>()
        };
        assert_eq!((moved(0, 2).as_str(), moved(3, 1).as_str()), ("bcad", "adbc"));
        assert_eq!((moved(1, 1).as_str(), moved(0, 9).as_str()), ("abcd", "abcd"));
    }
}
