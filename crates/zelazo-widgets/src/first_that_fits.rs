//! The widest form of a view that has room, such as a toolbar with names, with pictures only, or a menu.

use zelazo_app::{Element, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, NodeKey, Room, Size};

/// A laid out box is rounded to whole pixels, so one that got exactly what its content needs may say less.
const ROUNDING: f32 = 1.0;

/// A box as wide as its place that shows the first of `views` which fits in it without wrapping a text, or the last
/// one when none does; that one also says how narrow a pane around it may get ([`crate::SplitView::keep_contents`]).
/// Before the first layout, and without a text engine, it is the first view. All of them are built every time.
pub fn first_that_fits<Msg>(
    cx: &ViewCx,
    key: impl Into<NodeKey>,
    views: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
    let key = key.into();
    let mut views = views.into_iter().peekable();
    let mut shown = None;
    let mut least = 0.0;
    while let Some(view) = views.next() {
        if views.peek().is_none() {
            least = cx.measure(&view, Room::Narrowest).map_or(0.0, |size| size.width);
            shown.get_or_insert(view);
        } else if shown.is_none() && fits(cx, key.as_str(), &view) {
            shown = Some(view);
        }
    }
    Element::container(key)
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Auto,
            },
            min_size: Size {
                width: Dimension::Px(least),
                height: Dimension::Auto,
            },
            ..LayoutStyle::default()
        })
        .with_children(shown)
}

/// Whether `view` has room in the node `key` as wide as that came out of the last layout.
pub(crate) fn fits<Msg>(cx: &ViewCx, key: &str, view: &Element<Msg>) -> bool {
    let room = cx.size(key).map(|size| size.width);
    let needed = cx.measure(view, Room::Unlimited).map(|size| size.width);
    room.zip(needed).is_none_or(|(room, needed)| needed - room < ROUNDING)
}
