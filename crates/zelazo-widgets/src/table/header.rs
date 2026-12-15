use std::sync::Arc;

use zelazo_app::{Element, Space};
use zelazo_ir::{
    Cursor, Dimension, Edges, LayoutStyle, NodeKey, Overflow, Role, Size, State, Style,
    tokens::{color, typography},
};

use super::{GRIP, Table, absolute};
use crate::{
    style::{colored, token},
    table_state::{MIN_COLUMN_WIDTH, SortOrder, TableInput},
};

impl Table<'_> {
    pub(super) fn header<Msg: 'static>(
        &self,
        scroll_x: f32,
        on_input: &Arc<dyn Fn(TableInput) -> Msg + Send + Sync>,
    ) -> Element<Msg> {
        let mut cells = Vec::with_capacity(self.columns.len() * 2);
        for (index, (column, left)) in self.columns.iter().zip(self.lefts()).enumerate() {
            // Noto Sans has no arrows and there is no font fallback; the mono face has small triangles.
            let mark = match self.sort {
                Some((sorted, SortOrder::Ascending)) if sorted == index => Some("\u{25B2}"),
                Some((sorted, SortOrder::Descending)) if sorted == index => Some("\u{25BC}"),
                _ => None,
            };
            let mut head = self
                .cell_box(
                    NodeKey::formatted(format_args!("{}-head-{}", self.key, column.key)),
                    left,
                    column.width,
                    self.rows.header,
                )
                .role(Role::ColumnHeader)
                .named(column.title.clone())
                .state(State {
                    selected: mark.is_some(),
                    ..State::default()
                })
                .child(Element::text(
                    NodeKey::formatted(format_args!("{}-title-{}", self.key, column.key)),
                    column.title.clone(),
                ));
            if let Some(mark) = mark {
                head = head.child(
                    Element::text(
                        NodeKey::formatted(format_args!("{}-sort-{}", self.key, column.key)),
                        mark,
                    )
                    .layout(LayoutStyle {
                        margin: Edges {
                            left: self.cx.space(Space::Xs),
                            ..Edges::default()
                        },
                        ..LayoutStyle::default()
                    })
                    .style(Style {
                        typography: Some(token(typography::MONO)),
                        ..Style::default()
                    }),
                );
            }
            cells.push(head);
        }
        let grips = if self.disabled { 0 } else { self.columns.len() };
        for (index, (column, left)) in self.columns.iter().zip(self.lefts()).enumerate().take(grips) {
            let (on_input, width) = (Arc::clone(on_input), column.width);
            cells.push(
                Element::container(NodeKey::formatted(format_args!("{}-resize-{}", self.key, column.key)))
                    .layout(absolute(left + width - GRIP / 2.0, 0.0, GRIP, self.rows.header))
                    .cursor(Cursor::ColResize)
                    .keeps_focus()
                    .child(
                        Element::container(NodeKey::formatted(format_args!("{}-edge-{}", self.key, column.key)))
                            .layout(absolute((GRIP - 1.0) / 2.0, 7.0, 1.0, self.rows.header - 14.0))
                            .style(colored(Some(color::BORDER), None)),
                    )
                    .on_drag(move |drag| {
                        on_input(TableInput::Resize {
                            column: index,
                            width: (width + drag.dx).max(MIN_COLUMN_WIDTH),
                        })
                    }),
            );
        }
        let strip = Element::container(NodeKey::joined(&self.key, "-header-strip"))
            .layout(absolute(-scroll_x, 0.0, self.total_width() + GRIP, self.rows.header))
            .with_children(cells);
        Element::container(NodeKey::joined(&self.key, "-header"))
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(self.rows.header),
                },
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(colored(Some(color::SURFACE_VARIANT), None))
            .child(strip)
    }
}
