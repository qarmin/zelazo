//! A theme file the window loads again when it or a file it extends changes on disk, to try a theme out in the running
//! application. The files' modification times and sizes are looked at twice a second: no file notification library,
//! and nothing worth measuring spent.

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use zelazo_ir::Diagnostics;
use zelazo_theme::ThemeChoice;

const EVERY: Duration = Duration::from_millis(500);

pub(crate) type Reloaded = Result<ThemeChoice, Diagnostics>;

/// Calls `tell` with the theme loaded again after each change of the file or of a file it extends, until `tell` says
/// no one listens. A file that fails to load keeps the files of its last good load watched.
pub(crate) fn watch(path: PathBuf, tell: impl Fn(Reloaded) -> bool + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("zelazo-theme-file".to_owned())
        .spawn(move || {
            let mut files = zelazo_theme::load_file(&path).map_or_else(|_| vec![path.clone()], |loaded| loaded.files);
            let mut seen = stamps(&files);
            loop {
                std::thread::sleep(EVERY);
                let now = stamps(&files);
                if now.first().is_none_or(Option::is_none) || now == seen {
                    continue;
                }
                let reloaded = zelazo_theme::load_file(&path).map(|loaded| {
                    files = loaded.files;
                    loaded.choice
                });
                seen = stamps(&files);
                if !tell(reloaded) {
                    return;
                }
            }
        });
    if let Err(error) = spawned {
        log::warn!("no thread to watch the theme file: {error}");
    }
}

fn stamps(files: &[PathBuf]) -> Vec<Option<(SystemTime, u64)>> {
    files.iter().map(|file| stamp(file)).collect()
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_changed_file_is_loaded_again_and_a_broken_one_reports_its_problems() {
        let folder = std::env::temp_dir().join(format!("zelazo-theme-watch-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("brand.toml");
        std::fs::write(&path, "format = 1\nname = \"one\"\nextends = \"dark\"\n").unwrap();
        let (sender, heard) = mpsc::channel();
        watch(path.clone(), move |reloaded| sender.send(reloaded).is_ok());
        std::thread::sleep(EVERY * 2);
        std::fs::write(&path, "format = 1\nname = \"second\"\nextends = \"light\"\n").unwrap();
        let reloaded = heard.recv_timeout(EVERY * 6).unwrap().unwrap();
        assert_eq!(reloaded.pick(None).name, "second");
        std::fs::write(&path, "format = 1\nname = \"a broken one\"\nextends = \"sepia\"\n").unwrap();
        heard.recv_timeout(EVERY * 6).unwrap().unwrap_err();
        drop(heard);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_change_of_a_file_the_theme_extends_loads_the_theme_again() {
        let folder = std::env::temp_dir().join(format!("zelazo-theme-watch-base-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let base = folder.join("base.toml");
        std::fs::write(&base, "format = 1\nname = \"base\"\nextends = \"dark\"\n").unwrap();
        let path = folder.join("brand.toml");
        std::fs::write(&path, "format = 1\nname = \"brand\"\nextends = \"base.toml\"\n").unwrap();
        let (sender, heard) = mpsc::channel();
        watch(path, move |reloaded| sender.send(reloaded).is_ok());
        std::thread::sleep(EVERY * 2);
        std::fs::write(
            &base,
            "format = 1\nname = \"base\"\nextends = \"light\"\n[color]\naccent = \"#123456\"\n",
        )
        .unwrap();
        let reloaded = heard.recv_timeout(EVERY * 6).unwrap().unwrap();
        let theme = reloaded.pick(None);
        assert_eq!(theme.name, "brand");
        assert_eq!(
            theme.color(&zelazo_ir::tokens::color::ACCENT.into()),
            Ok(zelazo_theme::Color::rgb(0x12, 0x34, 0x56))
        );
        drop(heard);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
