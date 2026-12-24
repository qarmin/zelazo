//! What is dragged, drawn beside the pointer.

use zelazo_app::{Carried, Element, ViewCx};
use zelazo_ir::{Align, Dimension, Edges, Layer, LayoutStyle, NodeKey, Position, Size};

/// From the tip of the pointer: far enough that the pointer never covers what it carries, nor finds it under itself
/// instead of the place to drop.
const OFFSET: f32 = 14.0;

/// A picture that follows the pointer while a node that `Element::carries` is dragged: what `picture` makes of it (a
/// name, a count of files), `None` while nothing is dragged or `picture` has nothing for this node. Put it last into the
/// root of the view, which lies in the window's corner. Near the edge of the window it is cut, not made narrower.
pub fn drag_picture<Msg>(
    cx: &ViewCx,
    key: &str,
    picture: impl FnOnce(&Carried) -> Option<Element<Msg>>,
) -> Option<Element<Msg>> {
    let carried = cx.carried()?;
    let picture = picture(carried)?;
    // A place of no size, so the picture keeps its own near the edge of the window instead of being squeezed.
    Some(
        Element::container(NodeKey::joined(key, "-place"))
            .layer(Layer::Drag)
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    left: Some(carried.x + OFFSET),
                    top: Some(carried.y + OFFSET),
                    ..Edges::default()
                },
                align_items: Align::Start,
                size: Size {
                    width: Dimension::Px(0.0),
                    height: Dimension::Px(0.0),
                },
                ..LayoutStyle::default()
            })
            .child(
                Element::container(key)
                    .layout(LayoutStyle {
                        shrink: 0.0,
                        ..LayoutStyle::default()
                    })
                    .child(picture),
            ),
    )
}
