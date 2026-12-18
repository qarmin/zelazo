//! The command line choosers of Linux desktops, `zenity` (GNOME) and `kdialog` (KDE), then the desktop portal.

use std::{ffi::OsString, path::PathBuf, process::Command};

use super::{DialogError, FileDialog, parse_output};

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
    pub(super) fn show_with_tools(&self) -> Result<Vec<PathBuf>, DialogError> {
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
        return super::portal::show(self);
        #[cfg(not(all(feature = "file-portal", unix)))]
        Err(DialogError::NoBackend)
    }

    fn arguments(&self, backend: Backend) -> Vec<OsString> {
        match backend {
            Backend::Zenity => self.zenity_arguments(),
            Backend::Kdialog => self.kdialog_arguments(),
        }
    }

    fn suggested_name(&self) -> Option<&str> {
        self.file_name.as_deref().filter(|_| self.save && !self.pick_directory)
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
        if self.directory.is_some() || self.suggested_name().is_some() {
            let mut start = self.directory.clone().unwrap_or_default().into_os_string();
            start.push("/");
            if let Some(name) = self.suggested_name() {
                start.push(name);
            }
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
        let mut start = self.directory.clone().unwrap_or_else(|| PathBuf::from("."));
        if let Some(name) = self.suggested_name() {
            start.push(name);
        }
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
    fn the_suggested_name_follows_the_directory() {
        let dialog = FileDialog::new("Save").save().directory("/tmp").file_name("a.txt");
        assert!(strings(dialog.arguments(Backend::Zenity)).contains(&"--filename=/tmp/a.txt".to_owned()));
        assert!(strings(dialog.arguments(Backend::Kdialog)).contains(&"/tmp/a.txt".to_owned()));
        let open = FileDialog::new("Open").directory("/tmp").file_name("a.txt");
        assert!(strings(open.arguments(Backend::Zenity)).contains(&"--filename=/tmp/".to_owned()));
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
}
