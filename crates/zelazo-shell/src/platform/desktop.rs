//! The way to the clipboard of the desktop, found when first used and told then.

use zelazo_app::ClipboardRoute;

#[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
use super::Desktop;
use super::{ONE_CLIPBOARD, SystemPlatform};
#[cfg(all(
    feature = "clipboard",
    unix,
    not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
))]
use crate::file_clipboard::Selection;

impl SystemPlatform {
    /// False when texts stay in this process.
    pub fn is_system(&mut self) -> bool {
        self.connected().is_some()
    }

    #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
    pub(super) fn connected(&mut self) -> Option<&mut arboard::Clipboard> {
        if matches!(self.desktop, Desktop::Untried) {
            self.desktop = match arboard::Clipboard::new() {
                Ok(clipboard) => Desktop::Connected(clipboard),
                Err(error) => {
                    log::debug!("clipboard: {error}");
                    Desktop::Absent
                }
            };
            let route = if matches!(self.desktop, Desktop::Absent) {
                ClipboardRoute::Process
            } else {
                self.desktop_route()
            };
            self.goes_through(route);
        }
        match &mut self.desktop {
            Desktop::Connected(clipboard) => Some(clipboard),
            Desktop::Untried | Desktop::Absent => None,
        }
    }

    pub(super) fn goes_through(&mut self, route: ClipboardRoute) {
        if !ONE_CLIPBOARD && self.route != Some(route) {
            crate::startup::tell(self.report, &[format!("clipboard: {}", route.describe())], false);
            self.route = Some(route);
        }
    }

    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    pub(super) fn desktop_route(&mut self) -> ClipboardRoute {
        self.files.route()
    }

    #[cfg(all(feature = "clipboard", any(windows, target_os = "macos")))]
    #[expect(clippy::unused_self, reason = "the same signature as where there are several")]
    pub(super) fn desktop_route(&self) -> ClipboardRoute {
        ClipboardRoute::System
    }

    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    pub(super) fn set_large(&mut self, selection: Selection, text: &str) -> bool {
        let taken = self.large.set(selection, text, &mut self.files);
        if taken {
            self.files();
        }
        taken
    }

    /// Reads the text of a selection from the program that has it, on any thread; `None` where the desktop has no
    /// clipboard.
    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    pub(super) fn reader(&mut self, selection: Selection) -> Option<impl FnOnce() -> Option<String> + Send + use<>> {
        let mut way = self.files().another();
        let asks_arboard = !way.is_wayland() && self.connected().is_some();
        let none = !way.is_wayland() && !asks_arboard;
        (!none).then_some({
            move || {
                let text = match way.wayland_text(selection) {
                    Some(Ok(text)) => Some(text),
                    Some(Err(error)) => {
                        match error.downcast_ref::<std::io::Error>() {
                            Some(error) => crate::startup::warn(&format!("clipboard: {error}")),
                            None => log::debug!("clipboard: {error}"),
                        }
                        None
                    }
                    // arboard gives up when a piece comes 10 ms after the one before, and on a text that is not whole
                    // UTF-8.
                    None => arboard_text(selection).or_else(|| way.text(selection)),
                };
                text.filter(|text| !text.is_empty())
            }
        })
    }

    /// The way for files, formats and large texts, told as that of arboard is.
    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    pub(super) fn files(&mut self) -> &mut crate::file_clipboard::FileClipboard {
        let route = self.files.route();
        self.goes_through(route);
        &mut self.files
    }

    #[cfg(not(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm")))))]
    pub(super) fn connected(&mut self) -> Option<&mut ()> {
        self.goes_through(ClipboardRoute::Process);
        None
    }
}

#[cfg(all(
    feature = "clipboard",
    unix,
    not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
))]
fn arboard_text(selection: Selection) -> Option<String> {
    use arboard::GetExtLinux;
    let kind = match selection {
        Selection::Clipboard => arboard::LinuxClipboardKind::Clipboard,
        Selection::Primary => arboard::LinuxClipboardKind::Primary,
    };
    // All of a process share one connection, which the platform keeps open.
    arboard::Clipboard::new()
        .and_then(|mut system| system.get().clipboard(kind).text())
        .inspect_err(|error| log::debug!("clipboard: {error}"))
        .ok()
}
