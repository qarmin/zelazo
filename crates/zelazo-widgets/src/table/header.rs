use std::sync::Arc;

use zelazo_app::{Element, EventData, Handler, Space};
use zelazo_ir::{
    Align, Cursor, Dimension, Edges, EventKind, Justify, LayoutStyle, NodeKey, Overflow, PanAxis, Position, Role, Size,
    State, Value, WritingDirection, tokens::color,
};

use super::{GRIP, Table, body_key, columns::Place, fit::Fitted};
use crate::{
    direction::sides,
    grip::follow,
    icons::{Glyph, glyph},
    style::colored,
    table_column::{MIN_COLUMN_WIDTH, TableColumn},
    table_input::{SortOrder, TableInput},
};

const SORT_GLYPH: f32 = 12.0;

/// A field as wide as the column it is in, however narrow: alone it asks for room for some characters.
pub(super) fn fills<Msg>(field: Element<Msg>) -> Element<Msg> {
    field.grow().map_node(|mut node| {
        node.layout.min_size.width = Dimension::Px(0.0);
        node
    })
}

impl Table<'_> {
    pub(super) fn header<Msg: 'static>(
        &self,
        under: impl Fn(&Place<'_>) -> Option<Element<Msg>>,
        fitted: Option<Fitted>,
        on_input: &Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> Element<Msg> {
        let shown = self.shown();
        let sight = self.sight();
        // One more on each side, for the keyboard to go on to: the table then scrolls there.
        let near = |at: usize| {
            let seen = |place: &Place<'_>| sight.is_none_or(|sight| place.is_in(sight));
            let around = at.saturating_sub(1)..(at + 2).min(shown.len());
            shown.get(around).is_some_and(|around| around.iter().any(seen))
        };
        let mut cells = Vec::with_capacity(shown.len() * 2);
        let mut still = Vec::new();
        for (at, place) in shown.iter().enumerate() {
            let below = under(place);
            if !near(at) && !self.is_held(place, below.as_ref()) {
                continue;
            }
            let mut head = self.title_cell(place);
            if self.reorderable && !self.disabled && !place.column.titles {
                head = movable(head, &shown, at, self.cx.direction(), on_input);
            }
            let below = below.map(|field| self.under_title(place, field));
            let part = if place.frozen { &mut still } else { &mut cells };
            part.extend([Some(head), below].into_iter().flatten());
        }
        let grips = if self.disabled { 0 } else { shown.len() };
        let per_part = self.per_part();
        for (at, place) in shown.iter().enumerate().take(grips) {
            let &Place {
                index,
                column,
                width,
                start,
                frozen,
                ..
            } = place;
            if !near(at) && !self.is_held::<Msg>(place, None) {
                continue;
            }
            let on_input = Arc::clone(on_input);
            let direction = self.cx.direction();
            let fitted = fitted
                .filter(|fitted| fitted.column == index)
                .map(|fitted| fitted.width);
            let resize = move |data: &EventData| {
                let width = match data {
                    EventData::DoublePress => fitted?,
                    // The second press of a hand that trembles is still a double click and no drag.
                    EventData::Drag(drag) if drag.clicks == 2 => fitted?,
                    EventData::Drag(drag) => {
                        let by = if drag.dx == 0.0 {
                            to_resting_pointer(drag.x)
                        } else {
                            follow(drag.dx, drag.x, GRIP)
                        };
                        width
                            + match direction {
                                WritingDirection::Ltr => by,
                                WritingDirection::Rtl => -by,
                            }
                    }
                    EventData::SetValue(width) => *width as f32,
                    _ => return None,
                };
                Some(on_input(TableInput::Resize {
                    column: index,
                    width: width.max(MIN_COLUMN_WIDTH),
                    per_part,
                }))
            };
            let resize: Arc<dyn Fn(&EventData) -> Option<Msg> + Send + Sync> = Arc::new(resize);
            let part = if frozen { &mut still } else { &mut cells };
            part.push(
                Element::container(self.grip_key(column))
                    .layout(self.placed(start + width - GRIP / 2.0, GRIP, self.rows.header))
                    .cursor(Cursor::ColResize)
                    .state(State {
                        value: Some(Value::Number(f64::from(width))),
                        ..State::default()
                    })
                    .keeps_focus()
                    .drags_along(PanAxis::Horizontal)
                    .drag_scrolls_at_edges()
                    .child(
                        Element::container(NodeKey::formatted(format_args!("{}-edge-{}", self.key, column.key)))
                            .layout(LayoutStyle {
                                margin: Edges {
                                    top: 7.0,
                                    ..Edges::default()
                                },
                                ..self.placed((GRIP - 1.0) / 2.0, 1.0, self.rows.header - 14.0)
                            })
                            .style(colored(Some(color::BORDER), None)),
                    )
                    .on_event(Handler::Map(Arc::clone(&resize)), EventKind::DoublePress)
                    .on_event(Handler::Map(Arc::clone(&resize)), EventKind::Drag)
                    .on_event(Handler::Map(resize), EventKind::SetValue),
            );
        }
        let body = body_key(&self.key);
        let head = self.rows.head();
        let strip = Element::new(NodeKey::joined(&self.key, "-header-strip"), Role::Row).with_children(cells);
        let header = Element::container(NodeKey::joined(&self.key, "-header"))
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(head),
                },
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(colored(Some(color::SURFACE_VARIANT), None));
        let (width, scrolled) = (self.total_width() + GRIP, self.scrolled_on());
        if still.is_empty() {
            return header
                .scrolls_with(body)
                .child(strip.layout(self.placed(-scrolled, width, head)));
        }
        // A box of their own for the titles that move, so that none shows beside or gets the focus under the others.
        let edge = self.still_width();
        let (left, right) = sides(self.cx, Some(edge), Some(0.0));
        let moving = Element::container(NodeKey::joined(&self.key, "-header-moving"))
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: Some(0.0),
                    left,
                    right,
                    bottom: Some(0.0),
                },
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .scrolls_with(body)
            .child(strip.layout(self.placed(-scrolled - edge, width, head)));
        let still = Element::new(NodeKey::joined(&self.key, "-header-still"), Role::Row)
            .layout(self.placed(0.0, edge + GRIP / 2.0, head))
            .with_children(still);
        header.child(moving).child(still)
    }

    /// Whether a drag or the keyboard is at the header of a column, so that it has to stay while it is out of sight.
    fn is_held<Msg>(&self, place: &Place<'_>, below: Option<&Element<Msg>>) -> bool {
        let focused = || self.cx.focused().filter(|focused| focused.takes_text);
        self.cx.is_pressed(self.grip_key(place.column).as_str())
            || self.cx.is_pressed(self.head_key(place.column).as_str())
            || below.is_some_and(|field| focused().is_some_and(|focused| field.node().key.as_str() == focused.key))
    }

    fn head_key(&self, column: &TableColumn) -> NodeKey {
        NodeKey::formatted(format_args!("{}-head-{}", self.key, column.key))
    }

    /// What the application has under the title of a column, as wide as the column.
    fn under_title<Msg: 'static>(&self, place: &Place<'_>, field: Element<Msg>) -> Element<Msg> {
        let key = NodeKey::formatted(format_args!("{}-under-{}", self.key, place.column.key));
        let mut layout = self.placed(place.start, place.width, self.rows.under);
        layout.inset.top = Some(self.rows.header);
        layout.overflow_x = Overflow::Clip;
        layout.align_items = Align::Center;
        Element::container(key).layout(layout).child(fills(field))
    }

    pub(super) fn grip_key(&self, column: &TableColumn) -> NodeKey {
        NodeKey::formatted(format_args!("{}-resize-{}", self.key, column.key))
    }

    pub(super) fn title_cell<Msg: 'static>(&self, place: &Place<'_>) -> Element<Msg> {
        let column = place.column;
        let order = self
            .sort
            .and_then(|(sorted, order)| (sorted == place.index).then_some(order));
        let key = self.head_key(column);
        let title_key = NodeKey::formatted(format_args!("{}-title-{}", self.key, column.key));
        let title = Element::text(title_key, column.title.clone()).ellipsis();
        // A title that stands still is no part of what scrolls, unlike the cells under it.
        let head = self
            .cell_box(key, place, place.start, self.rows.header)
            .role(Role::ColumnHeader)
            .named(column.title.clone())
            .state(State {
                selected: order.is_some(),
                ..State::default()
            });
        let Some(order) = order else {
            return head.child(title);
        };
        let (chevron, description) = match order {
            SortOrder::Ascending => (Glyph::ChevronUp, "Sorted ascending"),
            SortOrder::Descending => (Glyph::ChevronDown, "Sorted descending"),
        };
        let head = head.map_node(|node| node.described(description));
        let gap = self.cx.space(Space::Xs);
        // Before a title at the far edge, which stays in line with the cells under it.
        if column.align == Justify::End {
            head.child(self.sort_mark(column, chevron, (0.0, gap))).child(title)
        } else {
            head.child(title).child(self.sort_mark(column, chevron, (gap, 0.0)))
        }
    }

    fn sort_mark<Msg: 'static>(&self, column: &TableColumn, chevron: Glyph, room: (f32, f32)) -> Element<Msg> {
        let key = format!("{}-sort-{}", self.key, column.key);
        let (left, right) = sides(self.cx, room.0, room.1);
        Element::container(key.as_str())
            .child(glyph(&format!("{key}-mark"), chevron, SORT_GLYPH))
            .layout(LayoutStyle {
                margin: Edges {
                    left,
                    right,
                    ..Edges::default()
                },
                ..LayoutStyle::default()
            })
    }
}

/// How far the edge of a column goes to a pointer at `x` on it that rests: the table scrolled away under both.
fn to_resting_pointer(x: f32) -> f32 {
    x.min(0.0) + (x - GRIP).max(0.0)
}

/// The header of the column at the place `at` of those shown, which a press sorts by and a drag moves.
fn movable<Msg: 'static>(
    head: Element<Msg>,
    shown: &[Place<'_>],
    at: usize,
    direction: WritingDirection,
    on_input: &Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
) -> Element<Msg> {
    let Some(&Place {
        index: column,
        width,
        start,
        ..
    }) = shown.get(at)
    else {
        return head;
    };
    let widths: Vec<f32> = shown.iter().map(|place| place.width).collect();
    let (moved, dropped, pressed) = (Arc::clone(on_input), Arc::clone(on_input), Arc::clone(on_input));
    let input = move |data: &EventData| match data {
        EventData::Press => Some(pressed(TableInput::Sort(column))),
        EventData::Drop(drop) => Some(dropped(TableInput::DropColumn {
            column,
            on_header: (0.0..drop.width).contains(&drop.x) && (0.0..drop.height).contains(&drop.y),
        })),
        EventData::DragCancel => Some(dropped(TableInput::PutColumnBack)),
        EventData::Drag(drag) => {
            let along = match direction {
                WritingDirection::Ltr => drag.x,
                WritingDirection::Rtl => width - drag.x,
            };
            let to = place_for(widths.clone(), at, start + along);
            Some(moved(TableInput::MoveColumn { column, to }))
        }
        _ => None,
    };
    let input: Arc<dyn Fn(&EventData) -> Option<Msg> + Send + Sync> = Arc::new(input);
    [
        EventKind::Press,
        EventKind::Drag,
        EventKind::Drop,
        EventKind::DragCancel,
    ]
    .into_iter()
    .fold(
        head.keeps_focus()
            .drags_along(PanAxis::Horizontal)
            .drag_scrolls_at_edges(),
        |head, kind| head.on_event(Handler::Map(Arc::clone(&input)), kind),
    )
}

/// The place the column at `at` takes with the pointer at `x`: it changes with a neighbour only when the pointer is over
/// it afterwards, or a narrow column would jump back and forth beside a wide one.
fn place_for(mut widths: Vec<f32>, mut at: usize, x: f32) -> usize {
    loop {
        let left: f32 = widths.iter().take(at).sum();
        let width = widths.get(at).copied().unwrap_or_default();
        let next = widths.get(at + 1).copied();
        let before = at
            .checked_sub(1)
            .and_then(|before| Some((before, *widths.get(before)?)));
        let to = match (next, before) {
            (Some(next), _) if x >= left + width.max(next) => at + 1,
            (_, Some((to, before))) if x < left && x < left - before + width => to,
            _ => return at,
        };
        widths.swap(at, to);
        at = to;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_moves_past_a_neighbour_when_the_pointer_stays_over_it() {
        let place = |at, x| place_for(vec![100.0, 40.0, 60.0], at, x);
        assert_eq!((place(0, 50.0), place(0, 99.0), place(0, 100.0)), (0, 0, 1));
        assert_eq!((place(0, 170.0), place(0, 900.0)), (2, 2));
        assert_eq!(
            place(1, 95.0),
            1,
            "over the wide one, but it would not be under the pointer there"
        );
        assert_eq!((place(1, 39.0), place(2, -50.0)), (0, 0));
        assert_eq!(place_for(Vec::new(), 0, 5.0), 0);
    }

    #[test]
    fn a_pointer_that_rests_moves_nothing_more() {
        let widths = [100.0, 40.0, 60.0, 80.0];
        for from in 0..widths.len() {
            for x in 0..280 {
                let to = place_for(widths.to_vec(), from, x as f32);
                let mut moved = widths.to_vec();
                let width = moved.remove(from);
                moved.insert(to, width);
                assert_eq!(place_for(moved, to, x as f32), to, "from {from} at {x}");
            }
        }
    }
}
