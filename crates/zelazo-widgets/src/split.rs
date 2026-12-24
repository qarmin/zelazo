use zelazo_app::{Element, Key, Modifiers, ViewCx};
use zelazo_ir::{Cursor, Dimension, FlexDirection, LayoutStyle, NodeKey, Role, Room, Size, Style, tokens::color};

use crate::{grip::follow, style::token};

pub const DIVIDER: f32 = 6.0;
/// What one press of an arrow key on the divider moves it by; with Shift, five times as much.
const KEY_STEP: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Split {
    /// Side by side; the divider moves left and right.
    Horizontal,
    /// One above the other; the divider moves up and down.
    Vertical,
}

/// Two panes and a divider between them: the first pane has the size the application keeps, the second takes the
/// rest. Dragging the divider or the arrow keys on it ask for a new size, already kept between `min` and `max`.
pub struct SplitView<Msg> {
    key: String,
    split: Split,
    size: f32,
    min: f32,
    max: f32,
    first: Element<Msg>,
    second: Element<Msg>,
}

pub fn split_view<Msg>(
    key: impl Into<String>,
    split: Split,
    size: f32,
    first: Element<Msg>,
    second: Element<Msg>,
) -> SplitView<Msg> {
    SplitView {
        key: key.into(),
        split,
        size,
        min: 40.0,
        max: f32::MAX,
        first,
        second,
    }
}

/// The size a key asks for, or `None` for keys the divider leaves alone.
pub fn divider_key(split: Split, key: Key, modifiers: Modifiers, size: f32) -> Option<f32> {
    let step = if modifiers.shift { KEY_STEP * 5.0 } else { KEY_STEP };
    match (split, key) {
        (Split::Horizontal, Key::Left) | (Split::Vertical, Key::Up) => Some(size - step),
        (Split::Horizontal, Key::Right) | (Split::Vertical, Key::Down) => Some(size + step),
        _ => None,
    }
}

impl<Msg: 'static> SplitView<Msg> {
    #[must_use]
    pub fn limits(mut self, min: f32, max: f32) -> Self {
        // Not a number is no limit: `clamp` panics on one.
        self.min = min.max(0.0);
        self.max = max.max(self.min);
        self
    }

    /// Keeps the second pane at least `min` pixels along the split, whatever size is asked for and however small the
    /// window gets, from the size the split had in the last layout (the first pane gives way instead of the second
    /// overflowing). The first layout and a shrinking window build the view once more.
    #[must_use]
    pub fn keep_second(mut self, cx: &ViewCx, min: f32) -> Self {
        let Some(total) = cx.size(&self.key) else {
            return self;
        };
        let length = if self.split == Split::Horizontal {
            total.width
        } else {
            total.height
        };
        self.max = self.max.min(length - DIVIDER - min).max(self.min);
        self
    }

    /// Keeps each pane large enough for what it shows: side by side as wide as its longest word or widest control,
    /// one above the other as tall as its content at the width of the split; what scrolls that way needs no room
    /// (see [`ViewCx::measure`], which lays both panes out in every build for this). Where the split is too small
    /// for both, the second gives way. `limits` called before still count.
    #[must_use]
    pub fn keep_contents(mut self, cx: &ViewCx) -> Self {
        let room = match self.split {
            Split::Horizontal => Some(Room::Narrowest),
            Split::Vertical => cx.size(&self.key).map(|size| Room::Width(size.width)),
        };
        let needs = |pane: &Element<Msg>| {
            let size = cx.measure(pane, room?)?;
            let along = match self.split {
                Split::Horizontal => size.width,
                Split::Vertical => size.height,
            };
            // Boxes are rounded to whole pixels, and a pane rounded down would cut what is rounded up.
            Some(along.ceil())
        };
        let (first, second) = (needs(&self.first), needs(&self.second));
        if let Some(first) = first {
            self.min = self.min.max(first);
            self.max = self.max.max(self.min);
        }
        match second {
            Some(second) => self.keep_second(cx, second),
            None => self,
        }
    }

    pub fn on_resize(self, map: impl Fn(f32) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let (min, max, size, split) = (self.min, self.max, self.size.clamp(self.min, self.max), self.split);
        let horizontal = split == Split::Horizontal;
        let along = |length: f32| {
            if horizontal {
                Size {
                    width: Dimension::Px(length),
                    height: Dimension::Percent(100.0),
                }
            } else {
                Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(length),
                }
            }
        };
        let map = std::sync::Arc::new(map);
        let (on_drag, on_key) = (std::sync::Arc::clone(&map), map);
        let first = Element::container(NodeKey::joined(&self.key, "-first"))
            .layout(LayoutStyle {
                size: along(size),
                shrink: 0.0,
                direction: FlexDirection::Column,
                overflow_x: zelazo_ir::Overflow::Clip,
                overflow_y: zelazo_ir::Overflow::Clip,
                ..LayoutStyle::default()
            })
            .child(self.first);
        let divider = Element::new(NodeKey::joined(&self.key, "-divider"), Role::Group)
            .named("Resize")
            .layout(LayoutStyle {
                size: along(DIVIDER),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(token(color::BORDER)),
                ..Style::default()
            })
            .cursor(if horizontal {
                Cursor::ColResize
            } else {
                Cursor::RowResize
            })
            .on_drag(move |drag| {
                let (by, at) = if horizontal {
                    (drag.dx, drag.x)
                } else {
                    (drag.dy, drag.y)
                };
                on_drag((size + follow(by, at, DIVIDER)).clamp(min, max))
            })
            .on_key(move |key, modifiers| {
                divider_key(split, key, modifiers, size).map(|next| on_key(next.clamp(min, max)))
            });
        let second = Element::container(NodeKey::joined(&self.key, "-second"))
            .layout(LayoutStyle {
                grow: 1.0,
                basis: Dimension::Px(0.0),
                min_size: Size {
                    width: Dimension::Px(0.0),
                    height: Dimension::Px(0.0),
                },
                direction: FlexDirection::Column,
                overflow_x: zelazo_ir::Overflow::Clip,
                overflow_y: zelazo_ir::Overflow::Clip,
                ..LayoutStyle::default()
            })
            .child(self.second);
        Element::container(self.key)
            .layout(LayoutStyle {
                direction: if horizontal {
                    FlexDirection::Row
                } else {
                    FlexDirection::Column
                },
                grow: 1.0,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Percent(100.0),
                },
                ..LayoutStyle::default()
            })
            .with_children([first, divider, second])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_along_the_split_move_the_divider_and_shift_moves_it_further() {
        assert_eq!(
            divider_key(Split::Horizontal, Key::Right, Modifiers::NONE, 200.0),
            Some(210.0)
        );
        assert_eq!(
            divider_key(Split::Horizontal, Key::Left, Modifiers::SHIFT, 200.0),
            Some(150.0)
        );
        assert_eq!(
            divider_key(Split::Vertical, Key::Down, Modifiers::NONE, 100.0),
            Some(110.0)
        );
        assert_eq!(
            divider_key(Split::Vertical, Key::Left, Modifiers::NONE, 100.0),
            None,
            "across the split"
        );
    }
}
