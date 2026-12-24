//! The wheel over a node and what scrolls by it.

use zelazo_app::{EventData, ScrollOffset, Wheel};
use zelazo_ir::{EventKind, NodeKey};
use zelazo_layout::Point;

use crate::{HarnessError, cause::Reason, harness::HarnessCore, selector::Selector};

/// The box that scrolled, and by how much; by nothing for a node that took the wheel itself (`Element::on_wheel`).
pub(crate) struct Scrolled {
    pub key: NodeKey,
    pub by: (f64, f64),
}

impl HarnessCore {
    /// Turns the wheel over a node that listens for it (`Element::on_wheel`), or scrolls a node by a wheel delta, never past its content, and tells the application when it listens.
    pub fn scroll(&mut self, selector: impl Into<Selector>, dx: f32, dy: f32) -> Result<(), HarnessError> {
        self.close_hints(Reason::Scroll);
        let key = self.resolve(selector)?;
        let centre = self.layout()?.get(&key).map(|placed| Point {
            x: placed.rect.x + placed.rect.width / 2.0,
            y: placed.rect.y + placed.rect.height / 2.0,
        });
        if let Some(centre) = centre
            && self.offer_wheel(&key, centre, (dx, dy))?
        {
            return Ok(());
        }
        let (x, y) = self.scrolled_by(&key, dx, dy)?;
        self.scroll_to(&key, x, y)
    }

    /// A wheel turned over a window point: the innermost node under it that takes the wheel (`Element::on_wheel`) or
    /// can still move that way does, so a list at its end hands the wheel to the page around it. Returns the node that moved. The point is matched
    /// against the last frame, what is on screen: a hovered row or a running transition changes nothing the wheel
    /// cares about, and painting again for each turn of a fast wheel would cost a frame per turn. A box of pages
    /// (`Element::drag_pages`) turns on to the next page once the wheel rests. Where nothing under the
    /// pointer scrolls up and down, a turn of `dy` moves what scrolls sideways along its text.
    pub fn scroll_at(&mut self, x: f32, y: f32, dx: f32, dy: f32) -> Result<Option<NodeKey>, HarnessError> {
        self.close_hints(Reason::Scroll);
        let Some(Scrolled { key, by }) = self.scroll_chain(Point { x, y }, (dx, dy), false)? else {
            return Ok(None);
        };
        if by == (0.0, 0.0) {
            return Ok(Some(key));
        }
        // What glides elsewhere goes on to where it rests.
        self.ground(&key);
        self.rest_after_wheel(&key, by);
        self.repeat_drag()?;
        Ok(Some(key))
    }

    /// The innermost box under `point` that can still move by `dx`, `dy` moves; with `panned_only` only a box that
    /// asked to be dragged (`Pan::Scroll`) does.
    pub(crate) fn scroll_chain(
        &mut self,
        point: Point,
        (dx, dy): (f32, f32),
        panned_only: bool,
    ) -> Result<Option<Scrolled>, HarnessError> {
        if self.rendered.is_none() {
            self.ensure_frame()?;
        }
        let Some(layout) = self.hit_layout() else {
            return Ok(None);
        };
        let hears = |key: &NodeKey| !panned_only && self.handles(key, EventKind::Wheel);
        let candidates: Vec<(NodeKey, (f32, f32), bool, bool)> = layout
            .hit_chain(point)
            .iter()
            .map(|placed| (placed, placed.scroll_range()))
            .filter(|(placed, range)| range.width > 0.0 || range.height > 0.0 || hears(&placed.key))
            .filter(|(placed, _)| !panned_only || crate::pan::scroll_pan(self.runtime.node(), placed).is_some())
            .map(|(placed, range)| {
                (
                    placed.key.clone(),
                    (range.width, range.height),
                    placed.bar_at_left || placed.lead.width > 0.0,
                    hears(&placed.key),
                )
            })
            .collect();
        for (key, max, _, hears) in &candidates {
            if *hears && self.offer_wheel(key, point, (dx, dy))? {
                return Ok(Some(Scrolled {
                    key: key.clone(),
                    by: (0.0, 0.0),
                }));
            }
            if let Some(scrolled) = self.scroll_if_moves(key, (dx, dy), *max)? {
                return Ok(Some(scrolled));
            }
        }
        // A wheel that turns only one way still walks a row that nothing around it scrolls up and down.
        let only_sideways = dx == 0.0 && candidates.iter().all(|(_, (_, height), ..)| *height <= 0.0);
        if only_sideways && !panned_only {
            for (key, max, from_right, _) in &candidates {
                let along = if *from_right { -dy } else { dy };
                if let Some(scrolled) = self.scroll_if_moves(key, (along, 0.0), *max)? {
                    return Ok(Some(scrolled));
                }
            }
        }
        Ok(None)
    }

    /// Gives the wheel to a node that listens for it; whether it took it.
    fn offer_wheel(&mut self, key: &NodeKey, point: Point, (dx, dy): (f32, f32)) -> Result<bool, HarnessError> {
        if !self.handles(key, EventKind::Wheel) {
            return Ok(false);
        }
        let (x, y, (width, height)) = self.local_and_size(key, point)?;
        let modifiers = self.held_modifiers;
        self.offer(
            key,
            &EventData::Wheel(Wheel {
                dx,
                dy,
                x,
                y,
                width,
                height,
                modifiers,
            }),
        )
    }

    fn scroll_if_moves(
        &mut self,
        key: &NodeKey,
        by: (f32, f32),
        max: (f32, f32),
    ) -> Result<Option<Scrolled>, HarnessError> {
        let current = self.runtime.ui().scroll.get(key).copied().unwrap_or_default();
        let (x, y) = self.moved(key, by, max);
        let by = (x - current.x, y - current.y);
        if by.0.abs() <= f64::EPSILON && by.1.abs() <= f64::EPSILON {
            return Ok(None);
        }
        self.scroll_to(key, x, y)?;
        Ok(Some(Scrolled { key: key.clone(), by }))
    }

    /// The offset of a node after a wheel delta, kept inside its content.
    fn scrolled_by(&mut self, key: &NodeKey, dx: f32, dy: f32) -> Result<(f64, f64), HarnessError> {
        let max = {
            let layout = self.layout()?;
            layout.get(key).map_or((0.0, 0.0), |placed| {
                let range = placed.scroll_range();
                (range.width, range.height)
            })
        };
        Ok(self.moved(key, (dx, dy), max))
    }

    /// Where `key` is scrolled after moving by `dx`, `dy`, kept between 0 and `max`.
    fn moved(&self, key: &NodeKey, (dx, dy): (f32, f32), (max_x, max_y): (f32, f32)) -> (f64, f64) {
        let clamp = |value: f64, max: f32| {
            if value.is_finite() {
                value.clamp(0.0, f64::from(max))
            } else {
                0.0
            }
        };
        let current = self.runtime.ui().scroll.get(key).copied().unwrap_or_default();
        (
            clamp(current.x + f64::from(dx), max_x),
            clamp(current.y + f64::from(dy), max_y),
        )
    }

    pub(crate) fn scroll_to(&mut self, key: &NodeKey, x: f64, y: f64) -> Result<(), HarnessError> {
        let ui = self.runtime.ui_mut();
        ui.scroll.insert(key.clone(), ScrollOffset { x, y });
        if self.runtime.view_reads_scroll_of(key) {
            self.runtime.refresh();
        }
        self.dirty.add(Reason::Scroll);
        if self.runtime.handles(key, EventKind::Scroll) {
            self.dispatch(key, &EventData::Scroll { x, y })?;
        }
        Ok(())
    }
}
