//! What keeps moving after a release at speed, on the application's clock.

use zelazo_app::{FarStart, StartAxis};
use zelazo_behavior::{DECELERATION, Glide, MIN_SPEED};
use zelazo_ir::NodeKey;

use super::{FRAME_MS, Flight, Motion, Rest, scroll_pan};
use crate::{error::HarnessError, harness::HarnessCore};

impl HarnessCore {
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
        let Some(flight) = self.flight.as_mut().filter(|flight| flight.last_ms != now) else {
            return Ok(());
        };
        flight.last_ms = now;
        let key = flight.key.clone();
        match flight.motion.clone() {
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
                let to_y = y.map_or(current.y, |glide| glide.at(now));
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
        let max = (f64::from(range.width), f64::from(range.height));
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
            self.flight = Some(Flight {
                key,
                last_ms: now,
                motion: Motion::Scroll { x, y },
            });
        }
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
