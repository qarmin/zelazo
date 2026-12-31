//! The Layout page: a split view whose panes keep their contents, a pager and a board to zoom.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Align, Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_widgets::{
    ElementExt, Split, button, card, column, first_that_fits, muted, pager, row, split_view, text_input,
};

use crate::{Gallery, Msg, fit};

/// The panes, the gap and the zoom board beside them.
const SIDE_BY_SIDE: f32 = 540.0 + 12.0 + 220.0;

/// Every button of a pane: its key, what it writes into the note, and its name with and without room for it.
const TOOLS: [(&str, &str, [&str; 2]); 2] = [
    ("clear", "", ["Clear the note", "Clear"]),
    ("sample", "Buy bread", ["Write a sample", "Sample"]),
];

/// The buttons of a pane, with their long names where the pane is wide enough.
fn tools(cx: &ViewCx, side: usize) -> Element<Msg> {
    let forms = [0, 1].map(|form| {
        let buttons = TOOLS.into_iter().map(|(key, note, names)| {
            button(cx, key, names.get(form).copied().unwrap_or_default())
                .build()
                .on_press(Msg::Pane(side, note.to_owned()))
        });
        row(cx, "tool-row", Space::Sm, buttons)
    });
    first_that_fits(cx, "tools", forms)
}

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
                tools(cx, side),
                muted("hint", "Drag the divider or use the arrow keys on it"),
                field,
                muted("length", length),
            ],
        )
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Sm),
            padding: zelazo_ir::Edges::all(cx.space(Space::Md)),
            // A long note widens its field, and larger text does not fit the height of the split.
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Scroll,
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
                        split_view(cx, "split", Split::Horizontal, self.split, first, second)
                            .limits(0.0, f32::MAX)
                            .keep_contents()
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
