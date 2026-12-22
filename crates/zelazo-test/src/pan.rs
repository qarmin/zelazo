//! Dragging that scrolls or moves a value, as a finger does on a touch screen: a press that moves far enough becomes a
//! pan instead of a click, and a release at speed glides on, slowing down on the application's clock.
use zelazo_app::{EventData, Slide};
use zelazo_behavior::{DECELERATION, Glide, MAX_SPEED, MIN_SPEED, Spring, TAP_BLOCK_MS, Travel, Velocity};
use zelazo_ir::{EventKind, Node, NodeKey, Pan, PanAxis, PanValue};
use zelazo_layout::{NodeLayout, Point};

use crate::{error::HarnessError, harness::HarnessCore, selector::Selector};

/// How far a press may move and still be a click, in units of layout.
const SLOP: f32 = 10.0;
/// How often a glide moves, on the application's clock.
const FRAME_MS: u64 = 16;

/// A press that may turn into a pan.
#[derive(Clone, Debug)]
pub(crate) struct Panning {
    /// Where the button went down: the boxes under this point are the ones a pan scrolls.
    from: Point,
    last: Point,
    /// The pointer left the slop: the press scrolls and its release clicks nothing.
    moving: bool,
    /// The axis a scroll keeps once it left the slop, when boxes that scroll along different axes are under the finger
    /// (a row of pictures in a list): the other axis of the finger is let go, as Qt `Flickable` and Android do.
    lock: Option<PanAxis>,
    velocity: Velocity,
    what: Panned,
}

#[derive(Clone, Debug)]
enum Panned {
    /// `any` box under the press scrolls (a finger), or only those that ask for it; `moved` is the last that did.
    Scroll { any: bool, moved: Option<NodeKey> },
    /// A node's value follows the pointer from `start`, counted from where the pointer left the slop.
    Value {
        key: NodeKey,
        value: PanValue,
        start: f64,
        anchor: Option<Point>,
    },
}

/// What keeps moving after a release at speed.
#[derive(Clone, Debug)]
pub(crate) struct Flight {
    key: NodeKey,
    last_ms: u64,
    motion: Motion,
}

/// A box that stopped moving under the finger a moment ago: a press on it before `until_ms` clicks nothing.
#[derive(Clone, Debug)]
pub(crate) struct Calm {
    key: NodeKey,
    until_ms: u64,
}

#[derive(Clone, Debug)]
enum Motion {
    Scroll {
        x: Option<Glide>,
        y: Option<Glide>,
    },
    /// In units of layout along the axis: the value times the length of its unit.
    Value {
        travel: Travel,
        value: PanValue,
    },
}

/// Where a dragged box comes to rest after a release.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Rest {
    Anywhere,
    /// On a multiple of this many units.
    Rows(f64),
    /// On the next page edge the release moves to.
    Pages(f64),
}

/// Where a scrolling box that asked to be dragged rests, or `None` when it did not ask.
pub(crate) fn scroll_pan(root: &Node, placed: &NodeLayout) -> Option<Rest> {
    match root.at_idx(placed.path.idx()).map(|node| &node.pan) {
        Some(Pan::Scroll | Pan::ElasticScroll { rows: None }) => Some(Rest::Anywhere),
        Some(Pan::ScrollRows(rows) | Pan::ElasticScroll { rows: Some(rows) }) => Some(Rest::Rows(f64::from(*rows))),
        Some(Pan::ScrollPages(page)) => Some(Rest::Pages(f64::from(*page))),
        _ => None,
    }
}

fn along(axis: PanAxis, x: f32, y: f32) -> f32 {
    match axis {
        PanAxis::Horizontal => x,
        PanAxis::Vertical => y,
    }
}

/// The value after the pointer went from `anchor` to `point`, kept in its range, or past an elastic end by half as
/// much as the pointer went beyond it.
fn value_at(value: &PanValue, start: f64, anchor: Point, point: Point) -> f64 {
    let shift = along(value.axis, point.x - anchor.x, point.y - anchor.y) / value.unit;
    let (low, high) = (value.min, value.max.max(value.min));
    let at = start + f64::from(shift);
    if !value.elastic {
        at.clamp(low, high)
    } else if at < low {
        low + (at - low) / 2.0
    } else if at > high {
        high + (at - high) / 2.0
    } else {
        at
    }
}

impl HarnessCore {
    /// A drag of the pointer scrolls what is under it (a touch screen, or a device application driven by a mouse)
    /// instead of only pressing; off by default, as on a desktop, where only boxes with `Element::drag_scrolls` do.
    #[must_use]
    pub fn drag_scrolls(mut self, on: bool) -> Self {
        self.drag_scroll = on;
        self
    }

    pub fn set_drag_scrolls(&mut self, on: bool) {
        self.drag_scroll = on;
    }

    /// Whether a press waits to be told to its node until the finger lifts as a tap.
    pub fn late_down_pending(&self) -> bool {
        self.late_down.is_some()
    }

    pub fn drag_scrolls_now(&self) -> bool {
        self.drag_scroll
    }

    /// Whether something still glides after a release at speed.
    pub fn gliding(&self) -> bool {
        self.flight.is_some()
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

    /// Taps on `key` click nothing for a moment after it stopped moving at `stopped_ms`.
    fn calm_until(&mut self, key: &NodeKey, stopped_ms: u64) {
        self.calm = Some(Calm {
            key: key.clone(),
            until_ms: stopped_ms.saturating_add(TAP_BLOCK_MS),
        });
    }

    fn slide(&mut self, key: &NodeKey, value: f64, settled: bool) -> Result<(), HarnessError> {
        if self.handles(key, EventKind::Slide) {
            self.dispatch(key, &EventData::Slide(Slide { value, settled }))?;
            self.dirty = true;
        }
        Ok(())
    }

    /// A press at `point` on `target`: what glides under it stops, and such a press only catches it (true), clicking
    /// nothing; so does a press on a box that stopped moving less than [`TAP_BLOCK_MS`] ago. Otherwise a press that
    /// may pan is noted.
    pub(crate) fn pan_start(&mut self, point: Option<Point>, target: Option<&NodeKey>) -> Result<bool, HarnessError> {
        self.pan = None;
        let Some(point) = point else {
            return Ok(false);
        };
        let stopped = self.catch_flight(point)?;
        let caught = stopped.as_ref().map(|(_, value)| value.unwrap_or_default());
        let pan_value = target.and_then(|key| {
            let node = self.runtime.node().find(key)?;
            match &node.pan {
                Pan::Value(value) if self.handles(key, EventKind::Slide) && !node.state.disabled => {
                    let start = stopped.as_ref().and_then(|(_, value)| *value);
                    Some((key.clone(), **value, start))
                }
                _ => None,
            }
        });
        let what = match pan_value {
            Some((key, value, start)) => Panned::Value {
                start: start.unwrap_or(value.value),
                key,
                value,
                anchor: caught.map(|_| point),
            },
            None if self.drag_scroll || self.panned_box_under(point) => Panned::Scroll {
                any: self.drag_scroll,
                moved: stopped.map(|(key, _)| key),
            },
            None => return Ok(caught.is_some()),
        };
        let mut velocity = Velocity::default();
        velocity.push(self.runtime.clock().now_ms(), f64::from(point.x), f64::from(point.y));
        self.pan = Some(Panning {
            from: point,
            last: point,
            moving: caught.is_some(),
            lock: None,
            velocity,
            what,
        });
        Ok(caught.is_some())
    }

    /// Stops a glide that `point` lands on, where the clock says it is: the box and, for a value, where it stopped. A
    /// box that came to rest less than [`TAP_BLOCK_MS`] ago counts as caught too, where it rests.
    fn catch_flight(&mut self, point: Point) -> Result<Option<(NodeKey, Option<f64>)>, HarnessError> {
        let now = self.runtime.clock().now_ms();
        let over = |harness: &Self, key: &NodeKey| {
            harness
                .rendered
                .as_ref()
                .and_then(|rendered| rendered.layout.get(key))
                .is_some_and(|placed| placed.rect.contains(point))
        };
        let Some(key) = self.flight.as_ref().map(|flight| flight.key.clone()) else {
            let calm = self
                .calm
                .take()
                .filter(|calm| now < calm.until_ms && over(self, &calm.key));
            return Ok(calm.map(|calm| (calm.key, None)));
        };
        if !over(self, &key) {
            return Ok(None);
        }
        let value = match self.flight.as_ref().map(|flight| &flight.motion) {
            Some(Motion::Value { travel, value }) => Some(travel.at(now) / f64::from(value.unit.abs())),
            _ => None,
        };
        if let Some(flight) = self.flight.as_mut() {
            flight.last_ms = now.wrapping_sub(1);
        }
        self.fly()?;
        self.flight = None;
        Ok(Some((key, value)))
    }

    /// A pan is under way: the finger moved far enough to scroll or slide something.
    pub(crate) fn pan_moving(&self) -> bool {
        self.pan.as_ref().is_some_and(|pan| pan.moving)
    }

    /// A finger is down in a box that scrolls and has not moved far enough to tell a pan from a tap.
    pub(crate) fn pan_undecided(&self) -> bool {
        self.drag_scroll
            && self
                .pan
                .as_ref()
                .is_some_and(|pan| !pan.moving && self.scrolling_box_under(pan.from))
    }

    fn scrolling_box_under(&self, point: Point) -> bool {
        self.hit_layout().is_some_and(|layout| {
            layout.hit_chain(point).iter().any(|placed| {
                let range = placed.scroll_range();
                range.width > 0.0 || range.height > 0.0
            })
        })
    }

    /// Boxes under `point` scroll along one axis only, and not the same one: a horizontal row inside a vertical list.
    fn scroll_axes_differ(&self, point: Point) -> bool {
        self.hit_layout().is_some_and(|layout| {
            let (mut across, mut down) = (false, false);
            for placed in layout.hit_chain(point) {
                let range = placed.scroll_range();
                across |= range.width > 0.0 && range.height <= 0.0;
                down |= range.height > 0.0 && range.width <= 0.0;
            }
            across && down
        })
    }

    fn panned_box_under(&self, point: Point) -> bool {
        self.hit_layout().is_some_and(|layout| {
            let root = self.runtime.node();
            layout.hit_chain(point).iter().any(|placed| {
                let range = placed.scroll_range();
                (range.width > 0.0 || range.height > 0.0) && scroll_pan(root, placed).is_some()
            })
        })
    }

    /// Takes a move of the held pointer when it pans; false leaves it to the pressed node.
    pub(crate) fn pan_move(&mut self, point: Point) -> Result<bool, HarnessError> {
        let Some(mut pan) = self.pan.take() else {
            return Ok(false);
        };
        if !pan.moving {
            let value = matches!(pan.what, Panned::Value { .. });
            let pressed_drags = self
                .tracker
                .pressed()
                .is_some_and(|pressed| self.handles(pressed, EventKind::Drag));
            let (dx, dy) = (point.x - pan.from.x, point.y - pan.from.y);
            if (pressed_drags && !value) || dx.hypot(dy) < SLOP {
                self.pan = Some(pan);
                return Ok(false);
            }
            pan.moving = true;
            if matches!(pan.what, Panned::Scroll { .. }) && self.scroll_axes_differ(pan.from) {
                pan.lock = Some(if dx.abs() > dy.abs() {
                    PanAxis::Horizontal
                } else {
                    PanAxis::Vertical
                });
            }
            self.late_down = None;
            self.late_focus = None;
            if let Panned::Value { anchor, .. } = &mut pan.what {
                *anchor = Some(point);
            }
            // What was pressed is let go: a pan clicks nothing and holds nothing.
            self.runtime.release_held(true);
            self.tracker.pointer_leave();
            self.sync_pointer();
        }
        let now = self.runtime.clock().now_ms();
        pan.velocity.push(now, f64::from(point.x), f64::from(point.y));
        let (mut dx, mut dy) = (pan.last.x - point.x, pan.last.y - point.y);
        match pan.lock {
            Some(PanAxis::Horizontal) => dy = 0.0,
            Some(PanAxis::Vertical) => dx = 0.0,
            None => {}
        }
        pan.last = point;
        self.pointer = Some(point);
        let from = pan.from;
        let moved = match &mut pan.what {
            Panned::Scroll { any, moved } => {
                let (elastic, left) = match self.elastic_drag(from, (dx, dy)) {
                    Ok(found) => found,
                    Err(error) => {
                        self.pan = Some(pan);
                        return Err(error);
                    }
                };
                let scrolled = if left == (0.0, 0.0) {
                    Ok(elastic)
                } else {
                    self.scroll_chain(from, left, !*any).map(|chained| chained.or(elastic))
                };
                if let Ok(Some(key)) = &scrolled {
                    *moved = Some(key.clone());
                }
                self.pan = Some(pan);
                scrolled.map(drop)
            }
            Panned::Value {
                key,
                value,
                start,
                anchor,
            } => {
                let at = value_at(value, *start, anchor.unwrap_or(from), point);
                let key = key.clone();
                self.pan = Some(pan);
                self.slide(&key, at, false)
            }
        };
        moved.map(|()| true)
    }

    /// The button went up: true when the press was a pan, which ends here without a click and may glide on.
    pub(crate) fn pan_end(&mut self) -> Result<bool, HarnessError> {
        let Some(pan) = self.pan.take().filter(|pan| pan.moving) else {
            return Ok(false);
        };
        let now = self.runtime.clock().now_ms();
        let (vx, vy) = pan.velocity.at(now);
        match &pan.what {
            Panned::Scroll { moved: Some(key), .. } | Panned::Value { key, .. } => self.calm_until(&key.clone(), now),
            Panned::Scroll { moved: None, .. } => {}
        }
        let sprung = self.let_go_of_overshoot();
        match pan.what {
            Panned::Scroll { moved: Some(key), .. } if !sprung => self.glide_scroll(key, (vx, vy), now),
            Panned::Scroll { .. } => {}
            Panned::Value {
                key,
                value,
                start,
                anchor,
            } => {
                let at = value_at(&value, start, anchor.unwrap_or(pan.from), pan.last);
                let length = f64::from(value.unit.abs());
                let fastest = value.max_speed.map_or(MAX_SPEED, f64::from);
                let speed = (f64::from(along(value.axis, vx as f32, vy as f32)) * f64::from(value.unit.signum()))
                    .clamp(-fastest, fastest);
                let bounds = (value.min * length, value.max * length);
                let grid = value.whole.then_some(length);
                let end = at.clamp(value.min, value.max.max(value.min));
                let past_an_end = at < value.min || at > value.max;
                let travel = if value.elastic && past_an_end {
                    let spring = Spring::new((at - end) * length, 0.0, now);
                    Some(Travel::Back {
                        rest: end * length,
                        spring,
                    })
                } else if speed.abs() >= MIN_SPEED && !past_an_end {
                    Glide::fling(at * length, speed, DECELERATION, bounds, grid, now).map(Travel::Glide)
                } else {
                    Glide::settle(at * length, bounds, grid, now).map(Travel::Glide)
                };
                match travel {
                    Some(travel) => {
                        self.flight = Some(Flight {
                            key,
                            last_ms: now,
                            motion: Motion::Value { travel, value },
                        });
                    }
                    None => self.slide(&key, at, true)?,
                }
            }
        }
        Ok(true)
    }

    fn glide_scroll(&mut self, key: NodeKey, (vx, vy): (f64, f64), now: u64) {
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
        let current = self.runtime.ui().scroll.get(&key).copied().unwrap_or_default();
        let speed = vx.hypot(vy);
        // The content moves against the pointer's offset: a finger going up scrolls down.
        let axis = |position: f64, velocity: f64, max: f64| {
            if max <= 0.0 {
                return None;
            }
            if let Rest::Pages(page) = rest {
                let fast = if speed >= MIN_SPEED { -velocity } else { 0.0 };
                return Glide::page(position, fast, page, (0.0, max), now);
            }
            if speed >= MIN_SPEED {
                let deceleration = DECELERATION * velocity.abs() / speed;
                let flung = if elastic {
                    Glide::fling_through(position, -velocity, deceleration, (0.0, max), now)
                } else {
                    Glide::fling(position, -velocity, deceleration, (0.0, max), grid, now)
                };
                flung.or_else(|| Glide::settle(position, (0.0, max), grid, now))
            } else {
                Glide::settle(position, (0.0, max), grid, now)
            }
        };
        let (x, y) = (axis(current.x, vx, max.0), axis(current.y, vy, max.1));
        if x.is_some() || y.is_some() {
            self.flight = Some(Flight {
                key,
                last_ms: now,
                motion: Motion::Scroll { x, y },
            });
        }
    }

    /// Presses at `from`, moves to `to` in steps of a frame over `ms` milliseconds of the application's clock and
    /// releases there without resting: a flick, which glides on at the speed of its end. What moves follows the rules
    /// of any drag (`Element::drag_scrolls`, `Element::on_slide`, `Harness::drag_scrolls`).
    pub fn flick(&mut self, from: impl Into<Selector>, to: impl Into<Selector>, ms: u64) -> Result<(), HarnessError> {
        let start = self.finger_down(from)?;
        let to = to.into();
        let aim = self.aim(to.clone())?;
        let end = self
            .point_of(&aim)?
            .ok_or_else(|| HarnessError::NoSuchNode(to.to_string()))?;
        let steps = (ms / FRAME_MS).max(1);
        for step in 1..=steps {
            let elapsed = ms * step / steps - ms * (step - 1) / steps;
            self.advance(elapsed);
            let part = step as f32 / steps as f32;
            self.drag_to(start.x + (end.x - start.x) * part, start.y + (end.y - start.y) * part)?;
        }
        self.release((end.x, end.y))?;
        Ok(())
    }
}
