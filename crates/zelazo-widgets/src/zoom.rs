use std::sync::Arc;

use zelazo_app::{Element, EventData, Handler, Key, ViewCx};
use zelazo_ir::{Dimension, EventKind, FlexDirection, FocusRing, LayoutStyle, NodeKey, Overflow, Role, Size, Style};

/// How much a double press zooms in.
const STEP: f32 = 2.0;
const MAX: f32 = 8.0;
/// The share of the box that an arrow key moves the content by.
const ARROW: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ZoomInput {
    /// Zoom to `zoom` with the box scrolled to `scroll`: what a double press, a pinch or [`ZoomView::by`] asks for.
    To { zoom: f32, scroll: (f64, f64) },
    /// A press that is not the second of a double press: nothing changes.
    Pressed,
}

/// The zoom of a [`zoom_view`]: the application keeps it and hands it back to the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomState {
    zoom: f32,
    scroll: (f64, f64),
    request: u64,
}

impl Default for ZoomState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            scroll: (0.0, 0.0),
            request: 0,
        }
    }
}

impl ZoomState {
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    pub fn apply(&mut self, input: ZoomInput) {
        if let ZoomInput::To { zoom, scroll } = input
            && zoom.is_finite()
        {
            self.zoom = zoom;
            self.scroll = scroll;
            self.request += 1;
        }
    }
}

/// A box that shows its content larger, for a closer look at a camera picture or an image: the content is laid out at
/// the box's size times the zoom and scrolled inside it (wheel, drag). Two fingers, a touchpad pinch or the wheel with
/// Ctrl zoom around their point (`wheel_zooms` turns that round: the plain wheel zooms, Ctrl scrolls); a double press zooms in around the point pressed, and back out to the whole once
/// zoomed in as far as allowed. With the focus on it, `+` and `-` zoom around the middle, `0` shows the whole and the
/// arrows move the zoomed content. A video inside is drawn, and so decoded, at its zoomed size.
pub struct ZoomView<'a> {
    cx: &'a ViewCx,
    key: String,
    state: ZoomState,
    max: f32,
    wheel_zooms: bool,
}

/// The view fills its parent; `content` fills the zoomed box.
pub fn zoom_view<'a>(cx: &'a ViewCx, key: impl Into<String>, state: &ZoomState) -> ZoomView<'a> {
    ZoomView {
        cx,
        key: key.into(),
        state: *state,
        max: MAX,
        wheel_zooms: false,
    }
}

/// Where the box is scrolled for `zoom`, so the point `at` of the box shows what it showed at the zoom `from` with the
/// box scrolled to `scroll`.
fn around(from: f32, zoom: f32, scroll: (f64, f64), at: (f32, f32), size: Option<(f32, f32)>) -> (f64, f64) {
    let ratio = f64::from(zoom) / f64::from(from.max(f32::EPSILON));
    let axis = |scroll: f64, at: f32, side: Option<f32>| {
        let target = (scroll + f64::from(at)) * ratio - f64::from(at);
        let most = side.map_or(f64::INFINITY, |side| f64::from(side) * (f64::from(zoom) - 1.0));
        target.clamp(0.0, most.max(0.0))
    };
    (
        axis(scroll.0, at.0, size.map(|size| size.0)),
        axis(scroll.1, at.1, size.map(|size| size.1)),
    )
}

/// Where an arrow key scrolls the content at `zoom`; `None` for another key and where there is nowhere to go.
fn arrow_scroll(key: Key, zoom: f32, scroll: (f64, f64), size: Option<(f32, f32)>) -> Option<(f64, f64)> {
    let (width, height) = size?;
    let moved = |at: f64, side: f32, way: f32| {
        let most = f64::from(side) * (f64::from(zoom) - 1.0);
        (at + f64::from(side * ARROW * way)).clamp(0.0, most.max(0.0))
    };
    let to = match key {
        Key::Left => (moved(scroll.0, width, -1.0), scroll.1),
        Key::Right => (moved(scroll.0, width, 1.0), scroll.1),
        Key::Up => (scroll.0, moved(scroll.1, height, -1.0)),
        Key::Down => (scroll.0, moved(scroll.1, height, 1.0)),
        _ => return None,
    };
    (to != scroll).then_some(to)
}

fn middle(size: Option<(f32, f32)>) -> (f32, f32) {
    size.map_or((0.0, 0.0), |(width, height)| (width / 2.0, height / 2.0))
}

impl ZoomView<'_> {
    /// The largest zoom, 8 by default.
    #[must_use]
    pub fn max(mut self, max: f32) -> Self {
        self.max = max.max(1.0);
        self
    }

    /// The plain wheel zooms around the pointer and the wheel with Ctrl scrolls, instead of the other way round: for
    /// an image viewer.
    #[must_use]
    pub fn wheel_zooms(mut self) -> Self {
        self.wheel_zooms = true;
        self
    }

    /// Zooming by `factor` around the middle of the box, within 1 and the largest zoom: for buttons and keys.
    pub fn by(&self, factor: f32) -> ZoomInput {
        let size = self.size();
        let zoom = (self.state.zoom * factor).clamp(1.0, self.max);
        ZoomInput::To {
            zoom,
            scroll: around(self.state.zoom, zoom, self.scroll(), middle(size), size),
        }
    }

    fn size(&self) -> Option<(f32, f32)> {
        self.cx.viewport(&self.key).map(|size| (size.width, size.height))
    }

    fn scroll(&self) -> (f64, f64) {
        let scroll = self.cx.scroll(&self.key);
        (scroll.x, scroll.y)
    }

    pub fn build<Msg: 'static>(
        self,
        content: Element<Msg>,
        map: impl Fn(ZoomInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let (from, max, scroll, size) = (self.state.zoom, self.max, self.scroll(), self.size());
        let map = Arc::new(map);
        let to = move |zoom: f32, at: (f32, f32)| ZoomInput::To {
            zoom,
            scroll: around(from, zoom, scroll, at, size),
        };
        let pressed = Handler::Map(Arc::new({
            let map = Arc::clone(&map);
            move |data: &EventData| match data {
                EventData::PointerDown(press) if press.clicks == 2 => {
                    let zoom = if from < max { (from * STEP).min(max) } else { 1.0 };
                    Some(map(to(zoom, (press.x - scroll.0 as f32, press.y - scroll.1 as f32))))
                }
                EventData::PointerDown(_) => Some(map(ZoomInput::Pressed)),
                _ => None,
            }
        }));
        let percent = |share: f32| Size {
            width: Dimension::Percent(100.0 * share),
            height: Dimension::Percent(100.0 * share),
        };
        let content = content.map_node(|mut node| {
            node.layout.size = percent(1.0);
            node
        });
        let content_key = NodeKey::joined(&self.key, "-content");
        let zoomed = Element::new(content_key.clone(), Role::Group)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: percent(self.state.zoom),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            // The edges of zoomed content are out of sight, so the view shows the ring for it.
            .style(Style::default().focus_ring(FocusRing::Hidden))
            .child(content)
            .on_event(pressed, EventKind::PointerDown)
            .on_key({
                let map = Arc::clone(&map);
                move |key, _| {
                    if let Some(scroll) = arrow_scroll(key, from, scroll, size) {
                        return Some(map(ZoomInput::To { zoom: from, scroll }));
                    }
                    let zoom = match key {
                        Key::Char('+' | '=') => from * STEP,
                        Key::Char('-') => from / STEP,
                        Key::Char('0') => 1.0,
                        _ => return None,
                    };
                    Some(map(to(zoom.clamp(1.0, max), middle(size))))
                }
            });
        let view = Element::new(self.key, Role::ScrollView)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: percent(1.0),
                overflow_x: Overflow::Scroll,
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .child(zoomed)
            .forward_focus(content_key)
            .drag_scrolls(None)
            .on_pinch(move |pinch| map(to((from * pinch.scale).clamp(1.0, max), (pinch.x, pinch.y))));
        let view = if self.wheel_zooms { view.wheel_zooms() } else { view };
        if self.state.request == 0 {
            return view;
        }
        view.scroll_to_point(self.state.request, self.state.scroll.0, self.state.scroll.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_point_zoomed_around_stays_where_it_was_within_the_content() {
        assert_eq!(
            around(1.0, 2.0, (0.0, 0.0), (100.0, 50.0), Some((400.0, 300.0))),
            (100.0, 50.0)
        );
        assert_eq!(around(2.0, 4.0, (100.0, 50.0), (100.0, 50.0), None), (300.0, 150.0));
        assert_eq!(
            around(2.0, 1.0, (100.0, 50.0), (10.0, 10.0), Some((400.0, 300.0))),
            (0.0, 0.0)
        );
        assert_eq!(
            around(4.0, 2.0, (1200.0, 900.0), (0.0, 0.0), Some((400.0, 300.0))),
            (400.0, 300.0),
            "no further than the content reaches"
        );
        let mut state = ZoomState::default();
        state.apply(ZoomInput::Pressed);
        assert_eq!(state, ZoomState::default());
        state.apply(ZoomInput::To {
            zoom: 2.0,
            scroll: (1.0, 2.0),
        });
        assert_eq!((state.zoom(), state.request), (2.0, 1));
    }
}
