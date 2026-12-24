use std::sync::Arc;

use zelazo_app::{Element, Key, Modifiers, ViewCx};
use zelazo_ir::{
    Cursor, Dimension, Extent, FlexDirection, LayoutStyle, Limits, NodeKey, PanAxis, Role, Room, Size, State, Style,
    Value, WritingDirection, tokens::color,
};

use crate::{grip::follow, style::token};

pub const DIVIDER: f32 = 6.0;
/// What one press of an arrow key on the divider moves it by; with Shift or a page key, five times as much.
const KEY_STEP: f32 = 10.0;
const FAR_KEY_STEP: f32 = 5.0 * KEY_STEP;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Split {
    /// Side by side, the first where the text begins; the divider moves left and right.
    Horizontal,
    /// One above the other; the divider moves up and down.
    Vertical,
}

/// Two panes and a divider between them: the first pane has the size the application keeps, the second takes the
/// rest. Dragging the divider, the keys on it (arrows, page keys, Home and End) and a screen reader ask for a new size,
/// already kept between `min` and `max` and within the split, so the divider never leaves it.
pub struct SplitView<'a, Msg> {
    cx: &'a ViewCx,
    key: String,
    split: Split,
    size: f32,
    min: f32,
    max: f32,
    first: Element<Msg>,
    second: Element<Msg>,
}

/// The split fills its parent. The first layout and one of another size build the view once more, as the split asks
/// how much room it has.
pub fn split_view<Msg>(
    cx: &ViewCx,
    key: impl Into<String>,
    split: Split,
    size: f32,
    first: Element<Msg>,
    second: Element<Msg>,
) -> SplitView<'_, Msg> {
    SplitView {
        cx,
        key: key.into(),
        split,
        size,
        min: 40.0,
        max: f32::MAX,
        first,
        second,
    }
}

/// What the keys, the pointer and a screen reader move, in units of the first pane along the split.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Divider {
    split: Split,
    direction: WritingDirection,
    size: f32,
    min: f32,
    max: f32,
}

impl Divider {
    /// The least size for what is not a number.
    fn within(&self, size: f32) -> f32 {
        size.max(self.min).min(self.max)
    }

    /// 1 where the first pane grows to the right or down, -1 where it grows to the left.
    fn onward(&self) -> f32 {
        match (self.split, self.direction) {
            (Split::Horizontal, WritingDirection::Rtl) => -1.0,
            _ => 1.0,
        }
    }

    /// The size a key asks for: the arrows along the split move the divider where they point, the ones across it and the
    /// page keys back and onward.
    fn key(&self, key: Key, modifiers: Modifiers) -> Option<f32> {
        let step = if modifiers.shift { FAR_KEY_STEP } else { KEY_STEP };
        let by = match key {
            Key::Left => -step * self.onward(),
            Key::Right => step * self.onward(),
            Key::Up => -step,
            Key::Down => step,
            Key::PageUp => -FAR_KEY_STEP,
            Key::PageDown => FAR_KEY_STEP,
            Key::Home => return Some(self.min),
            Key::End => return (self.max < f32::MAX).then_some(self.max),
            _ => return None,
        };
        Some(self.within(self.size + by))
    }

    fn state(&self) -> State {
        let whole = |size: f32| f64::from(size.round());
        let max = if self.max < f32::MAX {
            whole(self.max)
        } else {
            f64::INFINITY
        };
        State {
            value: Some(Value::Number(whole(self.size))),
            extent: Some(Box::new(Extent::Number(Limits::new(
                whole(self.min.min(self.size)),
                max,
                0.0,
            )))),
            ..State::default()
        }
    }
}

impl<Msg: 'static> SplitView<'_, Msg> {
    #[must_use]
    pub fn limits(mut self, min: f32, max: f32) -> Self {
        // Not a number is no limit: `clamp` panics on one.
        self.min = min.max(0.0);
        self.max = max.max(self.min);
        self
    }

    /// How much the two panes share, from the last layout.
    fn room(&self) -> Option<f32> {
        let total = self.cx.size(&self.key)?;
        let length = match self.split {
            Split::Horizontal => total.width,
            Split::Vertical => total.height,
        };
        Some((length - DIVIDER).max(0.0))
    }

    /// Keeps the second pane at least `min` pixels along the split, whatever size is asked for and however small the
    /// window gets (the first pane gives way instead of the second).
    #[must_use]
    pub fn keep_second(mut self, min: f32) -> Self {
        if let Some(room) = self.room() {
            self.max = self.max.min(room - min).max(self.min);
        }
        self
    }

    /// Keeps each pane large enough for what it shows: side by side as wide as its longest word or widest control,
    /// one above the other as tall as its content at the width of the split; what scrolls that way needs no room
    /// (see [`ViewCx::measure`], which lays both panes out in every build for this). Where the split is too small
    /// for both, the second gives way. `limits` called before still count.
    #[must_use]
    pub fn keep_contents(mut self) -> Self {
        let cx = self.cx;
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
            Some(second) => self.keep_second(second),
            None => self,
        }
    }

    pub fn on_resize(self, map: impl Fn(f32) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let room = self.room().unwrap_or(f32::MAX);
        let mut divider = Divider {
            split: self.split,
            direction: self.cx.direction(),
            size: self.size,
            min: self.min,
            max: self.max.min(room).max(self.min),
        };
        // A split narrower than the least size shows less, but no message asks for less.
        divider.size = divider.within(self.size).min(room);
        let (size, horizontal) = (divider.size, self.split == Split::Horizontal);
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
        let map = Arc::new(map);
        let (on_drag, on_key, on_set) = (Arc::clone(&map), Arc::clone(&map), map);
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
        let handle = Element::new(NodeKey::joined(&self.key, "-divider"), Role::Slider)
            .named("Resize")
            .state(divider.state())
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
            .drags_along(if horizontal {
                PanAxis::Horizontal
            } else {
                PanAxis::Vertical
            })
            .on_drag(move |drag| {
                let (by, at) = if horizontal {
                    (drag.dx, drag.x)
                } else {
                    (drag.dy, drag.y)
                };
                on_drag(divider.within(size + divider.onward() * follow(by, at, DIVIDER)))
            })
            .on_key(move |key, modifiers| divider.key(key, modifiers).map(|size| on_key(size)))
            .on_set_value(move |size| on_set(divider.within(size as f32)));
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
                    self.cx.row_direction()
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
            .with_children([first, handle, second])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn divider(split: Split, direction: WritingDirection) -> Divider {
        Divider {
            split,
            direction,
            size: 200.0,
            min: 40.0,
            max: f32::MAX,
        }
    }

    #[test]
    fn the_arrows_move_the_divider_and_shift_moves_it_further() {
        let across = divider(Split::Horizontal, WritingDirection::Ltr);
        assert_eq!(across.key(Key::Right, Modifiers::NONE), Some(210.0));
        assert_eq!(across.key(Key::Left, Modifiers::SHIFT), Some(150.0));
        assert_eq!(across.key(Key::Enter, Modifiers::NONE), None);
        assert_eq!(across.key(Key::End, Modifiers::NONE), None, "no end is known yet");
        let from_right = divider(Split::Horizontal, WritingDirection::Rtl);
        assert_eq!(from_right.key(Key::Right, Modifiers::NONE), Some(190.0));
        assert_eq!(from_right.key(Key::Down, Modifiers::NONE), Some(210.0));
        let down = divider(Split::Vertical, WritingDirection::Rtl);
        assert_eq!(down.key(Key::Right, Modifiers::NONE), Some(210.0));
    }

    #[test]
    fn a_size_is_brought_within_the_limits() {
        let divider = divider(Split::Horizontal, WritingDirection::Ltr);
        assert_eq!(
            [f32::NAN, -5.0, 90.0].map(|size| divider.within(size)),
            [40.0, 40.0, 90.0]
        );
    }
}
