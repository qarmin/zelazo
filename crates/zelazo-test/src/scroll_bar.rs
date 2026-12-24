//! Scroll bars under the pointer: a press on a scrolling node's bar grabs its thumb (on the track, the thumb jumps
//! under the pointer first) and moving the pointer scrolls; nothing under the bar sees the press.

use zelazo_ir::NodeKey;
use zelazo_layout::{Axis, Point};
use zelazo_scene::scroll_bar_look;

use crate::{error::HarnessError, harness::HarnessCore};

/// The bar held down: whose, which way it runs, and where on the thumb it was grabbed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BarGrab {
    key: NodeKey,
    axis: Axis,
    grab: f32,
}

const fn along(point: Point, axis: Axis) -> f32 {
    match axis {
        Axis::Vertical => point.y,
        Axis::Horizontal => point.x,
    }
}

impl HarnessCore {
    /// Whether `point` is on a scroll bar that nothing on a higher layer covers: what a press grabs, so what lies
    /// behind it is not hovered either.
    pub(crate) fn on_scroll_bar(&mut self, point: Point) -> Result<bool, HarnessError> {
        let look = scroll_bar_look(self.runtime.theme());
        let layout = self.layout()?;
        let chain = layout.hit_chain(point);
        let Some((depth, node)) = chain.iter().enumerate().find_map(|(depth, node)| {
            node.scroll_bars(look)
                .into_iter()
                .any(|bar| bar.hit_area().contains(point))
                .then_some((depth, *node))
        }) else {
            return Ok(false);
        };
        Ok(!chain.iter().take(depth).any(|above| above.layer > node.layer))
    }

    /// Grabs the scroll bar under `point`, if there is one and nothing on a higher layer covers it.
    pub(crate) fn grab_scroll_bar(&mut self, point: Point) -> Result<bool, HarnessError> {
        let look = scroll_bar_look(self.runtime.theme());
        let layout = self.layout()?;
        let chain = layout.hit_chain(point);
        let Some((depth, node, bar)) = chain.iter().enumerate().find_map(|(depth, node)| {
            let bar = node
                .scroll_bars(look)
                .into_iter()
                .find(|bar| bar.hit_area().contains(point))?;
            Some((depth, *node, bar))
        }) else {
            return Ok(false);
        };
        if chain.iter().take(depth).any(|above| above.layer > node.layer) {
            return Ok(false);
        }
        let key = node.key.clone();
        let at = along(point, bar.axis);
        let start = bar.thumb_start();
        let length = match bar.axis {
            Axis::Vertical => bar.thumb.height,
            Axis::Horizontal => bar.thumb.width,
        };
        let grab = if (start..=start + length).contains(&at) {
            at - start
        } else {
            length / 2.0
        };
        self.ground(&key);
        self.bar_grab = Some(BarGrab {
            key,
            axis: bar.axis,
            grab,
        });
        self.drag_scroll_bar(point)?;
        Ok(true)
    }

    /// While a bar is held: scrolls its node so the thumb follows the pointer. False when no bar is held.
    pub(crate) fn drag_scroll_bar(&mut self, point: Point) -> Result<bool, HarnessError> {
        let Some(grab) = self.bar_grab.clone() else {
            return Ok(false);
        };
        let look = scroll_bar_look(self.runtime.theme());
        let Some(bar) = self
            .layout()?
            .get(&grab.key)
            .and_then(|node| node.scroll_bars(look).into_iter().find(|bar| bar.axis == grab.axis))
        else {
            return Ok(true);
        };
        let offset = f64::from(bar.offset_at(along(point, grab.axis) - grab.grab));
        let current = self.runtime.ui().scroll.get(&grab.key).copied().unwrap_or_default();
        let (x, y) = match grab.axis {
            Axis::Vertical => (current.x, offset),
            Axis::Horizontal => (offset, current.y),
        };
        self.scroll_to(&grab.key, x, y)?;
        Ok(true)
    }

    /// Lets go of a held bar; true when one was held, so the release is not a click.
    pub(crate) fn release_scroll_bar(&mut self) -> bool {
        self.bar_grab.take().is_some()
    }
}
