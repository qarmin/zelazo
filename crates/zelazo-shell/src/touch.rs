//! A touch screen as a pointer: the first finger down is the main button. A second finger over a node that listens for
//! pinches (`Element::on_pinch`) takes the press away and the two zoom; otherwise the others are ignored until it lifts.

use zelazo_app::App;

use crate::session::Session;

/// What a finger did, as the window system tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finger {
    Down,
    Moved,
    Up,
    /// The system took the touch away (a gesture of its own): nothing is pressed any more and nothing was clicked.
    Cancelled,
}

impl From<winit::event::TouchPhase> for Finger {
    fn from(phase: winit::event::TouchPhase) -> Self {
        match phase {
            winit::event::TouchPhase::Started => Self::Down,
            winit::event::TouchPhase::Moved => Self::Moved,
            winit::event::TouchPhase::Ended => Self::Up,
            winit::event::TouchPhase::Cancelled => Self::Cancelled,
        }
    }
}

/// Which finger is the pointer, or which two zoom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Fingers {
    first: Option<(u64, (f32, f32))>,
    /// Whether drags scrolled before the finger came down: a finger always pans, a mouse only when the application
    /// says so.
    drags_scrolled: bool,
    pinch: Option<[(u64, (f32, f32)); 2]>,
    /// A zoom not applied yet: where it was, by how much as a power of two so steps add up exactly, and the turn in
    /// radians.
    pending: Option<Pending>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pending {
    at: (f32, f32),
    doublings: f32,
    rotation: f32,
}

/// A gesture step not applied yet: the point, the zoom factor and the turn in radians.
pub(crate) struct PinchStep {
    pub at: (f32, f32),
    pub scale: f32,
    pub rotation: f32,
}

impl Fingers {
    pub(crate) fn take_pinch(&mut self) -> Option<PinchStep> {
        self.pending.take().map(|pending| PinchStep {
            at: pending.at,
            scale: pending.doublings.exp2(),
            rotation: pending.rotation,
        })
    }

    /// A finger is down and stands for the main button.
    pub(crate) fn is_pressing(&self) -> bool {
        self.first.is_some()
    }

    pub(crate) fn pinch_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Adds a step of a gesture at a point of the window (layout units).
    fn add_pinch(&mut self, at: (f32, f32), doublings: f32, rotation: f32) {
        let before = self.pending.unwrap_or(Pending {
            at,
            doublings: 0.0,
            rotation: 0.0,
        });
        self.pending = Some(Pending {
            at,
            doublings: before.doublings + doublings,
            rotation: before.rotation + rotation,
        });
    }
}

fn middle([(_, a), (_, b)]: [(u64, (f32, f32)); 2]) -> (f32, f32) {
    (f32::midpoint(a.0, b.0), f32::midpoint(a.1, b.1))
}

fn spread([(_, a), (_, b)]: [(u64, (f32, f32)); 2]) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The angle of the line from the first finger to the second, clockwise on the screen (y grows downwards).
fn angle([(_, a), (_, b)]: [(u64, (f32, f32)); 2]) -> f32 {
    (b.1 - a.1).atan2(b.0 - a.0)
}

/// The turn from one angle to another by the shorter way, in (-pi, pi].
fn turned(from: f32, to: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let delta = (to - from).rem_euclid(tau);
    if delta > std::f32::consts::PI {
        delta - tau
    } else {
        delta
    }
}

/// Units of wheel movement with Ctrl that zoom by two.
const WHEEL_DOUBLES: f32 = 400.0;

/// Fingers closer than this tell no zoom: a step between them would be mostly noise.
const CLOSEST: f32 = 8.0;

impl<A: App> Session<A> {
    fn lift_finger(&mut self) {
        let before = self.fingers.drags_scrolled;
        self.harness_mut().set_drag_scrolls(before);
    }

    /// A second finger landed: over a node that listens for pinches the two zoom from now on, and the first one's
    /// press is taken away.
    fn second_finger(&mut self, first: (u64, (f32, f32)), second: (u64, (f32, f32))) {
        let scale = self.harness().scale_factor();
        let fingers = [first, second].map(|(id, (x, y))| (id, (x / scale, y / scale)));
        let (x, y) = middle(fingers);
        if !self.harness_mut().pinches_at(x, y) {
            return;
        }
        self.fingers.first = None;
        self.fingers.pinch = Some(fingers);
        self.cancel_press();
    }

    fn pinch_finger_moved(&mut self, mut fingers: [(u64, (f32, f32)); 2], id: u64, (x, y): (f32, f32)) {
        let scale = self.harness().scale_factor();
        let (before, before_angle) = (spread(fingers), angle(fingers));
        for finger in &mut fingers {
            if finger.0 == id {
                finger.1 = (x / scale, y / scale);
            }
        }
        self.fingers.pinch = Some(fingers);
        let after = spread(fingers);
        if before >= CLOSEST && after >= CLOSEST {
            let rotation = turned(before_angle, angle(fingers));
            self.fingers
                .add_pinch(middle(fingers), (after / before).log2(), rotation);
        }
    }

    /// Finger `id` at this physical pixel of the window. A finger leaves no pointer behind when it lifts, so nothing
    /// stays hovered.
    pub fn touch(&mut self, id: u64, finger: Finger, at: (f32, f32), at_ms: u64) {
        self.handle_touch(id, finger, at, at_ms);
        if self.trace_input {
            self.trace_touch(id, finger, at, at_ms);
        }
    }

    #[expect(
        clippy::print_stderr,
        reason = "an input trace is asked for explicitly and goes to the terminal or logcat, whatever the logger"
    )]
    fn trace_touch(&self, id: u64, finger: Finger, (x, y): (f32, f32), at_ms: u64) {
        let (hover, pressed, scroll) = {
            let ui = self.harness().runtime().ui();
            let scroll: Vec<String> = ui
                .scroll
                .iter()
                .filter(|(_, offset)| offset.x != 0.0 || offset.y != 0.0)
                .map(|(key, offset)| format!("{key}=({:.1},{:.1})", offset.x, offset.y))
                .collect();
            (ui.hover.clone(), ui.pressed.clone(), scroll)
        };
        let late = self.harness().late_down_pending();
        eprintln!(
            "[input] t={at_ms} finger {id} {finger:?} at ({x:.0},{y:.0}) hover={hover:?} pressed={pressed:?} late_down={late} scroll=[{}]",
            scroll.join(" ")
        );
    }

    fn handle_touch(&mut self, id: u64, finger: Finger, (x, y): (f32, f32), at_ms: u64) {
        if let Some(fingers) = self
            .fingers
            .pinch
            .filter(|fingers| fingers.iter().any(|(held, _)| *held == id))
        {
            match finger {
                Finger::Down | Finger::Moved => self.pinch_finger_moved(fingers, id, (x, y)),
                // The finger left on the screen points at nothing until it lifts too.
                Finger::Up | Finger::Cancelled => {
                    self.fingers.pinch = None;
                    self.harness_mut();
                }
            }
            return;
        }
        match (finger, self.fingers.first) {
            (Finger::Down, None) => {
                self.fingers.first = Some((id, (x, y)));
                self.fingers.drags_scrolled = self.harness().drag_scrolls_now();
                self.harness_mut().set_drag_scrolls(true);
                self.pointer_moved(x, y);
                self.button(true, at_ms);
            }
            (Finger::Down, Some(first)) if first.0 != id && self.fingers.pinch.is_none() => {
                self.second_finger(first, (id, (x, y)));
            }
            (Finger::Moved, Some((first, _))) if first == id => {
                self.fingers.first = Some((id, (x, y)));
                self.pointer_moved(x, y);
            }
            (Finger::Up, Some((first, _))) if first == id => {
                self.pointer_moved(x, y);
                self.button(false, at_ms);
                self.fingers.first = None;
                self.pointer_left();
                self.lift_finger();
            }
            (Finger::Cancelled, Some((first, _))) if first == id => {
                self.fingers.first = None;
                self.cancel_press();
            }
            _ => {}
        }
    }

    /// The wheel turned with Ctrl over a node that listens for pinches zooms it around the pointer (layout units)
    /// instead of scrolling; true when it did.
    pub(crate) fn zoom_by_wheel(&mut self, at: (f32, f32), dy: f32) -> bool {
        if !self.pinches_at(at) {
            return false;
        }
        self.fingers.add_pinch(at, -dy / WHEEL_DOUBLES, 0.0);
        true
    }

    /// A touchpad pinch (`delta` above 0 spreads) zooms the node under the pointer that listens for pinches.
    pub fn touchpad_pinch(&mut self, delta: f32) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        if self.pinches_at((x, y)) {
            self.fingers.add_pinch((x, y), (1.0 + delta).max(0.1).log2(), 0.0);
        }
    }

    /// A touchpad rotation (`degrees` above 0 turns clockwise) turns the node under the pointer that listens for
    /// pinches.
    pub fn touchpad_rotation(&mut self, degrees: f32) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        if self.pinches_at((x, y)) {
            self.fingers.add_pinch((x, y), 0.0, degrees.to_radians());
        }
    }

    /// A zoom already waiting there was heard by a node that listens for pinches; asking the harness would apply it
    /// first, and the steps of one frame would not add up.
    fn pinches_at(&mut self, at: (f32, f32)) -> bool {
        self.fingers.pending.is_some_and(|pending| pending.at == at) || self.harness_mut().pinches_at(at.0, at.1)
    }

    /// The press of the first finger is taken away: nothing is clicked and a pan stops where it is.
    fn cancel_press(&mut self) {
        // Where the finger moved before is still applied.
        self.harness_mut();
        self.lift_button();
        self.clicks.cancel();
        self.harness_mut().cancel_press();
        self.pointer_left();
        self.lift_finger();
    }
}
