//! The application's own fonts for a window: embedded in the binary, read from a file or from a directory, so a
//! machine without the system font a text needs still shows it.

use std::{
    ffi::OsStr,
    fmt,
    path::{Path, PathBuf},
};

use zelazo_test::HarnessCore;

pub const FONTS_ENV: &str = "ZELAZO_FONTS";
const FONT_EXTENSIONS: [&str; 4] = ["ttf", "otf", "ttc", "otc"];

/// Where one font (or a collection) comes from.
#[derive(Clone, PartialEq, Eq)]
pub enum FontSource {
    /// Compiled into the binary, e.g. `include_bytes!("NotoSansCJK.ttc")`.
    Bytes(&'static [u8]),
    /// Read when the window opens.
    File(PathBuf),
    /// Every `.ttf`, `.otf`, `.ttc` and `.otc` file of the directory and the ones inside it, in the order of their paths.
    Dir(PathBuf),
}

impl fmt::Debug for FontSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bytes(bytes) => write!(f, "Bytes({} bytes)", bytes.len()),
            Self::File(path) => write!(f, "File({})", path.display()),
            Self::Dir(path) => write!(f, "Dir({})", path.display()),
        }
    }
}

impl FontSource {
    /// A path from the environment or a command line: a directory is `Dir`, anything else `File`.
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        if path.is_dir() {
            Self::Dir(path)
        } else {
            Self::File(path)
        }
    }

    fn read(&self) -> Vec<(String, std::io::Result<Vec<u8>>)> {
        match self {
            Self::Bytes(bytes) => vec![("embedded font".to_owned(), Ok(bytes.to_vec()))],
            Self::File(path) => vec![(path.display().to_string(), std::fs::read(path))],
            Self::Dir(path) => match font_files(path) {
                Err(error) => vec![(path.display().to_string(), Err(error))],
                Ok(files) if files.is_empty() => {
                    let error = std::io::Error::new(std::io::ErrorKind::NotFound, "no font files in this directory");
                    vec![(path.display().to_string(), Err(error))]
                }
                Ok(files) => files
                    .into_iter()
                    .map(|file| (file.display().to_string(), std::fs::read(&file)))
                    .collect(),
            },
        }
    }
}

/// Follows links to files but not to directories, which could lead back to where they stand.
fn font_files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut inner = vec![dir.to_path_buf()];
    while let Some(next) = inner.pop() {
        let entries = match std::fs::read_dir(&next) {
            Ok(entries) => entries,
            Err(error) if next == dir => return Err(error),
            Err(error) => {
                log::warn!("fonts of {} not looked at: {error}", next.display());
                continue;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                inner.push(path);
            } else if is_font_file(&path) {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn is_font_file(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ext| FONT_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(ext)))
}

/// The sources named by `ZELAZO_FONTS` (paths separated like `PATH`).
pub fn sources_from_env(value: Option<&OsStr>) -> Vec<FontSource> {
    value
        .map(|value| std::env::split_paths(value).filter(|path| !path.as_os_str().is_empty()))
        .into_iter()
        .flatten()
        .map(FontSource::from_path)
        .collect()
}

/// Adds the fonts `ZELAZO_FONTS` names, as a window does, so that a run without a window shows the same texts.
pub fn load_from_env(harness: &mut HarnessCore) {
    let sources = sources_from_env(std::env::var_os(FONTS_ENV).as_deref());
    load(harness, &sources);
}

/// Adds the fonts to the harness; one that cannot be read or is no font is logged and skipped. Returns how many loaded.
pub fn load(harness: &mut HarnessCore, sources: &[FontSource]) -> usize {
    let mut loaded = 0;
    for source in sources {
        for (name, data) in source.read() {
            let added = data
                .map_err(|error| error.to_string())
                .and_then(|data| harness.add_font(data).map_err(|error| error.to_string()));
            match added {
                Ok(families) => {
                    loaded += 1;
                    log::debug!("font {name}: {}", families.join(", "));
                }
                Err(error) => log::warn!("font {name} not loaded: {error}"),
            }
        }
    }
    loaded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_directory_lists_only_font_files_in_name_order() {
        let dir = std::env::temp_dir().join(format!("zelazo-fonts-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("noto")).unwrap();
        for name in ["b.TTF", "a.otf", "c.txt", "noto/n.ttc"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let names: Vec<_> = font_files(&dir)
            .unwrap()
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["a.otf", "b.TTF", "n.ttc"]);
    }

    #[test]
    fn the_environment_splits_like_path_and_skips_empty_parts() {
        let value = std::env::join_paths(["/nonexistent/a.ttf", "", "/nonexistent/b.otf"]).unwrap();
        let sources = sources_from_env(Some(&value));
        assert_eq!(
            sources,
            [
                FontSource::File("/nonexistent/a.ttf".into()),
                FontSource::File("/nonexistent/b.otf".into())
            ]
        );
    }
}
