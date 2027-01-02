//! The wheel over a node and what scrolls by it.

use zelazo_app::{BuildCause, EventData, Modifiers, ScrollOffset, Wheel};
use zelazo_behavior::MIN_SPEED;
use zelazo_ir::{EventKind, NodeKey};
use zelazo_layout::Point;

use crate::{HarnessError, cause::Reason, harness::HarnessCore, selector::Selector};

/// A wheel that rests this long, on the application's clock, lets go of the node it scrolls (as in Chromium).
const HOLD_MS: u64 = 500;
/// The pointer may go this far, in units of layout, before the wheel looks again for what is under it.
const HOLD_SLOP: f32 = 10.0;

/// What a turn of the wheel did to the node that has it.
#[derive(Clone, Copy, Debug)]
enum Turned {
    /// It scrolled by this much.
    Moved(f64, f64),
    /// It took the turn itself (`Element::on_wheel`).
    Taken,
    /// It has the wheel and stands at its end.
    AtEnd,
}

/// The node that the wheel turns, for as long as it turns on in one place.
#[derive(Clone, Debug)]
pub(crate) struct WheelHold {
    key: NodeKey,
    at: Point,
    until_ms: u64,
    modifiers: Modifiers,
    /// The node scrolls, it does not take the wheel for something of its own.
    scrolls: bool,
}

impl WheelHold {
    fn lasts(&self, core: &HarnessCore, point: Point) -> bool {
        core.runtime.clock().now_ms() < self.until_ms
            && core.reported_modifiers == self.modifiers
            && (point.x - self.at.x).hypot(point.y - self.at.y) < HOLD_SLOP
    }
}

/// A node under the pointer that the wheel may turn.
struct WheelBox {
    key: NodeKey,
    /// How far it scrolls on each axis.
    range: (f64, f64),
    from_right: bool,
    hears: bool,
}

impl WheelBox {
    /// How a turn moves this box: with Shift a wheel that turns only one way goes sideways. Where the system swaps the
    /// axes itself (macOS) nothing is left to swap.
    fn turn(&self, (dx, dy): (f32, f32), modifiers: Modifiers) -> (f32, f32) {
        if modifiers.shift && dx == 0.0 {
            self.sideways(dy)
        } else {
            (dx, dy)
        }
    }

    /// On along the text.
    fn sideways(&self, dy: f32) -> (f32, f32) {
        (if self.from_right { -dy } else { dy }, 0.0)
    }
}

impl HarnessCore {
    /// Turns the wheel over a node that listens for it (`Element::on_wheel`), or scrolls a node by a wheel delta, never past its content, and tells the application when it listens.
    pub fn scroll(&mut self, selector: impl Into<Selector>, dx: f32, dy: f32) -> Result<(), HarnessError> {
        self.close_hints(Reason::Scroll);
        self.show_focus_first()?;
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
        self.ground(&key);
        let (x, y) = self.scrolled_by(&key, dx, dy)?;
        self.scroll_to(&key, x, y)
    }

    /// A wheel turned over a window point: the innermost node under it that takes the wheel (`Element::on_wheel`) or
    /// can still move that way does, so a list at its end hands the wheel to the page around it. Returns the node that moved or took the wheel.
    /// It keeps the wheel until the wheel rests for half a second of the application's clock, the pointer goes elsewhere or the modifiers
    /// change: a list that a scrolling page brings under the pointer does not stop the page, and the turns left over at the end of a list
    /// do not move the page. The point is matched
    /// against the last frame, what is on screen: a hovered row or a running transition changes nothing the wheel
    /// cares about, and painting again for each turn of a fast wheel would cost a frame per turn. A box of pages
    /// (`Element::drag_pages`) turns on to the next page once the wheel rests. Where nothing under the
    /// pointer scrolls up and down, a turn of `dy` moves what scrolls sideways along its text, and with Shift held it does so anywhere.
    pub fn scroll_at(&mut self, x: f32, y: f32, dx: f32, dy: f32) -> Result<Option<NodeKey>, HarnessError> {
        self.close_hints(Reason::Scroll);
        self.show_focus_first()?;
        self.end_middle_scroll();
        let point = Point { x, y };
        let held = self.wheel_hold.take().filter(|hold| hold.lasts(self, point));
        let boxes = self.wheel_boxes(point)?;
        let kept = match &held {
            Some(hold) => self.turn_held(&hold.key, &boxes, point, (dx, dy))?,
            None => None,
        };
        let turned = match kept {
            Some(kept) => Some(kept),
            None => self.turn_first(&boxes, point, (dx, dy))?,
        };
        let Some((key, turned)) = turned else {
            return Ok(None);
        };
        self.wheel_hold = Some(WheelHold {
            at: held.filter(|hold| hold.key == key).map_or(point, |hold| hold.at),
            key: key.clone(),
            until_ms: self.runtime.clock().now_ms().saturating_add(HOLD_MS),
            modifiers: self.reported_modifiers,
            scrolls: !matches!(turned, Turned::Taken),
        });
        match turned {
            Turned::AtEnd => return Ok(None),
            Turned::Taken => {}
            Turned::Moved(x, y) => {
                // What glides elsewhere goes on to where it rests.
                self.ground(&key);
                self.rest_after_wheel(&key, (x, y));
                self.repeat_drag()?;
            }
        }
        Ok(Some(key))
    }

    /// The fingers that turned the wheel on a touchpad left it at this speed, in units of layout of content movement per
    /// second: the node that has the wheel glides on, as after a finger on a touch screen. For systems that send no
    /// momentum of their own (Linux); the next turn of the wheel, or a press, ends the glide. Returns whether something glides.
    pub fn wheel_lifted(&mut self, speed_x: f32, speed_y: f32) -> Result<bool, HarnessError> {
        let Some(hold) = self.wheel_hold.take().filter(|hold| hold.lasts(self, hold.at)) else {
            return Ok(false);
        };
        let boxes = self.wheel_boxes(hold.at)?;
        let held = boxes.iter().find(|found| hold.scrolls && found.key == hold.key);
        let Some(held) = held.filter(|_| speed_x.hypot(speed_y) >= MIN_SPEED as f32) else {
            return Ok(false);
        };
        let mut speed = held.turn((speed_x, speed_y), hold.modifiers);
        if speed.0 == 0.0 && held.range.1 <= 0.0 {
            speed = held.sideways(speed.1);
        }
        Ok(self.glide_after_wheel(&held.key, (f64::from(speed.0), f64::from(speed.1))))
    }

    /// The next frame would bring a focus that moved since the last one into sight, and take back what the wheel does now.
    fn show_focus_first(&mut self) -> Result<(), HarnessError> {
        let ui = self.runtime.ui();
        if ui.focus.is_some() && ui.focus_moves != self.memory.revealed {
            self.ensure_frame()?;
        }
        Ok(())
    }

    /// The nodes under `point` that scroll or listen for the wheel, from the innermost outwards.
    fn wheel_boxes(&mut self, point: Point) -> Result<Vec<WheelBox>, HarnessError> {
        if self.rendered.is_none() {
            self.ensure_frame()?;
        }
        let Some(layout) = self.hit_layout() else {
            return Ok(Vec::new());
        };
        let boxes = layout.hit_chain(point).into_iter().filter_map(|placed| {
            let range = placed.scroll_range();
            let hears = self.handles(&placed.key, EventKind::Wheel);
            (range.width > 0.0 || range.height > 0.0 || hears).then(|| WheelBox {
                key: placed.key.clone(),
                range: (range.width, range.height),
                from_right: placed.bar_at_left || placed.lead.width > 0.0,
                hears,
            })
        });
        Ok(boxes.collect())
    }

    /// The first of `boxes` that takes the turn or moves by it.
    fn turn_first(
        &mut self,
        boxes: &[WheelBox],
        point: Point,
        by: (f32, f32),
    ) -> Result<Option<(NodeKey, Turned)>, HarnessError> {
        for found in boxes {
            if found.hears && self.offer_wheel(&found.key, point, by)? {
                return Ok(Some((found.key.clone(), Turned::Taken)));
            }
            let turn = found.turn(by, self.reported_modifiers);
            if let Some((x, y)) = self.scroll_if_moves(&found.key, turn, found.range)? {
                return Ok(Some((found.key.clone(), Turned::Moved(x, y))));
            }
        }
        // A wheel that turns only one way still walks a row that nothing around it scrolls up and down.
        if by.0 == 0.0 && boxes.iter().all(|found| found.range.1 <= 0.0) {
            for found in boxes {
                if let Some((x, y)) = self.scroll_if_moves(&found.key, found.sideways(by.1), found.range)? {
                    return Ok(Some((found.key.clone(), Turned::Moved(x, y))));
                }
            }
        }
        Ok(None)
    }

    /// The turn goes to the node that has the wheel, which may be at its end; `None` when it does not scroll that way.
    fn turn_held(
        &mut self,
        key: &NodeKey,
        boxes: &[WheelBox],
        point: Point,
        by: (f32, f32),
    ) -> Result<Option<(NodeKey, Turned)>, HarnessError> {
        let Some(found) = boxes.iter().find(|found| found.key == *key) else {
            return Ok(None);
        };
        if found.hears && self.offer_wheel(key, point, by)? {
            return Ok(Some((key.clone(), Turned::Taken)));
        }
        let turn = found.turn(by, self.reported_modifiers);
        let range = if turn.0.abs() > turn.1.abs() {
            found.range.0
        } else {
            found.range.1
        };
        if range <= 0.0 {
            return Ok(None);
        }
        let moved = self.scroll_if_moves(key, turn, found.range)?;
        let turned = moved.map_or(Turned::AtEnd, |(x, y)| Turned::Moved(x, y));
        Ok(Some((key.clone(), turned)))
    }

    /// Gives the wheel to a node that listens for it; whether it took it.
    fn offer_wheel(&mut self, key: &NodeKey, point: Point, (dx, dy): (f32, f32)) -> Result<bool, HarnessError> {
        if !self.handles(key, EventKind::Wheel) {
            return Ok(false);
        }
        let (x, y, (width, height)) = self.local_and_size(key, point)?;
        let modifiers = self.reported_modifiers;
        self.tell(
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
        .map(|sent| sent.is_some())
    }

    /// Scrolls `key`, which goes as far as `max`; how far it went, `None` for not at all.
    pub(crate) fn scroll_if_moves(
        &mut self,
        key: &NodeKey,
        by: (f32, f32),
        max: (f64, f64),
    ) -> Result<Option<(f64, f64)>, HarnessError> {
        let current = self.runtime.ui().scroll.get(key).copied().unwrap_or_default();
        let (x, y) = self.moved(key, by, max);
        let by = (x - current.x, y - current.y);
        if by.0.abs() <= f64::EPSILON && by.1.abs() <= f64::EPSILON {
            return Ok(None);
        }
        self.scroll_to(key, x, y)?;
        Ok(Some(by))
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
    fn moved(&self, key: &NodeKey, (dx, dy): (f32, f32), (max_x, max_y): (f64, f64)) -> (f64, f64) {
        let clamp = |value: f64, max: f64| {
            if value.is_finite() { value.clamp(0.0, max) } else { 0.0 }
        };
        let current = self.runtime.ui().scroll.get(key).copied().unwrap_or_default();
        (
            clamp(current.x + f64::from(dx), max_x),
            clamp(current.y + f64::from(dy), max_y),
        )
    }

    /// Builds the view again when it reads where one of the nodes, whose offsets changed, is scrolled to.
    pub(crate) fn rebuild_if_read<'a>(&mut self, moved: impl IntoIterator<Item = &'a NodeKey>) {
        let read = moved.into_iter().find(|key| self.runtime.view_reads_scroll_of(key));
        if let Some(key) = read {
            self.runtime.rebuild_for(BuildCause::Scroll, Some(key.clone()));
        }
    }

    pub(crate) fn scroll_to(&mut self, key: &NodeKey, x: f64, y: f64) -> Result<(), HarnessError> {
        let ui = self.runtime.ui_mut();
        ui.scroll.insert(key.clone(), ScrollOffset { x, y });
        self.rebuild_if_read([key]);
        self.dirty.add(Reason::Scroll);
        if self.runtime.handles(key, EventKind::Scroll) {
            self.dispatch(key, &EventData::Scroll { x, y })?;
        }
        Ok(())
    }
}
