//! Events of the window as input of the session.

use winit::{
    event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    keyboard::{Key as WinitKey, NamedKey},
};
use zelazo_app::{App, Key, PointerButton};

use super::Handler;
use crate::keyboard::Stroke;

impl<A: App> Handler<A> {
    pub(super) fn input(&mut self, event: WindowEvent) {
        let told = matches!(event, WindowEvent::Ime(_));
        self.apply(event);
        if told {
            self.ime_composing = self.composing();
        } else {
            self.follow_composition();
        }
    }

    /// Tells the input method when its composition ended without it.
    pub(super) fn follow_composition(&mut self) {
        let composing = self.composing();
        if std::mem::replace(&mut self.ime_composing, composing) && !composing {
            self.reset_ime();
        }
    }

    pub(super) fn composing(&self) -> bool {
        self.session.harness().runtime().ui().composition.is_some()
    }

    /// A composition the framework ended (a press, Tab or a lost window finished it) is still held by the input method,
    /// which would go on composing it: switching the input method off forgets it, and the next frame switches it on again.
    fn reset_ime(&mut self) {
        if let (Some(gfx), Some(_)) = (&self.gfx, self.ime.take()) {
            // Android has its own connection to the keyboard (`soft_text`), and this would hide it.
            if !cfg!(target_os = "android") {
                gfx.window.set_ime_allowed(false);
            }
            #[cfg(target_family = "wasm")]
            if let Some(input) = &self.web_input {
                input.forget_composition();
            }
        }
    }

    fn apply(&mut self, event: WindowEvent) {
        let now = self.now_ms();
        match event {
            WindowEvent::KeyboardInput {
                event, is_synthetic, ..
            } if self.keyboard.is_of_another_window(
                event.physical_key,
                event.state == ElementState::Pressed,
                is_synthetic,
            ) => {}
            WindowEvent::CursorMoved { position, .. } => {
                self.session.pointer_moved(position.x as f32, position.y as f32);
            }
            WindowEvent::CursorLeft { .. } => self.session.pointer_left(),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let pressed = state == ElementState::Pressed;
                if self.keyboard.left_is_secondary(pressed, self.session.modifiers()) {
                    self.session.other_button(PointerButton::Secondary, pressed);
                } else {
                    self.session.button(pressed, now);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } => self
                .session
                .other_button(PointerButton::Secondary, state == ElementState::Pressed),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Middle,
                ..
            } => self
                .session
                .other_button(PointerButton::Middle, state == ElementState::Pressed),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Back,
                ..
            } => self.session.nav_click(PointerButton::Back),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Forward,
                ..
            } => self.session.nav_click(PointerButton::Forward),
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let scale = self.session.harness().scale_factor();
                let turn = Turn::of(delta, phase, self.options.wheel_step.units(), scale);
                let (dx, dy) = turn.by;
                if turn.fingers {
                    self.session.touchpad_scrolled(dx, dy);
                } else {
                    self.session.wheel(dx, dy);
                }
                if turn.lifted {
                    self.session.touchpad_lifted();
                }
            }
            WindowEvent::PinchGesture { delta, .. } if delta.is_finite() => self.session.touchpad_pinch(delta as f32),
            WindowEvent::RotationGesture { delta, .. } if delta.is_finite() => self.session.touchpad_rotation(delta),
            WindowEvent::Touch(touch) => {
                let at = (touch.location.x as f32, touch.location.y as f32);
                self.session.touch(touch.id, touch.phase.into(), at, now);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.session.set_modifiers(self.keyboard.modifiers(modifiers.state()));
            }
            WindowEvent::Ime(Ime::Preedit(text, cursor)) => {
                self.session.ime_preedit(&text, cursor);
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.session.ime_commit(&text),
            // Wayland tells this, not the end of the composition, when the window loses the keyboard.
            WindowEvent::Ime(Ime::Disabled) => self.session.ime_finish(),
            WindowEvent::HoveredFile(path) => self.session.file_hovered(path),
            WindowEvent::DroppedFile(path) => self.session.file_dropped(path),
            WindowEvent::HoveredFileCancelled => self.session.files_cancelled(),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && event.logical_key == WinitKey::Named(NamedKey::F12) =>
            {
                let shown = self.session.debug_overlay();
                self.stale |= self.session.set_debug_overlay(!shown);
            }
            WindowEvent::KeyboardInput { event, .. } => self.key_stroke(&event),
            _ => {}
        }
    }

    /// Whether the event is Alt let go after it was pressed with nothing else in between. X11 and Windows let go of the
    /// keys themselves (`is_synthetic`) when the window loses the keyboard, and a window manager moves a window with Alt
    /// and a button without telling of the press.
    pub(super) fn ends_lone_alt(&mut self, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let pressed = event.state == ElementState::Pressed;
                let held = self.session.modifiers();
                return self.keyboard.taps_alt(&event.logical_key, pressed, event.repeat, held);
            }
            WindowEvent::KeyboardInput { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::PinchGesture { .. }
            | WindowEvent::RotationGesture { .. }
            | WindowEvent::Touch(_)
            | WindowEvent::Ime(Ime::Commit(_))
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::Focused(_)
            | WindowEvent::Moved(_)
            | WindowEvent::Resized(_) => self.keyboard.alt_is_used(),
            _ => {}
        }
        false
    }

    fn key_stroke(&mut self, event: &KeyEvent) {
        if event.state == ElementState::Released {
            for key in self.keyboard.released(event.physical_key) {
                self.session.key_up(key);
            }
            return;
        }
        #[cfg(target_os = "macos")]
        let bare =
            Some(winit::platform::modifier_supplement::KeyEventExtModifierSupplement::key_without_modifiers(event));
        #[cfg(not(target_os = "macos"))]
        let bare = None;
        let stroke = Stroke {
            logical: &event.logical_key,
            physical: event.physical_key,
            text: event.text.as_deref(),
            bare: bare.as_ref(),
        };
        let typing = self.session.harness().wants_ime();
        let (keys, modifiers) = self.keyboard.pressed(stroke, self.session.modifiers(), typing);
        for key in keys {
            let zoom = zoom_of(key).filter(|_| modifiers.ctrl && !modifiers.alt && !self.options.no_zoom_keys);
            let Some(zoom) = zoom else {
                self.session.key_with(key, modifiers);
                continue;
            };
            self.stale |= match zoom {
                Zoom::In => self.session.zoom_step(true),
                Zoom::Out => self.session.zoom_step(false),
                Zoom::Reset => self.session.set_zoom(1.0),
            };
        }
    }
}

/// The fingers on a touchpad send their movement and then that they left, and nothing makes the content glide on.
const NO_MOMENTUM: bool = cfg!(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
));

/// What a wheel event says.
#[derive(Debug, PartialEq)]
struct Turn {
    /// Units of layout the content moves by.
    by: (f32, f32),
    /// Fingers on a touchpad moved it, and no momentum follows from the system.
    fingers: bool,
    /// They left the touchpad.
    lifted: bool,
}

impl Turn {
    fn of(delta: MouseScrollDelta, phase: TouchPhase, step: f32, scale: f32) -> Self {
        match delta {
            // X11 counts a touchpad in parts of a notch and ends with a movement of nothing, which no wheel sends.
            MouseScrollDelta::LineDelta(x, y) => Self {
                by: (-x * step, -y * step),
                fingers: NO_MOMENTUM && (x.fract() != 0.0 || y.fract() != 0.0),
                lifted: NO_MOMENTUM && x == 0.0 && y == 0.0,
            },
            MouseScrollDelta::PixelDelta(by) => Self {
                by: (-by.x as f32 / scale, -by.y as f32 / scale),
                fingers: NO_MOMENTUM && (by.x != 0.0 || by.y != 0.0),
                lifted: NO_MOMENTUM && phase == TouchPhase::Ended,
            },
        }
    }
}

enum Zoom {
    In,
    Out,
    Reset,
}

/// What a key does to the zoom with Ctrl held: + (or = beside it, unshifted) larger, - smaller, 0 back to 1.
fn zoom_of(key: Key) -> Option<Zoom> {
    match key {
        Key::Char('+' | '=') => Some(Zoom::In),
        Key::Char('-') => Some(Zoom::Out),
        Key::Char('0') => Some(Zoom::Reset),
        _ => None,
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use winit::dpi::PhysicalPosition;

    use super::*;

    fn turn(delta: MouseScrollDelta, phase: TouchPhase) -> ((f32, f32), bool, bool) {
        let turn = Turn::of(delta, phase, 40.0, 2.0);
        (turn.by, turn.fingers, turn.lifted)
    }

    #[test]
    fn fingers_on_a_touchpad_are_told_from_a_wheel_and_heard_to_leave() {
        let pixels = |x, y| MouseScrollDelta::PixelDelta(PhysicalPosition::new(x, y));
        let lines = MouseScrollDelta::LineDelta;
        let moved = TouchPhase::Moved;
        assert_eq!(turn(lines(0.0, -2.0), moved), ((0.0, 80.0), false, false));
        assert_eq!(turn(lines(0.0, -0.25), moved), ((0.0, 10.0), true, false));
        assert_eq!(turn(lines(0.0, 0.0), moved), ((0.0, 0.0), false, true));
        assert_eq!(turn(pixels(0.0, -30.0), moved), ((0.0, 15.0), true, false));
        assert_eq!(turn(pixels(0.0, 0.0), TouchPhase::Ended), ((0.0, 0.0), false, true));
    }
}
