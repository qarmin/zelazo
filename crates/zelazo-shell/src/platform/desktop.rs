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

    /// A text arboard could not read: it gives up when a piece comes 10 ms after the one before, and on a text that is
    /// not whole UTF-8.
    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    pub(super) fn text_again(&mut self, selection: Selection) -> Option<String> {
        self.files().text(selection)
    }

    /// The text of a Wayland selection, empty when there is none; `None` where arboard is to be asked.
    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    pub(super) fn wayland_text(&mut self, selection: Selection) -> Option<String> {
        let text = self.files().wayland_text(selection)?;
        let text = text.inspect_err(|error| match error.downcast_ref::<std::io::Error>() {
            Some(error) => crate::startup::warn(&format!("clipboard: {error}")),
            None => log::debug!("clipboard: {error}"),
        });
        Some(text.unwrap_or_default())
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
