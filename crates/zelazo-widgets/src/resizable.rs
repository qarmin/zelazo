use std::sync::Arc;

use zelazo_app::{Element, Key, Modifiers, ViewCx};
use zelazo_ir::{
    Cursor, Dimension, Edges, FlexDirection, LayoutStyle, NodeKey, Overflow, Position, Role, Size, WritingDirection,
};

use crate::{
    grip::follow,
    icons::{Glyph, glyph},
};

/// The side of the square in the corner that is dragged.
pub const RESIZE_GRIP: f32 = 16.0;
/// What one press of an arrow key on the grip changes the size by; with Shift, five times as much.
const KEY_STEP: f32 = 10.0;
/// Boxes are laid out on whole pixels, so a box this much smaller than asked for was not held back by its parent.
const ROUNDING: f32 = 1.0;

/// A box with a grip in its bottom corner, where the text ends, that the user drags to resize it. The application
/// keeps the size; the content is cut at the edges of the box, one that may be larger scrolls by itself.
pub struct Resizable<Msg> {
    key: String,
    size: Size<f32>,
    /// The width on the screen, where the parent has no room for the one asked for.
    held_back: Option<f32>,
    min: Size<f32>,
    max: Size<f32>,
    height_only: bool,
    direction: WritingDirection,
    content: Element<Msg>,
}

/// The box is never wider than its parent, whatever `size` says, and a drag goes on from the width it has on the
/// screen. A view that shows it is built once more when its size changes.
pub fn resizable<Msg>(cx: &ViewCx, key: &str, size: Size<f32>, content: Element<Msg>) -> Resizable<Msg> {
    let held_back = cx.size(key).filter(|laid| laid.width + ROUNDING < size.width);
    Resizable {
        key: key.to_owned(),
        size,
        held_back: held_back.map(|laid| laid.width),
        min: Size {
            width: 2.0 * RESIZE_GRIP,
            height: 2.0 * RESIZE_GRIP,
        },
        max: Size {
            width: f32::MAX,
            height: f32::MAX,
        },
        height_only: false,
        direction: cx.direction(),
        content,
    }
}

/// The size within the limits; what is not a number is the smallest.
fn within(size: Size<f32>, min: Size<f32>, max: Size<f32>) -> Size<f32> {
    Size {
        width: size.width.max(min.width).min(max.width),
        height: size.height.max(min.height).min(max.height),
    }
}

impl<Msg: 'static> Resizable<Msg> {
    #[must_use]
    pub fn limits(mut self, min: Size<f32>, max: Size<f32>) -> Self {
        self.min = within(min, self.min, self.max);
        self.max = Size {
            width: max.width.max(self.min.width),
            height: max.height.max(self.min.height),
        };
        self
    }

    /// As wide as its parent, only the height is dragged (a field for longer notes); the width of the size is kept.
    #[must_use]
    pub fn height_only(mut self) -> Self {
        self.height_only = true;
        self
    }

    pub fn on_resize(self, map: impl Fn(Size<f32>) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let (asked, min, max, height_only) = (self.size, self.min, self.max, self.height_only);
        let size = within(asked, min, max);
        let held_back = self.held_back;
        let onward = match self.direction {
            WritingDirection::Ltr => 1.0,
            WritingDirection::Rtl => -1.0,
        };
        let resized = Arc::new(move |across: f32, along: f32| {
            // One held back by its parent has no room to grow into, so only a smaller width is a new one.
            let width = held_back.filter(|_| across < 0.0).unwrap_or(size.width);
            let grown = if held_back.is_some() { across.min(0.0) } else { across };
            let next = within(
                Size {
                    width: width + grown,
                    height: size.height + along,
                },
                min,
                max,
            );
            map(Size {
                width: if height_only { asked.width } else { next.width },
                height: next.height,
            })
        });
        let (on_drag, on_key) = (Arc::clone(&resized), resized);
        let content = Element::container(NodeKey::joined(&self.key, "-content"))
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Percent(100.0),
                },
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .child(self.content);
        let at_right = self.direction == WritingDirection::Ltr;
        let (cursor, mark) = match (height_only, at_right) {
            (true, _) => (Cursor::RowResize, Glyph::Grip),
            (false, true) => (Cursor::NwseResize, Glyph::CornerRight),
            (false, false) => (Cursor::NeswResize, Glyph::CornerLeft),
        };
        let grip_key = format!("{}-grip", self.key);
        let grip = Element::new(grip_key.clone(), Role::Group)
            .named("Resize")
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: None,
                    bottom: Some(0.0),
                    left: (!at_right).then_some(0.0),
                    right: at_right.then_some(0.0),
                },
                size: Size {
                    width: Dimension::Px(RESIZE_GRIP),
                    height: Dimension::Px(RESIZE_GRIP),
                },
                ..LayoutStyle::default()
            })
            .cursor(cursor)
            .child(glyph(&format!("{grip_key}-mark"), mark, RESIZE_GRIP))
            .on_drag(move |drag| {
                let across = onward * follow(drag.dx, drag.x, RESIZE_GRIP);
                on_drag(across, follow(drag.dy, drag.y, RESIZE_GRIP))
            })
            .on_key(move |key, modifiers| {
                let (across, along) = arrow(key, modifiers)?;
                (across == 0.0 || !height_only).then(|| on_key(onward * across, along))
            });
        Element::container(self.key)
            .layout(LayoutStyle {
                size: Size {
                    width: if height_only {
                        Dimension::Percent(100.0)
                    } else {
                        Dimension::Px(size.width)
                    },
                    height: Dimension::Px(size.height),
                },
                max_size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Auto,
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children([content, grip])
    }
}

/// How far an arrow key moves the grip to the right and down.
fn arrow(key: Key, modifiers: Modifiers) -> Option<(f32, f32)> {
    let step = if modifiers.shift { KEY_STEP * 5.0 } else { KEY_STEP };
    Some(match key {
        Key::Left => (-step, 0.0),
        Key::Right => (step, 0.0),
        Key::Up => (0.0, -step),
        Key::Down => (0.0, step),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_that_is_no_number_or_out_of_the_limits_is_brought_into_them() {
        let square = |side: f32| Size {
            width: side,
            height: side,
        };
        let (min, max) = (square(20.0), square(100.0));
        assert_eq!(within(square(f32::NAN), min, max), min);
        assert_eq!(within(square(-5.0), min, max), min);
        assert_eq!(within(square(f32::INFINITY), min, max), max);
        assert_eq!(within(square(50.0), min, max), square(50.0));
    }
}
