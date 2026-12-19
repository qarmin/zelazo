//! The file chooser of Windows: the common dialogs of Windows Forms through `powershell.exe`, which every Windows 10
//! and 11 has. The script is fixed and what it shows comes in environment variables, so no title or path is ever parsed
//! as PowerShell. A child process as on Linux: no window-system code here, and the call blocks its thread.

use std::{os::windows::process::CommandExt, path::PathBuf, process::Command};

use super::{DialogError, FileDialog, job::KillOnClose, parse_output};

/// A console program started from a window would flash a console window of its own.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MODE: &str = "ZELAZO_DIALOG_MODE";
const TITLE: &str = "ZELAZO_DIALOG_TITLE";
const DIRECTORY: &str = "ZELAZO_DIALOG_DIRECTORY";
const FILE_NAME: &str = "ZELAZO_DIALOG_FILE_NAME";
const FILTER: &str = "ZELAZO_DIALOG_FILTER";

/// Given whole as `-EncodedCommand`: `-Command -` would run standard input line by line, which splits `if` from
/// `elseif` and goes on after an error with exit code 0.
const SCRIPT: &str = "
try {
    [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
    Add-Type -AssemblyName System.Windows.Forms
    [System.Windows.Forms.Application]::EnableVisualStyles()
    $mode = $env:ZELAZO_DIALOG_MODE
    if ($mode -eq 'directory') {
        $d = New-Object System.Windows.Forms.FolderBrowserDialog
        $d.Description = $env:ZELAZO_DIALOG_TITLE
        $d.ShowNewFolderButton = $true
        if ($env:ZELAZO_DIALOG_DIRECTORY) { $d.SelectedPath = $env:ZELAZO_DIALOG_DIRECTORY }
    } else {
        if ($mode -eq 'save') {
            $d = New-Object System.Windows.Forms.SaveFileDialog
            $d.OverwritePrompt = $true
            if ($env:ZELAZO_DIALOG_FILE_NAME) { $d.FileName = $env:ZELAZO_DIALOG_FILE_NAME }
        } else {
            $d = New-Object System.Windows.Forms.OpenFileDialog
            $d.Multiselect = ($mode -eq 'multiple')
        }
        $d.Title = $env:ZELAZO_DIALOG_TITLE
        if ($env:ZELAZO_DIALOG_DIRECTORY) { $d.InitialDirectory = $env:ZELAZO_DIALOG_DIRECTORY }
        if ($env:ZELAZO_DIALOG_FILTER) { $d.Filter = $env:ZELAZO_DIALOG_FILTER }
    }
    if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
        if ($mode -eq 'directory') { [Console]::Out.WriteLine($d.SelectedPath) }
        else { foreach ($f in $d.FileNames) { [Console]::Out.WriteLine($f) } }
    }
    exit 0
} catch {
    [Console]::Error.WriteLine($_)
    exit 1
}
";

/// What `-EncodedCommand` takes: the script as UTF-16LE in base64.
fn encoded(script: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = chunk
            .iter()
            .enumerate()
            .fold(0_u32, |all, (index, &byte)| all | u32::from(byte) << (16 - 8 * index));
        for index in 0..4 {
            if index <= chunk.len() {
                let sextet = (triple >> (18 - 6 * index)) & 0x3F;
                out.extend(ALPHABET.get(sextet as usize).copied().map(char::from));
            } else {
                out.push('=');
            }
        }
    }
    out
}

impl FileDialog {
    pub(super) fn show_windows(&self) -> Result<Vec<PathBuf>, DialogError> {
        let mut command = Command::new("powershell.exe");
        command
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-STA",
                "-ExecutionPolicy",
                "Bypass",
            ])
            .args(["-EncodedCommand", &encoded(SCRIPT)])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        for (name, value) in self.windows_environment() {
            command.env(name, value);
        }
        let child = match command.spawn() {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err(DialogError::NoBackend),
            Err(error) => return Err(DialogError::Spawn(error.to_string())),
        };
        // Without the job the chooser still works, it only stays open when the application is killed.
        let _job = KillOnClose::holding(&child).ok();
        let output = child
            .wait_with_output()
            .map_err(|error| DialogError::Spawn(error.to_string()))?;
        if !output.status.success() {
            let reason = String::from_utf8_lossy(&output.stderr);
            return Err(DialogError::Spawn(format!("powershell.exe failed: {}", reason.trim())));
        }
        Ok(parse_output(&output.stdout, true))
    }

    fn windows_environment(&self) -> Vec<(&'static str, String)> {
        let mode = match (self.pick_directory, self.save, self.multiple) {
            (true, _, _) => "directory",
            (false, true, _) => "save",
            (false, false, true) => "multiple",
            (false, false, false) => "open",
        };
        let mut environment = vec![(MODE, mode.to_owned()), (TITLE, self.title.clone())];
        if let Some(directory) = &self.directory {
            environment.push((DIRECTORY, directory.to_string_lossy().into_owned()));
        }
        if let Some(name) = self.file_name.as_ref().filter(|_| mode == "save") {
            environment.push((FILE_NAME, name.clone()));
        }
        if !self.filters.is_empty() {
            environment.push((FILTER, windows_filter(&self.filters)));
        }
        environment
    }
}

/// `Images (*.png;*.jpg)|*.png;*.jpg|All files (*.*)|*.*`; a `|` in a name would end the entry, so it is dropped.
fn windows_filter(filters: &[(String, Vec<String>)]) -> String {
    filters
        .iter()
        .map(|(name, extensions)| {
            let patterns = extensions
                .iter()
                .map(|extension| format!("*.{}", extension.replace(['|', ';'], "")))
                .collect::<Vec<_>>()
                .join(";");
            format!("{} ({patterns})|{patterns}", name.replace('|', ""))
        })
        .chain(std::iter::once("All files (*.*)|*.*".to_owned()))
        .collect::<Vec<_>>()
        .join("|")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_become_one_windows_forms_filter_with_all_files_last() {
        let dialog = FileDialog::new("Open")
            .filter("Images", &["png", "jpg"])
            .filter("Bad|name", &["t|xt"]);
        assert_eq!(
            windows_filter(&dialog.filters),
            "Images (*.png;*.jpg)|*.png;*.jpg|Badname (*.txt)|*.txt|All files (*.*)|*.*"
        );
    }

    #[test]
    fn the_mode_title_and_directory_travel_as_variables_never_as_script() {
        let dialog = FileDialog::new("Pick'; Remove-Item C:\\ #")
            .multiple()
            .directory(r"C:\Users\me");
        assert_eq!(
            dialog.windows_environment(),
            [
                (MODE, "multiple".to_owned()),
                (TITLE, "Pick'; Remove-Item C:\\ #".to_owned()),
                (DIRECTORY, r"C:\Users\me".to_owned()),
            ]
        );
        assert_eq!(
            FileDialog::new("x").save().windows_environment()[0],
            (MODE, "save".to_owned())
        );
        assert_eq!(
            FileDialog::new("x").save().pick_directory().windows_environment()[0],
            (MODE, "directory".to_owned())
        );
        assert!(
            !SCRIPT.contains("Invoke-Expression"),
            "the variables are only read, never run"
        );
    }

    #[test]
    fn the_script_travels_as_base64_of_utf16() {
        assert_eq!(encoded("a"), "YQA=");
        assert_eq!(encoded("ab"), "YQBiAA==");
        assert_eq!(encoded("abc"), "YQBiAGMA");
        assert_eq!(encoded("ż"), "fAE=");
    }
}
