use std::{
    fs::OpenOptions,
    os::{fd::OwnedFd, unix::fs::OpenOptionsExt},
    path::Path,
};

use input::{
    Event, Libinput, LibinputInterface,
    event::{
        keyboard::{KeyState, KeyboardEvent, KeyboardEventTrait},
        pointer::{Axis, ButtonState, PointerEvent, PointerScrollEvent},
        touch::{TouchEvent, TouchEventPosition, TouchEventSlot},
    },
};
use zelazo_app::{App, Modifiers, PointerButton};
use zelazo_shell::{Finger, Session};

use crate::{error::KmsError, keymap, rotation::Rotation};

const INPUT_DIRECTORY: &str = "/dev/input";
const EVENT_PREFIX: &str = "event";
const BUTTON_LEFT: u32 = 0x110;
const BUTTON_RIGHT: u32 = 0x111;
const BUTTON_MIDDLE: u32 = 0x112;
const BUTTON_SIDE: u32 = 0x113;
const BUTTON_EXTRA: u32 = 0x114;
/// Pixels one notch of a mouse wheel scrolls, as a desktop does.
const WHEEL_NOTCH_PIXELS: f32 = 48.0;
const WHEEL_NOTCH_DEGREES: f64 = 15.0;

struct Opener;

impl LibinputInterface for Opener {
    fn open_restricted(&mut self, path: &Path, flags: i32) -> Result<OwnedFd, i32> {
        OpenOptions::new()
            .custom_flags(flags)
            .read(true)
            .write(flags & libc::O_ACCMODE != libc::O_RDONLY)
            .open(path)
            .map(OwnedFd::from)
            .map_err(|error| error.raw_os_error().unwrap_or(libc::EIO))
    }

    fn close_restricted(&mut self, fd: OwnedFd) {
        drop(fd);
    }
}

/// Every `/dev/input/event*` device through libinput, applied to a session as touch, pointer and key input.
pub struct Inputs {
    libinput: Libinput,
    /// The panel's own size: libinput's absolute positions are on it, before the rotation.
    panel: (u32, u32),
    rotation: Rotation,
    /// The application's size: where the pointer lives.
    screen: (u32, u32),
    pointer: (f32, f32),
    modifiers: Modifiers,
}

impl Inputs {
    pub fn open(panel: (u32, u32), rotation: Rotation) -> Result<Self, KmsError> {
        let screen = rotation.app_size(panel);
        let mut libinput = Libinput::new_from_path(Opener);
        let mut opened = 0;
        let entries = std::fs::read_dir(INPUT_DIRECTORY).map_err(|_| KmsError::NoInput)?;
        for entry in entries.flatten() {
            let path = entry.path();
            let is_event = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(EVENT_PREFIX));
            if is_event
                && path
                    .to_str()
                    .is_some_and(|path| libinput.path_add_device(path).is_some())
            {
                opened += 1;
            }
        }
        if opened == 0 {
            return Err(KmsError::NoInput);
        }
        log::info!("{opened} input devices");
        Ok(Self {
            libinput,
            panel,
            rotation,
            screen,
            pointer: (screen.0 as f32 / 2.0, screen.1 as f32 / 2.0),
            modifiers: Modifiers::NONE,
        })
    }

    pub fn fd(&self) -> std::os::fd::RawFd {
        std::os::fd::AsRawFd::as_raw_fd(&self.libinput)
    }

    /// Reads what the devices produced and gives it to the session; true when anything arrived.
    pub fn apply<A: App>(&mut self, session: &mut Session<A>, now_ms: u64) -> std::io::Result<bool> {
        self.libinput.dispatch()?;
        let mut any = false;
        while let Some(event) = self.libinput.next() {
            any = true;
            match event {
                Event::Touch(touch) => self.touch(session, &touch, now_ms),
                Event::Pointer(pointer) => self.pointer(session, pointer, now_ms),
                Event::Keyboard(KeyboardEvent::Key(key)) => {
                    self.key(session, key.key(), key.key_state() == KeyState::Pressed);
                }
                _ => {}
            }
        }
        Ok(any)
    }

    /// An absolute position on the panel as the application sees it.
    fn on_app(&self, x: f64, y: f64) -> (f32, f32) {
        let panel = (self.panel.0 as f32, self.panel.1 as f32);
        self.rotation.to_app(panel, x as f32, y as f32)
    }

    fn touch<A: App>(&self, session: &mut Session<A>, event: &TouchEvent, now_ms: u64) {
        let (width, height) = self.panel;
        let (finger, slot, at) = match event {
            TouchEvent::Down(down) => (
                Finger::Down,
                down.slot(),
                Some((down.x_transformed(width), down.y_transformed(height))),
            ),
            TouchEvent::Motion(motion) => (
                Finger::Moved,
                motion.slot(),
                Some((motion.x_transformed(width), motion.y_transformed(height))),
            ),
            TouchEvent::Up(up) => (Finger::Up, up.slot(), None),
            TouchEvent::Cancel(cancel) => (Finger::Cancelled, cancel.slot(), None),
            TouchEvent::Frame(_) | _ => return,
        };
        let id = u64::from(slot.unwrap_or(0));
        let at = at.map_or(self.pointer, |(x, y)| self.on_app(x, y));
        session.touch(id, finger, at, now_ms);
    }

    fn pointer<A: App>(&mut self, session: &mut Session<A>, event: PointerEvent, now_ms: u64) {
        let (width, height) = (self.screen.0 as f32, self.screen.1 as f32);
        match event {
            PointerEvent::Motion(motion) => {
                let (dx, dy) = self.rotation.delta_to_app(motion.dx() as f32, motion.dy() as f32);
                self.pointer.0 = (self.pointer.0 + dx).clamp(0.0, width - 1.0);
                self.pointer.1 = (self.pointer.1 + dy).clamp(0.0, height - 1.0);
                session.pointer_moved(self.pointer.0, self.pointer.1);
            }
            PointerEvent::MotionAbsolute(motion) => {
                self.pointer = self.on_app(
                    motion.absolute_x_transformed(self.panel.0),
                    motion.absolute_y_transformed(self.panel.1),
                );
                session.pointer_moved(self.pointer.0, self.pointer.1);
            }
            PointerEvent::Button(button) => {
                let down = button.button_state() == ButtonState::Pressed;
                match button.button() {
                    BUTTON_LEFT => session.button(down, now_ms),
                    BUTTON_RIGHT => session.other_button(PointerButton::Secondary, down),
                    BUTTON_MIDDLE => session.other_button(PointerButton::Middle, down),
                    BUTTON_SIDE if down => session.nav_click(PointerButton::Back),
                    BUTTON_EXTRA if down => session.nav_click(PointerButton::Forward),
                    _ => {}
                }
            }
            PointerEvent::ScrollWheel(wheel) => {
                let notches = |axis| (wheel.scroll_value(axis) / WHEEL_NOTCH_DEGREES) as f32 * WHEEL_NOTCH_PIXELS;
                session.wheel(-notches(Axis::Horizontal), -notches(Axis::Vertical));
            }
            PointerEvent::ScrollFinger(scroll) => {
                session.wheel(
                    -scroll.scroll_value(Axis::Horizontal) as f32,
                    -scroll.scroll_value(Axis::Vertical) as f32,
                );
            }
            PointerEvent::ScrollContinuous(scroll) => {
                session.wheel(
                    -scroll.scroll_value(Axis::Horizontal) as f32,
                    -scroll.scroll_value(Axis::Vertical) as f32,
                );
            }
            _ => {}
        }
    }

    fn key<A: App>(&mut self, session: &mut Session<A>, code: u32, down: bool) {
        if let Some(modifiers) = keymap::modifier_change(code, down, self.modifiers) {
            self.modifiers = modifiers;
            session.set_modifiers(modifiers);
            return;
        }
        if let Some(key) = keymap::translate(code, self.modifiers) {
            if down {
                session.key(key);
            } else {
                session.key_up(key);
            }
        }
    }
}
