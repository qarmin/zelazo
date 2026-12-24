//! Events of the window as input of the session.

use winit::{
    event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{Key as WinitKey, NamedKey},
};
use zelazo_app::{App, Modifiers, PointerButton};

use super::Handler;
use crate::keys;

impl<A: App> Handler<A> {
    pub(super) fn input(&mut self, event: WindowEvent) {
        let composing = self.composing() && !matches!(event, WindowEvent::Ime(_));
        self.apply(event);
        if composing && !self.composing() {
            self.reset_ime();
        }
    }

    fn composing(&self) -> bool {
        self.session.harness().runtime().ui().composition.is_some()
    }

    /// A composition the framework ended (a press committed it) is still held by the input method, which would go on
    /// composing it: switching the input method off forgets it, and the next frame switches it on again.
    fn reset_ime(&mut self) {
        if let (Some(gfx), Some(_)) = (&self.gfx, self.ime.take()) {
            gfx.window.set_ime_allowed(false);
        }
    }

    fn apply(&mut self, event: WindowEvent) {
        let now = self.now_ms();
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.session.pointer_moved(position.x as f32, position.y as f32);
            }
            WindowEvent::CursorLeft { .. } => self.session.pointer_left(),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.session.button(state == ElementState::Pressed, now),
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
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        let step = self.options.wheel_step.units();
                        (-x * step, -y * step)
                    }
                    MouseScrollDelta::PixelDelta(by) => {
                        let scale = self.session.harness().scale_factor();
                        (-by.x as f32 / scale, -by.y as f32 / scale)
                    }
                };
                self.session.wheel(dx, dy);
            }
            WindowEvent::PinchGesture { delta, .. } if delta.is_finite() => self.session.touchpad_pinch(delta as f32),
            WindowEvent::RotationGesture { delta, .. } if delta.is_finite() => self.session.touchpad_rotation(delta),
            WindowEvent::Touch(touch) => {
                let at = (touch.location.x as f32, touch.location.y as f32);
                self.session.touch(touch.id, touch.phase.into(), at, now);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                self.session.set_modifiers(Modifiers {
                    shift: state.shift_key(),
                    ctrl: state.control_key(),
                    alt: state.alt_key(),
                    meta: state.super_key(),
                });
            }
            WindowEvent::Ime(Ime::Preedit(text, cursor)) => {
                self.session.ime_preedit(&text, cursor);
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.session.ime_commit(&text),
            WindowEvent::Ime(Ime::Disabled) => self.session.ime_preedit("", None),
            WindowEvent::HoveredFile(path) => self.session.file_hovered(path),
            WindowEvent::DroppedFile(path) => self.session.file_dropped(path),
            WindowEvent::HoveredFileCancelled => self.session.files_cancelled(),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && event.logical_key == WinitKey::Named(NamedKey::F12) =>
            {
                let shown = self.session.debug_overlay();
                self.stale |= self.session.set_debug_overlay(!shown);
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed
                    && self.session.modifiers().ctrl
                    && !self.options.no_zoom_keys
                    && zoom_of(&event.logical_key).is_some() =>
            {
                self.stale |= match zoom_of(&event.logical_key) {
                    Some(Zoom::In) => self.session.zoom_step(true),
                    Some(Zoom::Out) => self.session.zoom_step(false),
                    Some(Zoom::Reset) => self.session.set_zoom(1.0),
                    None => false,
                };
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let chord = keys::is_chord(self.session.modifiers());
                for key in keys::translate(&event.logical_key, event.text.as_deref(), chord) {
                    self.session.key(key);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let chord = keys::is_chord(self.session.modifiers());
                for key in keys::translate(&event.logical_key, None, chord) {
                    self.session.key_up(key);
                }
            }
            _ => {}
        }
    }
}

enum Zoom {
    In,
    Out,
    Reset,
}

/// What a key does to the zoom with Ctrl held: + (or = beside it, unshifted) larger, - smaller, 0 back to 1.
fn zoom_of(key: &WinitKey) -> Option<Zoom> {
    match key {
        WinitKey::Character(text) => match text.as_str() {
            "+" | "=" => Some(Zoom::In),
            "-" => Some(Zoom::Out),
            "0" => Some(Zoom::Reset),
            _ => None,
        },
        _ => None,
    }
}
