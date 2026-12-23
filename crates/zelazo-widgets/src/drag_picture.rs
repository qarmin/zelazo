//! What is dragged, drawn beside the pointer.

use zelazo_app::{Carried, Element, ViewCx};
use zelazo_ir::{Edges, Layer, LayoutStyle, Position};

/// From the tip of the pointer: far enough that the pointer never covers what it carries, nor finds it under itself
/// instead of the place to drop.
const OFFSET: f32 = 14.0;

/// A picture that follows the pointer while a node that `Element::carries` is dragged: what `picture` makes of it (a
/// name, a count of files), `None` while nothing is dragged or `picture` has nothing for this node. Put it last into the
/// root of the view.
pub fn drag_picture<Msg>(
    cx: &ViewCx,
    key: &str,
    picture: impl FnOnce(&Carried) -> Option<Element<Msg>>,
) -> Option<Element<Msg>> {
    let carried = cx.carried()?;
    let picture = picture(carried)?;
    Some(
        Element::container(key)
            .layer(Layer::Drag)
            .layout(LayoutStyle {
                position: Position::Fixed,
                inset: Edges {
                    left: Some(carried.x + OFFSET),
                    top: Some(carried.y + OFFSET),
                    ..Edges::default()
                },
                ..LayoutStyle::default()
            })
            .child(picture),
    )
}
