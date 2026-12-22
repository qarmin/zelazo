//! Files on the clipboard and the formats file managers put them there in: `text/uri-list` (everyone),
//! `x-special/gnome-copied-files` (Nautilus, Nemo, Caja, Thunar, `PCManFM`: copy or cut) and
//! `application/x-kde-cutselection` (Dolphin: "1" when cut).

use std::path::{Path, PathBuf};

pub const URI_LIST_MIME: &str = "text/uri-list";
pub const GNOME_FILES_MIME: &str = "x-special/gnome-copied-files";
pub const KDE_CUT_MIME: &str = "application/x-kde-cutselection";
const FILE_URI_PREFIX: &str = "file://";
const GNOME_COPY: &str = "copy";
const GNOME_CUT: &str = "cut";
const KDE_CUT: &str = "1";

/// What a paste does with the files on the clipboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClipboardAction {
    #[default]
    Copy,
    /// The files move: the place they were cut from no longer has them after the paste.
    Cut,
}

/// The files on the clipboard; empty when it holds none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardFiles {
    pub files: Vec<PathBuf>,
    pub action: ClipboardAction,
}

impl ClipboardFiles {
    pub fn new(files: Vec<PathBuf>, action: ClipboardAction) -> Self {
        Self { files, action }
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// `text/uri-list`: one URI per line, each ended by CR LF.
    pub fn uri_list(&self) -> String {
        self.files.iter().map(|file| uri_of_path(file) + "\r\n").collect()
    }

    /// `x-special/gnome-copied-files`: `copy` or `cut`, then one URI per line.
    pub fn gnome(&self) -> String {
        let action = match self.action {
            ClipboardAction::Copy => GNOME_COPY,
            ClipboardAction::Cut => GNOME_CUT,
        };
        let mut text = action.to_owned();
        for file in &self.files {
            text.push('\n');
            text.push_str(&uri_of_path(file));
        }
        text
    }

    /// The paths one per line, for a paste into a text field.
    pub fn text(&self) -> String {
        let lines: Vec<String> = self
            .files
            .iter()
            .map(|file| file.to_string_lossy().into_owned())
            .collect();
        lines.join("\n")
    }

    /// `application/x-kde-cutselection`, offered only for a cut.
    pub fn kde_cut(&self) -> Option<&'static str> {
        (self.action == ClipboardAction::Cut).then_some(KDE_CUT)
    }

    /// Reads `x-special/gnome-copied-files`; `None` when the first line is neither `copy` nor `cut`.
    pub fn from_gnome(bytes: &[u8]) -> Option<Self> {
        let text = String::from_utf8_lossy(bytes);
        let mut lines = text.lines();
        let action = match lines.next()?.trim() {
            GNOME_COPY => ClipboardAction::Copy,
            GNOME_CUT => ClipboardAction::Cut,
            _ => return None,
        };
        let files = lines.filter_map(|line| path_of_uri(line.trim())).collect();
        Some(Self { files, action })
    }

    /// Reads `text/uri-list` (comments and URIs other than `file://` are left out), with the KDE cut mark if any.
    pub fn from_uri_list(bytes: &[u8], kde_cut: Option<&[u8]>) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let files = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.starts_with('#'))
            .filter_map(path_of_uri)
            .collect();
        let cut = kde_cut.is_some_and(|mark| mark.trim_ascii() == KDE_CUT.as_bytes());
        Self {
            files,
            action: if cut {
                ClipboardAction::Cut
            } else {
                ClipboardAction::Copy
            },
        }
    }
}

/// The path of a `file://` URI (with or without a host), its escapes decoded; `None` for another scheme.
pub fn path_of_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix(FILE_URI_PREFIX)?;
    // `file://host/path`: the path starts at the first slash after the host (usually empty or localhost).
    let encoded = rest.get(rest.find('/')?..)?;
    Some(path_from_bytes(&percent_decode(encoded)))
}

/// A `file://` URI of an absolute path, every byte other than unreserved ones and `/` escaped.
pub fn uri_of_path(path: &Path) -> String {
    let mut uri = String::from(FILE_URI_PREFIX);
    for &byte in path_bytes(path).iter() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~') {
            uri.push(char::from(byte));
        } else {
            uri.push('%');
            for nibble in [byte >> 4, byte & 0xF] {
                uri.push(char::from_digit(u32::from(nibble), 16).map_or('0', |digit| digit.to_ascii_uppercase()));
            }
        }
    }
    uri
}

#[cfg(unix)]
fn path_bytes(path: &Path) -> std::borrow::Cow<'_, [u8]> {
    use std::os::unix::ffi::OsStrExt;
    std::borrow::Cow::Borrowed(path.as_os_str().as_bytes())
}

#[cfg(not(unix))]
fn path_bytes(path: &Path) -> std::borrow::Cow<'_, [u8]> {
    std::borrow::Cow::Owned(path.to_string_lossy().replace('\\', "/").into_bytes())
}

#[cfg(unix)]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_vec(bytes.to_vec()))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

pub(crate) fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let hex = bytes
            .get(index + 1..index + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        if let (b'%', Some(escaped)) = (byte, hex) {
            decoded.push(escaped);
            index += 3;
        } else {
            decoded.push(byte);
            index += 1;
        }
    }
    decoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> ClipboardFiles {
        ClipboardFiles::new(
            vec![PathBuf::from("/home/a b/\u{17c}.txt"), PathBuf::from("/tmp/x#1")],
            ClipboardAction::Cut,
        )
    }

    #[test]
    fn a_cut_is_written_in_every_format_and_read_back() {
        let cut = files();
        assert_eq!(cut.uri_list(), "file:///home/a%20b/%C5%BC.txt\r\nfile:///tmp/x%231\r\n");
        assert_eq!(cut.gnome(), "cut\nfile:///home/a%20b/%C5%BC.txt\nfile:///tmp/x%231");
        assert_eq!(cut.kde_cut(), Some("1"));
        assert_eq!(ClipboardFiles::from_gnome(cut.gnome().as_bytes()), Some(cut.clone()));
        assert_eq!(
            ClipboardFiles::from_uri_list(cut.uri_list().as_bytes(), Some(b"1")),
            cut
        );
        let copy = ClipboardFiles::from_uri_list(cut.uri_list().as_bytes(), None);
        assert_eq!((copy.action, copy.files), (ClipboardAction::Copy, cut.files));
    }

    #[test]
    fn other_schemes_comments_hosts_and_bad_headers() {
        let list = b"# a comment\r\nhttps://example.com/x\r\nfile://localhost/etc/hosts\r\n";
        assert_eq!(
            ClipboardFiles::from_uri_list(list, None).files,
            vec![PathBuf::from("/etc/hosts")]
        );
        assert_eq!(ClipboardFiles::from_gnome(b"move\nfile:///a"), None);
        let copied = ClipboardFiles::from_gnome(b"copy\nfile:///a\n").unwrap();
        assert_eq!(
            (copied.action, copied.files),
            (ClipboardAction::Copy, vec![PathBuf::from("/a")])
        );
    }

    #[test]
    fn a_stray_percent_stays_as_it_is() {
        assert_eq!(percent_decode("100%"), b"100%");
        assert_eq!(percent_decode("%zz"), b"%zz");
    }
}
