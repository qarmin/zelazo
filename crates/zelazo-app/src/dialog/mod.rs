//! Native file chooser through the `zenity` or `kdialog` command line tools, and with the `file-portal` feature, when
//! neither is installed, through the XDG desktop portal.
//!
//! No dependency and no window-system code: the chooser is a child process, so it blocks the calling thread and belongs
//! in `Task::run` / `Task::pick_files`. Where neither tool is installed the answer is `Err(DialogError::NoBackend)`.

use std::{ffi::OsString, path::PathBuf, process::Command};

use crate::Task;

#[cfg(all(feature = "file-portal", unix))]
mod portal;

/// What a file chooser asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileDialog {
    pub title: String,
    pub directory: Option<PathBuf>,
    pub multiple: bool,
    pub save: bool,
    pub pick_directory: bool,
    /// Pattern groups such as `("Images", ["png", "jpg"])`.
    pub filters: Vec<(String, Vec<String>)>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DialogError {
    #[error("neither zenity nor kdialog is installed, and the desktop portal is not built in")]
    NoBackend,
    #[error("the chooser failed to run: {0}")]
    Spawn(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Backend {
    Zenity,
    Kdialog,
}

impl Backend {
    const ALL: [Self; 2] = [Self::Zenity, Self::Kdialog];

    fn program(self) -> &'static str {
        match self {
            Self::Zenity => "zenity",
            Self::Kdialog => "kdialog",
        }
    }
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

    pub fn filter(mut self, name: impl Into<String>, extensions: &[&str]) -> Self {
        self.filters.push((
            name.into(),
            extensions.iter().map(|extension| (*extension).to_owned()).collect(),
        ));
        self
    }

    /// Shows the chooser and waits; an empty list means it was cancelled.
    pub fn show(&self) -> Result<Vec<PathBuf>, DialogError> {
        for backend in Backend::ALL {
            let mut command = Command::new(backend.program());
            command.args(self.arguments(backend));
            match command.output() {
                Ok(output) => return Ok(parse_output(&output.stdout, output.status.success())),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(DialogError::Spawn(error.to_string())),
            }
        }
        #[cfg(all(feature = "file-portal", unix))]
        return portal::show(self);
        #[cfg(not(all(feature = "file-portal", unix)))]
        Err(DialogError::NoBackend)
    }

    fn arguments(&self, backend: Backend) -> Vec<OsString> {
        match backend {
            Backend::Zenity => self.zenity_arguments(),
            Backend::Kdialog => self.kdialog_arguments(),
        }
    }

    fn zenity_arguments(&self) -> Vec<OsString> {
        let mut args: Vec<OsString> = vec!["--file-selection".into(), format!("--title={}", self.title).into()];
        if self.save {
            args.push("--save".into());
            args.push("--confirm-overwrite".into());
        }
        if self.pick_directory {
            args.push("--directory".into());
        }
        if self.multiple {
            args.push("--multiple".into());
            args.push("--separator=\n".into());
        }
        if let Some(directory) = &self.directory {
            let mut start = directory.clone().into_os_string();
            start.push("/");
            let mut argument = OsString::from("--filename=");
            argument.push(start);
            args.push(argument);
        }
        for (name, extensions) in &self.filters {
            let patterns: Vec<String> = extensions.iter().map(|extension| format!("*.{extension}")).collect();
            args.push(format!("--file-filter={name} | {}", patterns.join(" ")).into());
        }
        args
    }

    fn kdialog_arguments(&self) -> Vec<OsString> {
        let mode = match (self.save, self.pick_directory) {
            (_, true) => "--getexistingdirectory",
            (true, _) => "--getsavefilename",
            _ => "--getopenfilename",
        };
        let start = self.directory.clone().unwrap_or_else(|| PathBuf::from("."));
        let mut args: Vec<OsString> = vec!["--title".into(), self.title.clone().into(), mode.into(), start.into()];
        if self.multiple && !self.save && !self.pick_directory {
            args.push("--multiple".into());
            args.push("--separate-output".into());
        }
        if !self.filters.is_empty() {
            let groups: Vec<String> = self
                .filters
                .iter()
                .map(|(name, extensions)| {
                    let patterns: Vec<String> = extensions.iter().map(|extension| format!("*.{extension}")).collect();
                    format!("{} ({})", name, patterns.join(" "))
                })
                .collect();
            args.push(groups.join("\n").into());
        }
        args
    }
}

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

    fn strings(args: Vec<OsString>) -> Vec<String> {
        args.into_iter().map(|arg| arg.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn zenity_save_with_filter_and_directory() {
        let dialog = FileDialog::new("Save")
            .save()
            .directory("/tmp")
            .filter("Images", &["png", "jpg"]);
        assert_eq!(
            strings(dialog.arguments(Backend::Zenity)),
            [
                "--file-selection",
                "--title=Save",
                "--save",
                "--confirm-overwrite",
                "--filename=/tmp/",
                "--file-filter=Images | *.png *.jpg"
            ]
        );
    }

    #[test]
    fn kdialog_multiple_open() {
        let dialog = FileDialog::new("Open").multiple().directory("/home");
        assert_eq!(
            strings(dialog.arguments(Backend::Kdialog)),
            [
                "--title",
                "Open",
                "--getopenfilename",
                "/home",
                "--multiple",
                "--separate-output"
            ]
        );
    }

    #[test]
    fn kdialog_directory_ignores_multiple() {
        let args = strings(
            FileDialog::new("Dir")
                .pick_directory()
                .multiple()
                .arguments(Backend::Kdialog),
        );
        assert!(args.contains(&"--getexistingdirectory".to_owned()));
        assert!(!args.contains(&"--multiple".to_owned()));
    }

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
