use std::path::PathBuf;

/// The way to the machine the application runs on (decision 21): what the framework asks of the system, today the
/// clipboard, goes through it. The window backend brings the system's; headless runs and tests use
/// [`MemoryPlatform`], so a test can never read or clobber what the user has copied.
pub trait Platform {
    fn clipboard_text(&mut self) -> Option<String>;

    fn set_clipboard_text(&mut self, text: &str);

    /// The files the clipboard holds (a copy in a file manager); empty when it holds none.
    fn clipboard_files(&mut self) -> Vec<PathBuf>;

    fn set_clipboard_files(&mut self, files: &[PathBuf]);

    /// Shows a notification; best effort, nothing when the system has no service for it.
    fn notify(&mut self, title: &str, body: &str);

    /// Plays a sound; best effort.
    fn play_sound(&mut self, sound: Sound);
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

/// A platform of this process only: a clipboard that holds what was written last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryPlatform {
    clipboard: Option<String>,
    files: Vec<PathBuf>,
    /// Every notification asked for, as (title, body): what a test checks instead of a bubble.
    pub notifications: Vec<(String, String)>,
    /// Every sound asked for.
    pub sounds: Vec<Sound>,
}

impl Platform for MemoryPlatform {
    fn clipboard_text(&mut self) -> Option<String> {
        self.clipboard.clone()
    }

    fn set_clipboard_text(&mut self, text: &str) {
        self.clipboard = Some(text.to_owned());
    }

    fn clipboard_files(&mut self) -> Vec<PathBuf> {
        self.files.clone()
    }

    fn set_clipboard_files(&mut self, files: &[PathBuf]) {
        self.files = files.to_vec();
    }

    fn notify(&mut self, title: &str, body: &str) {
        self.notifications.push((title.to_owned(), body.to_owned()));
    }

    fn play_sound(&mut self, sound: Sound) {
        self.sounds.push(sound);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_clipboard_returns_what_was_written_last() {
        let mut platform = MemoryPlatform::default();
        assert_eq!(platform.clipboard_text(), None);
        platform.set_clipboard_text("one");
        platform.set_clipboard_text("two");
        assert_eq!(platform.clipboard_text().as_deref(), Some("two"));
    }

    #[test]
    fn the_memory_clipboard_keeps_a_list_of_files_apart_from_its_text() {
        let mut platform = MemoryPlatform::default();
        assert!(platform.clipboard_files().is_empty());
        platform.set_clipboard_files(&[PathBuf::from("/a/b.txt"), PathBuf::from("/a/c")]);
        assert_eq!(platform.clipboard_files().len(), 2);
        assert_eq!(platform.clipboard_text(), None);
    }
}
