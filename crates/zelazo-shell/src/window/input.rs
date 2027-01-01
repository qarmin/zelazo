//! Events of the window as input of the session.

use winit::{
    event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent},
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

    fn key_stroke(&mut self, event: &KeyEvent) {
        let pressed = event.state == ElementState::Pressed;
        #[cfg(target_os = "macos")]
        let bare =
            Some(winit::platform::modifier_supplement::KeyEventExtModifierSupplement::key_without_modifiers(event));
        #[cfg(not(target_os = "macos"))]
        let bare = None;
        let stroke = Stroke {
            logical: &event.logical_key,
            physical: event.physical_key,
            text: event.text.as_deref().filter(|_| pressed),
            bare: bare.as_ref(),
        };
        let typing = self.session.harness().wants_ime();
        let (keys, modifiers) = self.keyboard.read(stroke, self.session.modifiers(), typing);
        for key in keys {
            let zoom = zoom_of(key).filter(|_| modifiers.ctrl && !modifiers.alt && !self.options.no_zoom_keys);
            match (pressed, zoom) {
                (true, Some(zoom)) => {
                    self.stale |= match zoom {
                        Zoom::In => self.session.zoom_step(true),
                        Zoom::Out => self.session.zoom_step(false),
                        Zoom::Reset => self.session.set_zoom(1.0),
                    }
                }
                (true, None) => self.session.key_with(key, modifiers),
                (false, _) => self.session.key_up(key),
            }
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
