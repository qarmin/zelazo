//! The Layout page: a split view, a pager and a board to zoom.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Align, Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_widgets::{ElementExt, Split, card, column, muted, pager, row, split_view, text_input};

use crate::{Gallery, Msg, fit};

/// The panes, the gap and the zoom board beside them.
const SIDE_BY_SIDE: f32 = 540.0 + 12.0 + 220.0;

impl Gallery {
    /// One view shown in both panes, each in a scope of its own.
    fn pane(&self, cx: &ViewCx, side: usize) -> Element<Msg> {
        let text = self.panes.get(side).cloned().unwrap_or_default();
        let field = text_input(cx, "note", "Note", text.clone())
            .placeholder("a note of this pane")
            .width_chars(8)
            .build()
            .on_input(move |text| Msg::Pane(side, text));
        let length = format!("{} characters", text.chars().count());
        column(
            cx,
            "pane",
            Space::Sm,
            [
                muted("hint", "Drag the divider or use the arrow keys on it"),
                field,
                muted("length", length),
            ],
        )
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Sm),
            padding: zelazo_ir::Edges::all(cx.space(Space::Md)),
            // A long note widens its field.
            overflow_x: Overflow::Clip,
            ..LayoutStyle::default()
        })
    }

    pub(crate) fn layout_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let [first, second] =
            [(0, "left"), (1, "right")].map(|(side, scope)| cx.scoped(scope, |cx| self.pane(cx, side)));
        let panes = column(
            cx,
            "panes",
            Space::Md,
            [
                Element::container("split-box")
                    .layout(LayoutStyle {
                        size: Size {
                            width: Dimension::Px(fit::width(cx, 540.0)),
                            height: Dimension::Px(220.0),
                        },
                        ..LayoutStyle::default()
                    })
                    .child(
                        split_view("split", Split::Horizontal, self.split, first, second)
                            .limits(120.0, (fit::width(cx, 540.0) - 120.0).max(120.0))
                            .on_resize(Msg::Split),
                    ),
                pager(cx, "screens", "Screens", 4, (fit::width(cx, 540.0), 120.0)).build(|index| {
                    card(
                        cx,
                        &format!("screen-{index}"),
                        vec![muted(
                            &format!("screen-{index}-text"),
                            format!("Screen {} of 4: drag sideways", index + 1),
                        )],
                    )
                }),
            ],
        );
        let stacked = fit::width(cx, SIDE_BY_SIDE) < SIDE_BY_SIDE;
        let direction = if stacked {
            FlexDirection::Column
        } else {
            FlexDirection::Row
        };
        vec![
            if stacked {
                column(cx, "layouts", Space::Md, [panes, self.zoomed(cx)])
            } else {
                row(cx, "layouts", Space::Md, [panes, self.zoomed(cx)])
            }
            .layout(LayoutStyle {
                direction,
                gap: cx.space(Space::Md),
                align_items: Align::Start,
                ..LayoutStyle::default()
            }),
        ]
    }
}
