#[cfg(all(
    feature = "clipboard",
    unix,
    not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
))]
use zelazo_app::Reading;
use zelazo_app::{ClipboardData, ClipboardFiles, ClipboardRoute, Haptic, MemoryPlatform, Platform, Sound, WebUrl};

#[cfg(all(
    feature = "clipboard",
    unix,
    not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
))]
use crate::file_clipboard::Selection;
use crate::{control::Control, desktop_services::NotifySender, options::WindowOptions, startup::Report};

mod desktop;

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

/// The text always goes through the one clipboard there is, whose failure the log tells.
const ONE_CLIPBOARD: bool = cfg!(any(target_os = "android", target_family = "wasm"));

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
    route: Option<ClipboardRoute>,
    fallback: MemoryPlatform,
    sender: NotifySender,
    report: Report,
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
            route: None,
            fallback: MemoryPlatform::default(),
            sender: NotifySender::default(),
            report: None,
        }
    }

    /// Notifications name this application instead of `zelazo`.
    #[must_use]
    pub fn with_sender(mut self, sender: NotifySender) -> Self {
        self.sender = sender;
        self
    }

    /// What it finds out goes where the report of the window does.
    fn reporting_to(mut self, report: Report) -> Self {
        self.report = report;
        self
    }
}

impl Default for SystemPlatform {
    fn default() -> Self {
        Self::new()
    }
}

impl Platform for SystemPlatform {
    fn clipboard_route(&self) -> Option<ClipboardRoute> {
        if ONE_CLIPBOARD {
            Some(ClipboardRoute::System)
        } else {
            self.route
        }
    }

    fn clipboard_text(&mut self) -> Option<String> {
        #[cfg(target_os = "android")]
        match jni_high::android::clipboard::get_text() {
            Ok(text) => return text.filter(|text| !text.is_empty()),
            Err(error) => crate::startup::warn(&format!("clipboard: {error}")),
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
        return self.read_clipboard_text().wait();
        #[cfg(not(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        )))]
        match self.connected() {
            // An empty clipboard, or one holding a picture, is an error there and nothing to paste here.
            #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
            Some(system) => system
                .get_text()
                .inspect_err(|error| log::debug!("clipboard: {error}"))
                .ok()
                .filter(|text| !text.is_empty()),
            #[cfg(not(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm")))))]
            Some(()) => None,
            None => self.fallback.clipboard_text(),
        }
    }

    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    fn read_clipboard_text(&mut self) -> Reading<Option<String>> {
        if let Some(text) = self.large.get(Selection::Clipboard) {
            return Reading::Ready(Some(text));
        }
        match self.reader(Selection::Clipboard) {
            Some(read) => Reading::later(read),
            None => Reading::Ready(self.fallback.clipboard_text()),
        }
    }

    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    fn primary_selection(&mut self) -> Option<String> {
        self.read_primary_selection().wait()
    }

    #[cfg(not(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    )))]
    fn primary_selection(&mut self) -> Option<String> {
        self.fallback.primary_selection()
    }

    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    fn read_primary_selection(&mut self) -> Reading<Option<String>> {
        if let Some(text) = self.large.get(Selection::Primary) {
            return Reading::Ready(Some(text));
        }
        // A compositor without a primary selection leaves it to the memory of the process.
        let kept = self.fallback.primary_selection();
        match self.reader(Selection::Primary) {
            Some(read) => Reading::later(move || read().or(kept)),
            None => Reading::Ready(kept),
        }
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
            if self.set_large(Selection::Primary, text) {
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
        if let Some(files) = self.files().get() {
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

    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    fn read_clipboard_files(&mut self) -> Reading<ClipboardFiles> {
        let mut way = self.files().another();
        if way.is_absent() {
            return Reading::Ready(self.fallback.clipboard_files());
        }
        Reading::later(move || way.get().unwrap_or_default())
    }

    #[cfg(all(
        feature = "clipboard",
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
    ))]
    fn read_clipboard_data(&mut self, wanted: &[String]) -> Reading<Option<ClipboardData>> {
        let (mut way, wanted) = (self.files().another(), wanted.to_vec());
        let kept = self.fallback.clipboard_data(&wanted);
        if way.is_absent() {
            return Reading::Ready(kept);
        }
        Reading::later(move || way.data(&wanted).or(kept))
    }

    fn clipboard_data(&mut self, wanted: &[String]) -> Option<ClipboardData> {
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        if let Some(data) = self.files().data(wanted) {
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
            if self.files().set_data(formats) {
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
                    crate::startup::warn(&format!(
                        "the clipboard of this system takes only text and HTML, not {offered:?}"
                    ));
                    return;
                }
            };
            if let Err(error) = stored {
                crate::startup::warn(&format!("clipboard data: {error}"));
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
            if self.files().set(files) {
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
            Err(error) => crate::startup::warn(&format!("clipboard: {error}")),
        }
        #[cfg(all(
            feature = "clipboard",
            unix,
            not(any(target_os = "macos", target_os = "android", target_os = "emscripten"))
        ))]
        if self.set_large(Selection::Clipboard, text) {
            return;
        }
        #[cfg(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm"))))]
        let stored = self.connected().is_some_and(|system| system.set_text(text).is_ok());
        #[cfg(not(all(feature = "clipboard", not(any(target_os = "android", target_family = "wasm")))))]
        let stored = false;
        if !stored {
            // The desktop refused, so from now on this process is the only place the text is.
            self.desktop = Desktop::Absent;
            self.goes_through(ClipboardRoute::Process);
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
        let sender = NotifySender {
            name: options.app_name.clone().or_else(|| options.app_id.clone()),
            desktop_entry: options.app_id.clone(),
        };
        let platform = SystemPlatform::new().with_sender(sender);
        Box::new(platform.reporting_to(options.startup_report))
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
mod tests;
