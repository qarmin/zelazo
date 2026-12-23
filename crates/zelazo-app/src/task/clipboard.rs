//! The clipboard, read and written by an update.

use super::{Effect, Task};

impl<Msg: Send + 'static> Task<Msg> {
    pub fn copy_to_clipboard(text: impl Into<String>) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::CopyToClipboard(text.into())],
        }
    }

    /// Asks for the clipboard's text; the answer arrives as a message like the result of any other task, so it is in
    /// the log and a replay pastes the same text.
    pub fn read_clipboard(answer: impl FnOnce(Option<String>) -> Msg + Send + 'static) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::ReadClipboard(Box::new(answer))],
        }
    }

    /// Puts `files` on the system clipboard as a file list, which a file manager pastes as a copy; the paths are its
    /// text.
    pub fn copy_files_to_clipboard(files: impl IntoIterator<Item = impl Into<std::path::PathBuf>>) -> Self {
        Self::files_to_clipboard(files, crate::ClipboardAction::Copy)
    }

    /// Like [`Self::copy_files_to_clipboard`], marked as cut: Nautilus, Nemo, Dolphin and the like move them on paste.
    pub fn cut_files_to_clipboard(files: impl IntoIterator<Item = impl Into<std::path::PathBuf>>) -> Self {
        Self::files_to_clipboard(files, crate::ClipboardAction::Cut)
    }

    fn files_to_clipboard(
        files: impl IntoIterator<Item = impl Into<std::path::PathBuf>>,
        action: crate::ClipboardAction,
    ) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::CopyFilesToClipboard(crate::ClipboardFiles::new(
                files.into_iter().map(Into::into).collect(),
                action,
            ))],
        }
    }

    /// Reads the files on the clipboard (a copy or a cut in a file manager) and turns them, empty for none, into a
    /// message.
    pub fn read_clipboard_files(answer: impl FnOnce(crate::ClipboardFiles) -> Msg + Send + 'static) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::ReadClipboardFiles(Box::new(answer))],
        }
    }

    /// Reads the clipboard in the first of the `wanted` MIME types its owner offers (`["image/png", "image/jpeg"]`
    /// for a copied picture) and turns it, `None` when none is offered, into a message. On Linux desktops (Wayland
    /// with the data control protocol, X11); elsewhere, and in the harness until `set_clipboard_data`, `None`.
    pub fn read_clipboard_data(
        wanted: impl IntoIterator<Item = impl Into<String>>,
        answer: impl FnOnce(Option<crate::ClipboardData>) -> Msg + Send + 'static,
    ) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::ReadClipboardData(
                wanted.into_iter().map(Into::into).collect(),
                Box::new(answer),
            )],
        }
    }

    /// Offers `text` as the primary selection of X11 and Wayland, which a middle click pastes: what a widget with a
    /// selection of its own (an editor, a terminal) does when the user finished selecting. Plain text fields do it
    /// themselves; nothing on other systems.
    pub fn set_primary_selection(text: impl Into<String>) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::SetPrimarySelection(text.into())],
        }
    }

    /// Asks for the primary selection, usually from `on_middle_press`; `None` where nothing is selected or the system
    /// has no such selection.
    pub fn read_primary_selection(answer: impl FnOnce(Option<String>) -> Msg + Send + 'static) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::ReadPrimarySelection(Box::new(answer))],
        }
    }
}
