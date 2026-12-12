use zelazo_app::{DragMove, Element, Modifiers, PointerPress};
use zelazo_ir::tokens::{color, radius};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Position, Size};

use crate::style::boxed;

/// The rubber band of a selection dragged over a grid or a list: where the button went down and where the pointer is
/// now, both relative to the node that got the press, and whether the press held Ctrl or Shift (the band adds to the
/// selection). The application keeps it from `on_pointer_down` (`begin`), `on_drag` (`moved`) and `on_drop` (`end`),
/// and draws it with [`selection_band`] inside the same node, which must not scroll itself: wrap the scrolling list
/// in a plain box that listens and add the scroll offset to the band to find the items it covers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Band {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub additive: bool,
}

impl Band {
    pub fn begin(press: PointerPress) -> Self {
        Self {
            from: (press.x, press.y),
            to: (press.x, press.y),
            additive: adds(press.modifiers),
        }
    }

    /// Follows a step of the drag; the first one finds the band where `begin` left it.
    pub fn moved(&mut self, drag: DragMove) {
        self.to = (drag.x, drag.y);
    }

    /// The release that ends the drag: the band as it was when the button came up.
    pub fn end(&mut self, drop: DragMove) {
        self.moved(drop);
    }

    /// The band's rectangle as `(x, y, width, height)`, whichever way it was dragged.
    pub fn rect(&self) -> (f32, f32, f32, f32) {
        let (left, right) = (self.from.0.min(self.to.0), self.from.0.max(self.to.0));
        let (top, bottom) = (self.from.1.min(self.to.1), self.from.1.max(self.to.1));
        (left, top, right - left, bottom - top)
    }

    /// Whether the rectangle `(x, y, width, height)` of an item touches the band.
    pub fn touches(&self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let (left, top, band_width, band_height) = self.rect();
        x < left + band_width && x + width > left && y < top + band_height && y + height > top
    }
}

fn adds(modifiers: Modifiers) -> bool {
    modifiers.ctrl || modifiers.shift
}

/// The band drawn as a translucent accent box over its parent, which it does not take clicks from.
pub fn selection_band<Msg: 'static>(key: impl Into<String>, band: &Band) -> Element<Msg> {
    let (x, y, width, height) = band.rect();
    let mut style = boxed(color::ACCENT, Some(color::ACCENT), radius::SM);
    style.effects.opacity = Some(30);
    Element::container(key.into())
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(y),
                left: Some(x),
                right: None,
                bottom: None,
            },
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(height),
            },
            ..LayoutStyle::default()
        })
        .style(style)
}
