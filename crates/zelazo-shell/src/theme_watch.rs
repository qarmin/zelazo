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
/// A file that did not change for this long is written whole: an editor that empties it first is not read half way.
const SETTLED: Duration = Duration::from_millis(100);

type Stamps = Vec<Option<(SystemTime, u64)>>;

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
                if stamps(&files) == seen {
                    continue;
                }
                let now = settled(&files);
                if now.first().is_none_or(Option::is_none) || now == seen {
                    continue;
                }
                // Taken before the load, so that a write during it is a change again.
                seen = now;
                let reloaded = zelazo_theme::load_file(&path).map(|loaded| {
                    if files != loaded.files {
                        files = loaded.files;
                        seen = stamps(&files);
                    }
                    loaded.choice
                });
                if !tell(reloaded) {
                    return;
                }
            }
        });
    if let Err(error) = spawned {
        log::warn!("no thread to watch the theme file: {error}");
    }
}

fn settled(files: &[PathBuf]) -> Stamps {
    let mut last = stamps(files);
    loop {
        std::thread::sleep(SETTLED);
        let now = stamps(files);
        if now == last {
            return now;
        }
        last = now;
    }
}

fn stamps(files: &[PathBuf]) -> Stamps {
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
        assert_eq!(reloaded.pick(None, false).name, "second");
        std::fs::write(&path, "format = 1\nname = \"a broken one\"\nextends = \"sepia\"\n").unwrap();
        heard.recv_timeout(EVERY * 6).unwrap().unwrap_err();
        drop(heard);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_file_emptied_before_it_is_written_is_loaded_once_whole() {
        let folder = std::env::temp_dir().join(format!("zelazo-theme-watch-slow-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("brand.toml");
        std::fs::write(&path, "format = 1\nname = \"one\"\nextends = \"dark\"\n").unwrap();
        let (sender, heard) = mpsc::channel();
        watch(path.clone(), move |reloaded| sender.send(reloaded).is_ok());
        std::thread::sleep(EVERY * 2);
        let text = "format = 1\nname = \"slow\"\nextends = \"light\"\n";
        for end in (0..text.len()).step_by(4).chain([text.len()]) {
            std::fs::write(&path, text.as_bytes().get(..end).unwrap()).unwrap();
            std::thread::sleep(SETTLED / 10);
        }
        let reloaded = heard.recv_timeout(EVERY * 6).unwrap().unwrap();
        assert_eq!(reloaded.pick(None, false).name, "slow");
        assert!(heard.recv_timeout(EVERY * 2).is_err(), "loaded once");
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
        let theme = reloaded.pick(None, false);
        assert_eq!(theme.name, "brand");
        assert_eq!(
            theme.color(&zelazo_ir::tokens::color::ACCENT.into()),
            Ok(zelazo_theme::Color::rgb(0x12, 0x34, 0x56))
        );
        drop(heard);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
