use zelazo_app::{DragMove, Element, Modifiers, PointerPress, ScrollOffset, ViewCx};
use zelazo_ir::{
    BORDER_WIDTH, Dimension, Edges, LayoutStyle, Position, Size,
    tokens::{color, radius},
};

use crate::{rows::RowBlock, style::boxed};

/// The rubber band of a selection dragged over a grid or a list: where the button went down and where the pointer is
/// now, both in the content of what it is dragged over, and whether the press held Ctrl or Shift (the band adds to the
/// selection). The application keeps it from `on_pointer_down` (`begin`), `on_drag` (`moved`) and `on_drop` (`end`), drops it on `on_drag_cancel` and
/// draws it with [`selection_band`] inside the node that hears them.
///
/// A list that scrolls is wrapped in a plain box that listens (also for the keys of the list: a press goes to the
/// innermost node that listens for anything), with [`Element::drag_yields_to_scroll`] so that a finger can still scroll
/// the list and [`Element::drag_scrolls_at_edges`] so that a band held
/// at the edge goes on; every step is told where the list is scrolled to then (`ViewCx::scroll`, read by the view and
/// taken into the handlers), and [`scrolled_band`] draws it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Band {
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub additive: bool,
}

impl Band {
    /// `scroll` is the default offset where nothing scrolls.
    pub fn begin(press: PointerPress, scroll: ScrollOffset) -> Self {
        let from = in_content((press.x, press.y), scroll);
        Self {
            from,
            to: from,
            additive: adds(press.modifiers),
        }
    }

    /// The band of a drag at its first step (`DragMove::started`), where nothing was kept of the press.
    pub fn started(drag: DragMove, scroll: ScrollOffset) -> Self {
        Self {
            from: in_content((drag.x - drag.dx, drag.y - drag.dy), scroll),
            to: in_content((drag.x, drag.y), scroll),
            additive: adds(drag.modifiers),
        }
    }

    /// Follows a step of the drag; the first one finds the band where `begin` left it.
    pub fn moved(&mut self, drag: DragMove, scroll: ScrollOffset) {
        self.to = in_content((drag.x, drag.y), scroll);
    }

    /// The release that ends the drag: the band as it was when the button came up.
    pub fn end(&mut self, drop: DragMove, scroll: ScrollOffset) {
        self.moved(drop, scroll);
    }

    /// The band's rectangle as `(x, y, width, height)`, whichever way it was dragged.
    pub fn rect(&self) -> (f64, f64, f64, f64) {
        let (left, right) = (self.from.0.min(self.to.0), self.from.0.max(self.to.0));
        let (top, bottom) = (self.from.1.min(self.to.1), self.from.1.max(self.to.1));
        (left, top, right - left, bottom - top)
    }

    /// Whether the rectangle `(x, y, width, height)` of an item in the content touches the band.
    pub fn touches(&self, x: f64, y: f64, width: f64, height: f64) -> bool {
        let (left, top, band_width, band_height) = self.rect();
        x < left + band_width && x + width > left && y < top + band_height && y + height > top
    }
}

fn in_content((x, y): (f32, f32), scroll: ScrollOffset) -> (f64, f64) {
    (f64::from(x) + scroll.x, f64::from(y) + scroll.y)
}

fn adds(modifiers: Modifiers) -> bool {
    modifiers.ctrl || modifiers.shift
}

/// The band drawn as a translucent accent box over its parent, which it does not take clicks from.
pub fn selection_band<Msg: 'static>(key: impl Into<String>, band: &Band) -> Element<Msg> {
    let (x, y, width, height) = band.rect();
    drawn(key.into(), (x as f32, y as f32, width as f32, height as f32))
}

/// [`selection_band`] over the scrolling node `list`, which fills the parent: the part of the band in view.
pub fn scrolled_band<Msg: 'static>(cx: &ViewCx, key: impl Into<String>, band: &Band, list: &str) -> Element<Msg> {
    let (x, y, width, height) = band.rect();
    let scroll = cx.scroll(list);
    let view = cx.viewport(list);
    let within = |start: f64, length: f64, view: Option<f32>| {
        let end = view.map_or(f64::INFINITY, f64::from);
        let (from, to) = (start.max(0.0), (start + length).min(end));
        (from as f32, (to - from).max(0.0) as f32)
    };
    let (left, width) = within(x - scroll.x, width, view.map(|view| view.width));
    let (top, height) = within(y - scroll.y, height, view.map(|view| view.height));
    drawn(key.into(), (left, top, width, height))
}

/// How far past the edge of the list its band is drawn, so that its border is not seen there.
const PAST_EDGE: f64 = 8.0;

/// The band among the rows of a list: `view` is the size between its borders, `content` how high its rows are. Not
/// drawn past the content, which would make it longer to scroll.
pub(crate) fn band_among_rows<Msg: 'static>(
    key: String,
    band: &Band,
    block: &RowBlock,
    (scroll_x, scroll_y): (f64, f64),
    view: (f32, f32),
    content: f64,
) -> Element<Msg> {
    let border = f64::from(BORDER_WIDTH);
    let (x, y, width, height) = band.rect();
    let (view_width, view_height) = (f64::from(view.0), f64::from(view.1));
    let top = (scroll_y - PAST_EDGE).max(0.0);
    let bottom = (scroll_y + view_height + PAST_EDGE)
        .min(content.max(view_height))
        .max(top);
    let (left, right) = (
        (x - border).clamp(scroll_x, scroll_x + view_width),
        (x + width - border).clamp(scroll_x, scroll_x + view_width),
    );
    let (upper, lower) = (
        (y - border).clamp(top, bottom),
        (y + height - border).clamp(top, bottom),
    );
    drawn(
        key,
        (
            left as f32,
            block.place(upper),
            (right - left) as f32,
            (lower - upper) as f32,
        ),
    )
}

fn drawn<Msg: 'static>(key: String, (x, y, width, height): (f32, f32, f32, f32)) -> Element<Msg> {
    let mut style = boxed(color::ACCENT, Some(color::ACCENT), radius::SM);
    style.effects.opacity = Some(30);
    Element::container(key)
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
