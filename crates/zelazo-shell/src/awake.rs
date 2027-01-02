//! Keeps the screen on while an application asks for it (`App::keep_awake`) and can be seen. Each system has its own way,
//! and all of them end with the process, so a crash leaves no computer awake.

use winit::{
    event_loop::ActiveEventLoop,
    window::{Window, WindowId},
};

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(all(feature = "system-preferences", target_os = "linux"))]
mod portal;
#[cfg(all(target_os = "linux", feature = "wayland"))]
mod wayland;
#[cfg(target_family = "wasm")]
mod web;
#[cfg(windows)]
mod win32;
#[cfg(all(
    unix,
    feature = "x11",
    not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
))]
mod x11;

/// What keeps the screen on, until it is dropped.
trait Hold {}

type Held = Box<dyn Hold>;

#[derive(Default)]
pub(crate) struct Awake {
    /// The update after which the application was last asked, and its answer.
    asked: Option<(u64, bool)>,
    /// The window the screen is kept on for, and what keeps it on.
    held: Option<(WindowId, Vec<Held>)>,
}

impl Awake {
    /// The application's wish as of `updates`; `ask` runs once per update.
    pub(crate) fn wanted(&mut self, updates: u64, ask: impl FnOnce() -> bool) -> bool {
        match self.asked {
            Some((asked, wanted)) if asked == updates => wanted,
            _ => {
                let wanted = ask();
                self.asked = Some((updates, wanted));
                wanted
            }
        }
    }

    /// Keeps the screen on for `window`, or lets it go dark with `None`. `title` is what a desktop may show as the one who
    /// keeps it on.
    pub(crate) fn hold_for(&mut self, event_loop: &ActiveEventLoop, window: Option<&Window>, title: &str) {
        if self.held.as_ref().map(|(held, _)| *held) == window.map(Window::id) {
            return;
        }
        // The old hold goes first: on Windows and Android it is one switch, which the new one turns on again.
        self.held = None;
        self.held = window.map(|window| (window.id(), holds(event_loop, window, title)));
        log::debug!("the screen is kept on: {}", self.is_holding());
    }

    pub(crate) fn is_holding(&self) -> bool {
        self.held.is_some()
    }
}

fn holds(event_loop: &ActiveEventLoop, window: &Window, title: &str) -> Vec<Held> {
    // Each system needs something else.
    let _ = (event_loop, window, title);
    let mut holds: Vec<Held> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut add = |made: Result<Option<Held>, String>| match made {
        Ok(hold) => holds.extend(hold),
        Err(error) => errors.push(error),
    };
    #[cfg(target_os = "android")]
    add(Ok(Some(android::hold(event_loop))));
    #[cfg(target_os = "macos")]
    add(macos::hold());
    #[cfg(all(feature = "system-preferences", target_os = "linux"))]
    add(portal::hold(title));
    #[cfg(all(target_os = "linux", feature = "wayland"))]
    add(wayland::hold(window));
    #[cfg(target_family = "wasm")]
    add(web::hold());
    #[cfg(windows)]
    add(win32::hold());
    #[cfg(all(
        unix,
        feature = "x11",
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    add(x11::hold(window));
    for error in errors {
        // One of several ways is enough.
        let level = if holds.is_empty() {
            log::Level::Warn
        } else {
            log::Level::Debug
        };
        log::log!(level, "the screen is not kept on this way: {error}");
    }
    holds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_application_is_asked_once_per_update() {
        let mut awake = Awake::default();
        assert!(awake.wanted(1, || true));
        assert!(awake.wanted(1, || unreachable!("nothing was updated")));
        assert!(!awake.wanted(2, || false));
    }
}
