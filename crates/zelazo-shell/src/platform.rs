use zelazo_app::{ClipboardData, ClipboardFiles, Haptic, MemoryPlatform, Platform, Sound, WebUrl};

#[cfg(all(
    feature = "clipboard",
    unix,
    not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
))]
use crate::file_clipboard::Selection;
use crate::{control::Control, desktop_services::NotifySender, options::WindowOptions};

/// How long a `Haptic::Buzz` runs.
#[cfg(target_os = "android")]
const BUZZ_MS: u64 = 120;
#[cfg(target_os = "android")]
const CLIPBOARD_LABEL: &str = "zelazo";

/// Which platform a window gives its application; `ZELAZO_PLATFORM=memory|system` wins over it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlatformKind {
    /// `Memory` when an agent drives the window over stdin and stdout (`--gui --stdio`), `System` otherwise.
    #[default]
    Auto,
    /// The desktop's (its clipboard, or one of this process where the desktop has none).
    System,
    /// One of this run only: what an agent driving the window copies never replaces what the user copied.
    Memory,
}

/// The main window was opened on X11 (also under `XWayland`), where files can be dragged out of it.
pub(crate) static WINDOW_ON_X11: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The platform of the desktop. Its clipboard is connected to when first used: the connection (on Wayland a second display
/// connection and a roundtrip) costs every start of an application that may never copy anything. Where there is none
/// (no display, a compositor without the protocol) the text stays in this process, so copy and paste still work
/// inside the application.
pub struct SystemPlatform {
    desktop: Desktop,
    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    files: crate::file_clipboard::FileClipboard,
    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    large: crate::file_clipboard::LargeTexts,
    fallback: MemoryPlatform,
    sender: NotifySender,
}

enum Desktop {
    #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
    Untried,
    #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
    Connected(arboard::Clipboard),
    Absent,
}

impl SystemPlatform {
    pub fn new() -> Self {
        Self {
            #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
            desktop: Desktop::Untried,
            #[cfg(not(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm")))))]
            desktop: Desktop::Absent,
            #[cfg(all(
                feature = "clipboard",
                unix,
                not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
            ))]
            files: crate::file_clipboard::FileClipboard::default(),
            #[cfg(all(
                feature = "clipboard",
                unix,
                not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
            ))]
            large: crate::file_clipboard::LargeTexts::default(),
            fallback: MemoryPlatform::default(),
            sender: NotifySender::default(),
        }
    }

    /// Notifications name this application instead of `zelazo`.
    #[must_use]
    pub fn with_sender(mut self, sender: NotifySender) -> Self {
        self.sender = sender;
        self
    }

    /// False when texts stay in this process.
    pub fn is_system(&mut self) -> bool {
        self.connected().is_some()
    }

    #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
    fn connected(&mut self) -> Option<&mut arboard::Clipboard> {
        if matches!(self.desktop, Desktop::Untried) {
            self.desktop = arboard::Clipboard::new().map_or(Desktop::Absent, Desktop::Connected);
        }
        match &mut self.desktop {
            Desktop::Connected(clipboard) => Some(clipboard),
            Desktop::Untried | Desktop::Absent => None,
        }
    }

    #[cfg(not(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm")))))]
    #[expect(
        clippy::unused_self,
        clippy::needless_pass_by_ref_mut,
        reason = "the same signature as with the clipboard"
    )]
    fn connected(&mut self) -> Option<&mut ()> {
        None
    }
}

impl Default for SystemPlatform {
    fn default() -> Self {
        Self::new()
    }
}

impl Platform for SystemPlatform {
    fn clipboard_text(&mut self) -> Option<String> {
        #[cfg(target_os = "android")]
        match jni_high::android::clipboard::get_text() {
            Ok(text) => return text.filter(|text| !text.is_empty()),
            Err(error) => log::warn!("clipboard: {error}"),
        }
        #[cfg(target_family = "wasm")]
        if let Some(text) = crate::web_clipboard::text() {
            return Some(text).filter(|text| !text.is_empty());
        }
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        if let Some(text) = self.large.get(Selection::Clipboard) {
            return Some(text);
        }
        match self.connected() {
            // An empty clipboard, or one holding a picture, is an error there and nothing to paste here.
            #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
            Some(system) => system.get_text().ok().filter(|text| !text.is_empty()),
            #[cfg(not(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm")))))]
            Some(()) => None,
            None => self.fallback.clipboard_text(),
        }
    }

    fn primary_selection(&mut self) -> Option<String> {
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        if let Some(text) = self.large.get(Selection::Primary) {
            return Some(text);
        }
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        if let Some(system) = self.connected() {
            use arboard::GetExtLinux;
            let selected = system.get().clipboard(arboard::LinuxClipboardKind::Primary).text();
            if let Ok(text) = selected {
                return Some(text).filter(|text| !text.is_empty());
            }
        }
        self.fallback.primary_selection()
    }

    /// Only where the desktop has such a selection: elsewhere a middle click has never pasted anything.
    fn set_primary_selection(&mut self, text: &str) {
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        {
            use arboard::SetExtLinux;
            if self.large.set(Selection::Primary, text, &mut self.files) {
                return;
            }
            let stored = self.connected().is_some_and(|system| {
                system
                    .set()
                    .clipboard(arboard::LinuxClipboardKind::Primary)
                    .text(text)
                    .is_ok()
            });
            if !stored {
                self.fallback.set_primary_selection(text);
            }
        }
        #[cfg(not(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        )))]
        let _ = text;
    }

    fn start_file_drag(&mut self, drag: zelazo_app::FileDrag, finish: zelazo_app::DragFinish) {
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        if WINDOW_ON_X11.load(std::sync::atomic::Ordering::Relaxed) {
            crate::file_clipboard::start_x11_drag(drag, finish);
            return;
        }
        let _ = drag;
        finish(zelazo_app::DragOutcome::Unsupported);
    }

    fn clipboard_files(&mut self) -> ClipboardFiles {
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        if let Some(files) = self.files.get() {
            return files;
        }
        match self.connected() {
            #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
            Some(system) => ClipboardFiles::new(system.get().file_list().unwrap_or_default(), Default::default()),
            #[cfg(not(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm")))))]
            Some(()) => ClipboardFiles::default(),
            None => self.fallback.clipboard_files(),
        }
    }

    fn clipboard_data(&mut self, wanted: &[String]) -> Option<ClipboardData> {
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        if let Some(data) = self.files.data(wanted) {
            return Some(data);
        }
        self.fallback.clipboard_data(wanted)
    }

    fn set_clipboard_data(&mut self, formats: &[ClipboardData]) {
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        {
            self.large.forget(Selection::Clipboard);
            if self.files.set_data(formats) {
                return;
            }
        }
        let text = formats.iter().find_map(ClipboardData::as_text);
        // Elsewhere (Windows, macOS) arboard takes HTML with its text and nothing else as bytes.
        #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
        if let Some(system) = self.connected() {
            let html = formats.iter().find(|data| data.mime == zelazo_app::HTML_MIME);
            let html = html.and_then(|data| std::str::from_utf8(&data.bytes).ok());
            let stored = match (html, text) {
                (Some(html), text) => system.set().html(html, text),
                (None, Some(text)) => system.set_text(text),
                (None, None) => {
                    let offered: Vec<&str> = formats.iter().map(|data| data.mime.as_str()).collect();
                    log::warn!("the clipboard of this system takes only text and HTML, not {offered:?}");
                    return;
                }
            };
            if let Err(error) = stored {
                log::warn!("clipboard data: {error}");
            }
            return;
        }
        // A phone or a page has a clipboard of texts.
        if let Some(text) = text {
            self.set_clipboard_text(text);
        }
        self.fallback.set_clipboard_data(formats);
    }

    fn set_clipboard_files(&mut self, files: &ClipboardFiles) {
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        {
            self.large.forget(Selection::Clipboard);
            if self.files.set(files) {
                return;
            }
        }
        // Elsewhere (Windows, macOS) arboard puts the list there as a copy: the cut mark is lost.
        #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
        let stored = self
            .connected()
            .is_some_and(|system| system.set().file_list(&files.files).is_ok());
        #[cfg(not(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm")))))]
        let stored = false;
        if !stored {
            self.fallback.set_clipboard_files(files);
        }
    }

    fn notify(&mut self, title: &str, body: &str) {
        #[cfg(target_os = "android")]
        crate::android_services::notify(title, body);
        #[cfg(target_family = "wasm")]
        crate::web_services::notify(title, body);
        #[cfg(not(any(target_os = "android", target_family = "wasm")))]
        crate::desktop_services::notify(&self.sender, title, body);
    }

    fn play_sound(&mut self, sound: Sound) {
        crate::desktop_services::play_sound(sound);
    }

    fn haptic(&mut self, haptic: Haptic) {
        #[cfg(target_os = "android")]
        {
            let done = match haptic {
                Haptic::Tick => jni_high::android::vibration::haptic_tick(),
                Haptic::Buzz => jni_high::android::vibration::vibrate(BUZZ_MS),
            };
            if let Err(error) = done {
                log::warn!("haptic: {error}");
            }
        }
        #[cfg(not(target_os = "android"))]
        let _ = haptic;
    }

    fn share_text(&mut self, text: &str) {
        #[cfg(target_os = "android")]
        if let Some(Err(error)) = Some(jni_high::android::share::text(None, text)) {
            log::warn!("share: {error}");
        }
        #[cfg(target_family = "wasm")]
        crate::web_services::share_text(text);
        #[cfg(not(any(target_os = "android", target_family = "wasm")))]
        let _ = text;
    }

    fn open_url(&mut self, url: &WebUrl) {
        #[cfg(target_os = "android")]
        if let Err(error) = jni_high::android::browser::open_url(url.as_str()) {
            log::warn!("cannot open {}: {error}", url.as_str());
        }
        #[cfg(target_family = "wasm")]
        crate::web_services::open_url(url);
        #[cfg(not(any(target_os = "android", target_family = "wasm")))]
        crate::desktop_services::open_url(url);
    }

    fn set_clipboard_text(&mut self, text: &str) {
        #[cfg(target_family = "wasm")]
        crate::web_clipboard::set_text(text);
        #[cfg(target_os = "android")]
        match jni_high::android::clipboard::set_text(CLIPBOARD_LABEL, text) {
            Ok(()) => return,
            Err(error) => log::warn!("clipboard: {error}"),
        }
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        if self.large.set(Selection::Clipboard, text, &mut self.files) {
            return;
        }
        #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
        let stored = self.connected().is_some_and(|system| system.set_text(text).is_ok());
        #[cfg(not(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm")))))]
        let stored = false;
        if !stored {
            // The desktop refused, so from now on this process is the only place the text is.
            self.desktop = Desktop::Absent;
            self.fallback.set_clipboard_text(text);
        }
    }
}

/// The platform for a window with these options served over `control`: `options.platform`, with `ZELAZO_PLATFORM`
/// overriding it.
pub fn platform_for(options: &WindowOptions, control: Option<&Control>) -> Box<dyn Platform> {
    let env = std::env::var("ZELAZO_PLATFORM").ok();
    if uses_memory(options.platform, env.as_deref(), control) {
        Box::new(MemoryPlatform::default())
    } else {
        Box::new(SystemPlatform::new().with_sender(NotifySender {
            name: options.app_name.clone().or_else(|| options.app_id.clone()),
            desktop_entry: options.app_id.clone(),
        }))
    }
}

fn uses_memory(kind: PlatformKind, env: Option<&str>, control: Option<&Control>) -> bool {
    let chosen = match env {
        Some("memory") => PlatformKind::Memory,
        Some("system") => PlatformKind::System,
        _ => kind,
    };
    match chosen {
        PlatformKind::Auto => matches!(control, Some(Control::Stdio)),
        PlatformKind::System => false,
        PlatformKind::Memory => true,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// Needs an X server: `env -u WAYLAND_DISPLAY xvfb-run -a cargo test -p zelazo-shell x11_primary -- --ignored`.
    #[cfg(all(feature = "clipboard", target_os = "linux"))]
    #[test]
    #[ignore = "needs an X display"]
    fn x11_primary_selection_goes_between_two_connections_and_leaves_the_clipboard_alone() {
        let (mut here, mut there) = (SystemPlatform::new(), SystemPlatform::new());
        assert!(here.is_system() && there.is_system());
        here.set_clipboard_text("copied");
        here.set_primary_selection("selected");
        assert_eq!(there.primary_selection().as_deref(), Some("selected"));
        assert_eq!(there.clipboard_text().as_deref(), Some("copied"));
        there.set_primary_selection("newer");
        assert_eq!(here.primary_selection().as_deref(), Some("newer"));
    }

    /// Needs an X server, as the test above. More than one X11 request holds, which arboard does not send in pieces; the
    /// other client is not a second `SystemPlatform`, since arboard shares its content within a process.
    #[cfg(all(feature = "clipboard", target_os = "linux"))]
    #[test]
    #[ignore = "needs an X display"]
    fn x11_text_larger_than_a_request_reaches_another_client_and_gives_way_to_a_newer_one() {
        let (mut here, mut other) = (SystemPlatform::new(), crate::file_clipboard::FileClipboard::default());
        let wanted = ["UTF8_STRING".to_owned()];
        let copied = "za\u{17c}\u{f3}\u{142}\u{107}\n".repeat(2_000_000);
        here.set_clipboard_text(&copied);
        let got = other.data(&wanted).expect("the other client gets the text");
        assert!(got.bytes == copied.as_bytes(), "the same text elsewhere");
        assert!(here.clipboard_text().as_ref() == Some(&copied), "and here");
        here.set_clipboard_text("small");
        assert_eq!(here.clipboard_text().as_deref(), Some("small"));
        assert_eq!(other.data(&wanted).unwrap().bytes, b"small");
        here.set_clipboard_text(&copied);
        assert!(other.set_data(&[ClipboardData::text("newer")]));
        assert_eq!(here.clipboard_text().as_deref(), Some("newer"));
    }

    #[test]
    fn an_agent_on_stdio_gets_the_memory_platform_unless_asked_otherwise() {
        let socket = Control::Socket(zelazo_protocol::Endpoint::Unix(PathBuf::from("/tmp/app.sock")));
        assert!(uses_memory(PlatformKind::Auto, None, Some(&Control::Stdio)));
        assert!(!uses_memory(PlatformKind::Auto, None, None));
        assert!(!uses_memory(PlatformKind::Auto, None, Some(&socket)));
        assert!(!uses_memory(PlatformKind::System, None, Some(&Control::Stdio)));
        assert!(!uses_memory(PlatformKind::Auto, Some("system"), Some(&Control::Stdio)));
        assert!(uses_memory(PlatformKind::System, Some("memory"), None));
        assert!(uses_memory(PlatformKind::Memory, Some("other"), None));
    }
}
