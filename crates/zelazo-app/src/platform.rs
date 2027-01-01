use crate::{ClipboardFiles, DragFinish, DragOutcome, FileDrag, WebUrl, file_drag::PendingDrag};

/// Content of the clipboard in one format: a picture copied in a browser or an image editor as `image/png`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardData {
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// The MIME type of the text every application pastes.
pub const TEXT_MIME: &str = "text/plain;charset=utf-8";
pub const HTML_MIME: &str = "text/html";

impl ClipboardData {
    pub fn new(mime: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            mime: mime.into(),
            bytes: bytes.into(),
        }
    }

    /// Plain text ([`TEXT_MIME`]), for what pastes text only.
    pub fn text(text: impl Into<String>) -> Self {
        Self::new(TEXT_MIME, text.into())
    }

    /// A piece of HTML, which word processors and spreadsheets paste with its looks and its table cells.
    pub fn html(html: impl Into<String>) -> Self {
        Self::new(HTML_MIME, html.into())
    }

    /// The text of a format of plain text.
    pub fn as_text(&self) -> Option<&str> {
        let plain = self.mime == "text/plain" || self.mime.starts_with("text/plain;");
        plain.then(|| std::str::from_utf8(&self.bytes).ok()).flatten()
    }
}

/// Where texts copied and pasted go, found when the clipboard is first used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardRoute {
    WaylandDataControl,
    X11,
    /// X11 on a Wayland desktop whose compositor has no data control protocol.
    Xwayland,
    /// The one way the operating system has (Windows, macOS, Android, a page).
    System,
    /// What is copied stays in this process.
    Process,
}

impl ClipboardRoute {
    pub const fn describe(self) -> &'static str {
        match self {
            Self::WaylandDataControl => "Wayland data control",
            Self::X11 => "X11",
            Self::Xwayland => "X11 through XWayland, as the Wayland compositor has no data control protocol",
            Self::System => "the operating system's",
            Self::Process => "the memory of this process, other applications neither see it nor fill it",
        }
    }
}

/// Something another program is asked for, which may take its time or never answer.
pub enum Reading<T> {
    Ready(T),
    /// Blocks until the answer is there or is given up: to be called on another thread than that of the window.
    Later(Box<dyn FnOnce() -> T + Send>),
}

impl<T> Reading<T> {
    pub fn later(read: impl FnOnce() -> T + Send + 'static) -> Self {
        Self::Later(Box::new(read))
    }

    pub fn wait(self) -> T {
        match self {
            Self::Ready(value) => value,
            Self::Later(read) => read(),
        }
    }
}

/// The way to the machine the application runs on (decision 21): what the framework asks of the system, today the
/// clipboard, goes through it. The window backend brings the system's; headless runs and tests use
/// [`MemoryPlatform`], so a test can never read or clobber what the user has copied.
pub trait Platform {
    fn clipboard_text(&mut self) -> Option<String>;

    /// `clipboard_text` without waiting for the program that has the text.
    fn read_clipboard_text(&mut self) -> Reading<Option<String>> {
        Reading::Ready(self.clipboard_text())
    }

    /// `primary_selection` without waiting, as `read_clipboard_text`.
    fn read_primary_selection(&mut self) -> Reading<Option<String>> {
        Reading::Ready(self.primary_selection())
    }

    /// `clipboard_files` without waiting, as `read_clipboard_text`.
    fn read_clipboard_files(&mut self) -> Reading<ClipboardFiles> {
        Reading::Ready(self.clipboard_files())
    }

    /// `clipboard_data` without waiting, as `read_clipboard_text`.
    fn read_clipboard_data(&mut self, wanted: &[String]) -> Reading<Option<ClipboardData>> {
        Reading::Ready(self.clipboard_data(wanted))
    }

    fn set_clipboard_text(&mut self, text: &str);

    /// Where the clipboard goes; `None` while it was not used, as the desktop's is connected to then.
    fn clipboard_route(&self) -> Option<ClipboardRoute> {
        None
    }

    /// The primary selection of X11 and Wayland: the text selected last in any window, which a middle click pastes.
    /// `None` when nothing is selected or the platform has no such selection (the default).
    fn primary_selection(&mut self) -> Option<String> {
        None
    }

    /// Offers text just selected in this application as the primary selection; nothing by default.
    fn set_primary_selection(&mut self, _text: &str) {}

    /// The files the clipboard holds (a copy or a cut in a file manager); empty when it holds none.
    fn clipboard_files(&mut self) -> ClipboardFiles;

    fn set_clipboard_files(&mut self, files: &ClipboardFiles);

    /// The clipboard's content in the first of the `wanted` MIME types its owner offers; `None` when it offers none
    /// of them or the platform cannot read formats (the default).
    fn clipboard_data(&mut self, _wanted: &[String]) -> Option<ClipboardData> {
        None
    }

    /// Puts one content on the clipboard in every format of `formats`, the richest first; whoever pastes picks one.
    /// Nothing by default.
    fn set_clipboard_data(&mut self, _formats: &[ClipboardData]) {}

    /// Shows a notification; best effort, nothing when the system has no service for it.
    fn notify(&mut self, title: &str, body: &str);

    /// Plays a sound; best effort.
    fn play_sound(&mut self, sound: Sound);

    /// Touch feedback from the device's vibration motor; best effort, nothing on a machine without one.
    fn haptic(&mut self, _haptic: Haptic) {}

    /// Offers `text` to other apps (the share sheet of a phone); best effort, nothing on a desktop.
    fn share_text(&mut self, _text: &str) {}

    /// Opens the address in the system's browser or mail program; best effort, nothing where there is none.
    fn open_url(&mut self, _url: &WebUrl) {}

    /// Starts dragging files out of the window while the pointer that pressed is still down; `finish` hears how it
    /// ended, possibly from another thread. `Unsupported` at once by default.
    fn start_file_drag(&mut self, _drag: FileDrag, finish: DragFinish) {
        finish(DragOutcome::Unsupported);
    }

    /// The drag a test platform holds, taken out so the test can end it; `None` on a real one.
    fn take_file_drag(&mut self) -> Option<(FileDrag, DragFinish)> {
        None
    }
}

/// The operating system the program was built for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
    MacOs,
    Android,
    Web,
    Other,
}

impl Os {
    /// The target of this build; what a widget needs to follow the habits of the system (the order of dialog buttons).
    pub const fn current() -> Self {
        if cfg!(target_os = "android") {
            Self::Android
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(target_arch = "wasm32") {
            Self::Web
        } else {
            Self::Other
        }
    }
}

/// Touch feedback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Haptic {
    /// The short tick of a key or a switch; follows the user's touch feedback setting.
    Tick,
    /// A longer buzz that says something happened (a job finished, an error).
    Buzz,
}

/// A short sound of the desktop's sound theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// A job finished.
    Complete,
    Warning,
    Error,
}

impl Sound {
    /// The name in the freedesktop sound theme.
    pub const fn theme_name(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Warning => "dialog-warning",
            Self::Error => "dialog-error",
        }
    }
}

/// A platform of this process only: a clipboard that holds what was written last, in place of what it held before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryPlatform {
    clipboard: Option<String>,
    primary: Option<String>,
    files: ClipboardFiles,
    /// The formats of what is on the clipboard (`set_clipboard_data`).
    data: Vec<ClipboardData>,
    /// Every notification asked for, as (title, body): what a test checks instead of a bubble.
    pub notifications: Vec<(String, String)>,
    /// Every sound asked for.
    pub sounds: Vec<Sound>,
    /// Every touch feedback asked for.
    pub haptics: Vec<Haptic>,
    /// Every text offered to the share sheet.
    pub shared: Vec<String>,
    /// Every address the browser was asked to open.
    pub opened: Vec<WebUrl>,
    /// The drag of files out of the window that has not ended yet.
    drag: PendingDrag,
}

impl MemoryPlatform {
    fn clear_clipboard(&mut self) {
        self.clipboard = None;
        self.files = ClipboardFiles::default();
        self.data.clear();
    }
}

impl Platform for MemoryPlatform {
    fn clipboard_route(&self) -> Option<ClipboardRoute> {
        Some(ClipboardRoute::Process)
    }

    fn clipboard_text(&mut self) -> Option<String> {
        self.clipboard.clone()
    }

    fn set_clipboard_text(&mut self, text: &str) {
        self.clear_clipboard();
        self.clipboard = Some(text.to_owned());
    }

    fn primary_selection(&mut self) -> Option<String> {
        self.primary.clone()
    }

    fn set_primary_selection(&mut self, text: &str) {
        self.primary = Some(text.to_owned());
    }

    fn clipboard_files(&mut self) -> ClipboardFiles {
        self.files.clone()
    }

    fn set_clipboard_files(&mut self, files: &ClipboardFiles) {
        self.clear_clipboard();
        self.files = files.clone();
    }

    fn clipboard_data(&mut self, wanted: &[String]) -> Option<ClipboardData> {
        wanted
            .iter()
            .find_map(|mime| self.data.iter().find(|data| data.mime == *mime))
            .cloned()
    }

    fn set_clipboard_data(&mut self, formats: &[ClipboardData]) {
        self.clear_clipboard();
        self.clipboard = formats.iter().find_map(ClipboardData::as_text).map(str::to_owned);
        self.data = formats.to_vec();
    }

    fn notify(&mut self, title: &str, body: &str) {
        self.notifications.push((title.to_owned(), body.to_owned()));
    }

    fn play_sound(&mut self, sound: Sound) {
        self.sounds.push(sound);
    }

    fn haptic(&mut self, haptic: Haptic) {
        self.haptics.push(haptic);
    }

    fn share_text(&mut self, text: &str) {
        self.shared.push(text.to_owned());
    }

    fn open_url(&mut self, url: &WebUrl) {
        self.opened.push(url.clone());
    }

    fn start_file_drag(&mut self, drag: FileDrag, finish: DragFinish) {
        self.drag.start(drag, finish);
    }

    fn take_file_drag(&mut self) -> Option<(FileDrag, DragFinish)> {
        self.drag.take()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn the_memory_clipboard_returns_what_was_written_last() {
        let mut platform = MemoryPlatform::default();
        assert_eq!(platform.clipboard_text(), None);
        platform.set_clipboard_text("one");
        platform.set_clipboard_text("two");
        assert_eq!(platform.clipboard_text().as_deref(), Some("two"));
        assert_eq!(platform.primary_selection(), None);
        platform.set_primary_selection("selected");
        assert_eq!(platform.primary_selection().as_deref(), Some("selected"));
        assert_eq!(platform.clipboard_text().as_deref(), Some("two"), "each is its own");
    }

    #[test]
    fn the_memory_clipboard_keeps_a_list_of_files_apart_from_its_text() {
        let mut platform = MemoryPlatform::default();
        assert!(platform.clipboard_files().is_empty());
        let files = vec![PathBuf::from("/a/b.txt"), PathBuf::from("/a/c")];
        platform.set_clipboard_files(&ClipboardFiles::new(files, crate::ClipboardAction::Cut));
        assert_eq!(platform.clipboard_files().files.len(), 2);
        assert_eq!(platform.clipboard_files().action, crate::ClipboardAction::Cut);
        assert_eq!(platform.clipboard_text(), None);
    }
}
