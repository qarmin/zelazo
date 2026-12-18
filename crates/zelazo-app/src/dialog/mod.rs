//! Native file chooser through the `zenity` or `kdialog` command line tools, and with the `file-portal` feature, when
//! neither is installed, through the XDG desktop portal; on Windows the common dialogs through `powershell.exe`.
//!
//! No dependency and no window-system code: the chooser is a child process, so it blocks the calling thread and belongs
//! in `Task::run` / `Task::pick_files`. Where neither tool is installed the answer is `Err(DialogError::NoBackend)`.

use std::path::PathBuf;

use crate::Task;

#[cfg(target_os = "android")]
mod android;
#[cfg(all(feature = "file-portal", unix))]
mod portal;
#[cfg(not(any(windows, target_os = "android")))]
mod tools;
#[cfg(any(target_os = "android", test))]
mod tree;
#[cfg(windows)]
mod windows;

/// What a file chooser asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileDialog {
    pub title: String,
    pub directory: Option<PathBuf>,
    pub multiple: bool,
    pub save: bool,
    pub pick_directory: bool,
    /// The name a save chooser suggests (`dicom_tags.txt`); ignored when picking.
    pub file_name: Option<String>,
    /// Pattern groups such as `("Images", ["png", "jpg"])`.
    pub filters: Vec<(String, Vec<String>)>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DialogError {
    #[error(
        "no file chooser: neither zenity nor kdialog is installed and the desktop portal is not built in, or on Windows powershell.exe is missing"
    )]
    NoBackend,
    #[error("the chooser failed to run: {0}")]
    Spawn(String),
}

impl FileDialog {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    pub fn directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.directory = Some(directory.into());
        self
    }

    pub fn multiple(mut self) -> Self {
        self.multiple = true;
        self
    }

    pub fn save(mut self) -> Self {
        self.save = true;
        self
    }

    pub fn pick_directory(mut self) -> Self {
        self.pick_directory = true;
        self
    }

    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    pub fn filter(mut self, name: impl Into<String>, extensions: &[&str]) -> Self {
        self.filters.push((
            name.into(),
            extensions.iter().map(|extension| (*extension).to_owned()).collect(),
        ));
        self
    }

    /// Shows the chooser and waits; an empty list means it was cancelled.
    pub fn show(&self) -> Result<Vec<PathBuf>, DialogError> {
        #[cfg(windows)]
        return self.show_windows();
        #[cfg(target_os = "android")]
        return self.show_android();
        #[cfg(not(any(windows, target_os = "android")))]
        self.show_with_tools()
    }
}

#[cfg(not(target_os = "android"))]
fn parse_output(stdout: &[u8], success: bool) -> Vec<PathBuf> {
    if !success {
        return Vec::new();
    }
    String::from_utf8_lossy(stdout)
        .lines()
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect()
}

impl<Msg: Send + 'static> Task<Msg> {
    /// Shows a native file chooser on a worker thread and answers with the chosen paths (empty when cancelled).
    pub fn pick_files(
        dialog: FileDialog,
        answer: impl FnOnce(Result<Vec<PathBuf>, DialogError>) -> Msg + Send + 'static,
    ) -> Self {
        Self::run(move || answer(dialog.show()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_is_one_path_per_line_and_cancel_is_empty() {
        assert_eq!(
            parse_output(b"/a/b\n/c d/e\n", true),
            [PathBuf::from("/a/b"), PathBuf::from("/c d/e")]
        );
        assert!(parse_output(b"/a/b\n", false).is_empty());
        assert!(parse_output(b"\n", true).is_empty());
    }

    #[test]
    fn pick_files_is_a_job() {
        let task = Task::pick_files(FileDialog::new("x"), |_| 0u8);
        assert_eq!(task.len(), 1);
    }
}
