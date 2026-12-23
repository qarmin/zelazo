//! The Layout page: a split view, a pager and a board to zoom.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Align, Dimension, FlexDirection, LayoutStyle, Size};
use zelazo_widgets::{Split, card, column, muted, pager, row, split_view};

use crate::{Gallery, Msg, fit};

const SIDE_BY_SIDE: f32 = 800.0;

impl Gallery {
    pub(crate) fn layout_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let first = column_box("left", "Left pane");
        let second = column_box("right", "Right pane: drag the divider or use the arrow keys on it");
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
        // Side by side only where both fit: the split and the zoom board are about 800 units wide together.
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

fn column_box(key: &str, text: &str) -> Element<Msg> {
    Element::container(format!("{key}-pane"))
        .layout(LayoutStyle {
            padding: zelazo_ir::Edges::all(12.0),
            ..LayoutStyle::default()
        })
        .child(muted(&format!("{key}-text"), text))
}
