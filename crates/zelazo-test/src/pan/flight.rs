//! What keeps moving after a release at speed, on the application's clock.

use zelazo_app::{FarStart, StartAxis};
use zelazo_behavior::{DECELERATION, Glide, MIN_SPEED};
use zelazo_ir::NodeKey;

use super::{FRAME_MS, Flight, Motion, Rest, scroll_pan};
use crate::{error::HarnessError, harness::HarnessCore};

/// How long the wheel rests before the pages it moved come to rest too: longer than the pauses of a wheel turned on
/// notch by notch and of a touchpad's glide.
const WHEEL_REST_MS: u64 = 150;
/// The least a wheel moves a page to turn it, in units of layout, so that a finger put on a touchpad does not.
const WHEEL_TURN: f64 = 16.0;

/// The glide of pages that a wheel moved by `by` to `position` and left there: on the way it turned to the next page, or
/// back when it hardly moved.
fn page_after_wheel(position: f64, by: f64, page: f64, bounds: (f64, f64), start_ms: u64) -> Option<Glide> {
    let past = (position * by.signum()).rem_euclid(page);
    // The slowest speed that turns a page, so the turn takes the longest a page may.
    let speed = if past >= WHEEL_TURN.min(page / 4.0) {
        MIN_SPEED.copysign(by)
    } else {
        0.0
    };
    Glide::page(position, speed, page, bounds, start_ms)
}

impl HarnessCore {
    pub(super) fn take_off(&mut self, key: NodeKey, last_ms: u64, motion: Motion) {
        let request = self.runtime.ui().scroll_request(&key);
        let place = self.runtime.ui().scroll_place(&key).map(str::to_owned);
        let unseen = self.runtime.ui().unseen_scroll(&key);
        self.flight = Some(Flight {
            key,
            last_ms,
            motion,
            request,
            place,
            unseen,
        });
    }

    /// Stops `key` when it glides: something else says where it stands from now on.
    pub(crate) fn ground(&mut self, key: &NodeKey) {
        self.flight.take_if(|flight| flight.key == *key);
    }

    /// When the glide wants its next step, on the application's clock.
    pub(crate) fn next_flight_ms(&self) -> Option<u64> {
        let flight = self.flight.as_ref()?;
        let end = match &flight.motion {
            Motion::Scroll { x, y } => x.iter().chain(y).map(Glide::end_ms).max().unwrap_or(flight.last_ms),
            Motion::Value { travel, .. } => travel.end_ms(),
        };
        Some((flight.last_ms + FRAME_MS).min(end))
    }

    /// Puts what glides where the clock says it is now; the end of a value's glide tells it that it settled.
    pub(crate) fn fly(&mut self) -> Result<(), HarnessError> {
        let now = self.runtime.clock().now_ms();
        let Some(flight) = self.flight.as_mut().filter(|flight| flight.last_ms < now) else {
            return Ok(());
        };
        flight.last_ms = now;
        let (key, request) = (flight.key.clone(), flight.request);
        let ui = self.runtime.ui();
        if ui.scroll_request(&key) != request || ui.scroll_place(&key) != flight.place.as_deref() {
            self.flight = None;
            return Ok(());
        }
        let came = ui.unseen_scroll(&key) - flight.unseen;
        let motion = flight.motion.clone();
        self.note_slide(&key);
        match motion {
            Motion::Scroll { x, y } => {
                if x.iter().chain(&y).all(|glide| glide.done(now)) {
                    let end = x.iter().chain(&y).map(Glide::end_ms).max().unwrap_or(now);
                    self.flight = None;
                    self.calm_until(&key, end);
                    let arrival = |glide: &Option<Glide>| glide.as_ref().map_or(0.0, Glide::arrival) as f32;
                    let speed = (arrival(&x), arrival(&y));
                    if speed != (0.0, 0.0) {
                        self.bounce(key.clone(), speed, end);
                    }
                }
                let current = self.runtime.ui().scroll.get(&key).copied().unwrap_or_default();
                let to_x = x.map_or(current.x, |glide| glide.at(now));
                let to_y = y.map_or(current.y, |glide| glide.at(now) + came);
                if self.runtime.node().find(&key).is_some() {
                    self.scroll_to(&key, to_x, to_y)?;
                } else {
                    self.flight = None;
                }
            }
            Motion::Value { travel, value } => {
                let settled = travel.done(now);
                if settled {
                    self.flight = None;
                    self.calm_until(&key, travel.end_ms());
                }
                let at = travel.at(now) / f64::from(value.unit.abs());
                self.slide(&key, at, settled)?;
            }
        }
        Ok(())
    }

    /// Lets the box go on after a release at `(vx, vy)`, or come to rest on its grid. A box whose content begins before it
    /// (`NodeLayout::lead`) has its grid counted from there.
    pub(super) fn glide_scroll(&mut self, key: NodeKey, (vx, vy): (f64, f64), now: u64) {
        let Some(placed) = self.rendered.as_ref().and_then(|rendered| rendered.layout.get(&key)) else {
            return;
        };
        let rest = scroll_pan(self.runtime.node(), placed).unwrap_or(Rest::Anywhere);
        let grid = match rest {
            Rest::Rows(rows) => Some(rows),
            Rest::Anywhere | Rest::Pages(_) => None,
        };
        let elastic = rest == Rest::Anywhere && crate::overshoot::is_elastic(self.runtime.node(), placed);
        let range = placed.scroll_range();
        let max = (range.width, range.height);
        let lead = placed.lead;
        let current = self.runtime.ui().scroll.get(&key).copied().unwrap_or_default();
        let speed = vx.hypot(vy);
        // The content moves against the pointer's offset: a finger going up scrolls down.
        let axis = |position: f64, velocity: f64, max: f64, lead: f32| {
            if max <= 0.0 {
                return None;
            }
            let lead = f64::from(lead);
            let (position, bounds) = (position - lead, (-lead, max - lead));
            if let Rest::Pages(page) = rest {
                let fast = if speed >= MIN_SPEED { -velocity } else { 0.0 };
                return Glide::page(position, fast, page, bounds, now).map(|glide| glide.shifted(lead));
            }
            let glide = if speed >= MIN_SPEED {
                let deceleration = DECELERATION * velocity.abs() / speed;
                let flung = if elastic {
                    Glide::fling_through(position, -velocity, deceleration, bounds, now)
                } else {
                    Glide::fling(position, -velocity, deceleration, bounds, grid, now)
                };
                flung.or_else(|| Glide::settle(position, bounds, grid, now))
            } else {
                Glide::settle(position, bounds, grid, now)
            };
            glide.map(|glide| glide.shifted(lead))
        };
        let (x, y) = (
            axis(current.x, vx, max.0, lead.width),
            axis(current.y, vy, max.1, lead.height),
        );
        if x.is_some() || y.is_some() {
            self.take_off(key, now, Motion::Scroll { x, y });
        }
    }

    /// Pages that the wheel moved by `by` come to rest on one once the wheel stops; any other box stays where it is.
    pub(crate) fn rest_after_wheel(&mut self, key: &NodeKey, by: (f64, f64)) {
        let Some(placed) = self.rendered.as_ref().and_then(|rendered| rendered.layout.get(key)) else {
            return;
        };
        let Some(Rest::Pages(page)) = scroll_pan(self.runtime.node(), placed).filter(|_| self.pan.is_none()) else {
            return;
        };
        let (range, lead) = (placed.scroll_range(), placed.lead);
        let current = self.runtime.ui().scroll.get(key).copied().unwrap_or_default();
        let start_ms = self.runtime.clock().now_ms().saturating_add(WHEEL_REST_MS);
        let axis = |position: f64, by: f64, max: f64, lead: f32| {
            let lead = f64::from(lead);
            let glide = page_after_wheel(position - lead, by, page, (-lead, max - lead), start_ms)?;
            (max > 0.0).then(|| glide.shifted(lead))
        };
        let (x, y) = (
            axis(current.x, by.0, range.width, lead.width),
            axis(current.y, by.1, range.height, lead.height),
        );
        if x.is_some() || y.is_some() {
            self.take_off(key.clone(), start_ms, Motion::Scroll { x, y });
        }
    }

    /// Lets a box go on that the fingers on a touchpad scrolled at `speed`; whether it does. Pages turn by themselves once
    /// the wheel rests (`rest_after_wheel`).
    pub(crate) fn glide_after_wheel(&mut self, key: &NodeKey, (x, y): (f64, f64)) -> bool {
        let placed = self.rendered.as_ref().and_then(|rendered| rendered.layout.get(key));
        let pages = placed.and_then(|placed| scroll_pan(self.runtime.node(), placed));
        if matches!(pages, Some(Rest::Pages(_))) {
            return false;
        }
        let now = self.runtime.clock().now_ms();
        self.glide_scroll(key.clone(), (-x, -y), now);
        self.flight.as_ref().is_some_and(|flight| flight.key == *key)
    }

    /// Keeps the boxes that start at their far end where they were (`UiStore::hold_far_starts`), and one that glides on
    /// its way from there.
    pub(crate) fn hold_far_starts(&mut self, starts: &[FarStart]) {
        for (key, axis, by) in self.runtime.ui_mut().hold_far_starts(starts) {
            if let Some(flight) = self.flight.as_mut().filter(|flight| flight.key == key)
                && let Motion::Scroll { x, y } = &mut flight.motion
            {
                let glide = match axis {
                    StartAxis::Across => x,
                    StartAxis::Down => y,
                };
                *glide = glide.map(|glide| glide.shifted(by));
            }
        }
    }
}
