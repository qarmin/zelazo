//! Walking a directory tree into a flat list of files, and the made-up listing tests and pictures use.

use std::{
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// Larger trees are cut here, so a scan of `/` cannot eat the memory.
pub const MAX_ENTRIES: usize = 2_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Relative to the scanned directory, with `/` between parts.
    pub path: String,
    pub size: u64,
    /// The extension, or empty.
    pub kind: String,
    /// Seconds since 1970, 0 when the system does not say.
    pub modified: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub entries: Vec<Entry>,
    /// Directories and files that could not be read.
    pub unreadable: usize,
    pub truncated: bool,
}

fn kind_of(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => extension.to_lowercase(),
        _ => String::new(),
    }
}

/// Every file under `root`; symbolic links are not followed, so a loop cannot trap the walk.
pub fn scan(root: &Path) -> Listing {
    let mut listing = Listing::default();
    let mut pending: Vec<(PathBuf, String)> = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = pending.pop() {
        let Ok(children) = std::fs::read_dir(&dir) else {
            listing.unreadable += 1;
            continue;
        };
        for child in children {
            let Ok(child) = child else {
                listing.unreadable += 1;
                continue;
            };
            let name = child.file_name().to_string_lossy().into_owned();
            let path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let Ok(meta) = child.metadata() else {
                listing.unreadable += 1;
                continue;
            };
            if meta.is_dir() {
                pending.push((child.path(), path));
            } else if meta.is_file() {
                if listing.entries.len() >= MAX_ENTRIES {
                    listing.truncated = true;
                    return listing;
                }
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |since| since.as_secs());
                listing.entries.push(Entry {
                    kind: kind_of(&name),
                    path,
                    size: meta.len(),
                    modified,
                });
            }
        }
    }
    listing
}

/// `count` files that look like a project tree, the same on every run.
pub fn synthetic(count: usize) -> Listing {
    const KINDS: [&str; 6] = ["rs", "toml", "md", "png", "json", ""];
    const DIRS: [&str; 5] = ["src", "src/widgets", "tests", "docs", "assets/icons"];
    let entries = (0..count)
        .map(|index| {
            let kind = KINDS.get(index % KINDS.len()).copied().unwrap_or_default();
            let dir = DIRS.get((index / 7) % DIRS.len()).copied().unwrap_or_default();
            let name = if kind.is_empty() {
                format!("{dir}/FILE_{index:07}")
            } else {
                format!("{dir}/file_{index:07}.{kind}")
            };
            Entry {
                path: name,
                size: (index as u64 * 7919) % 5_000_000,
                kind: kind.to_owned(),
                modified: 1_700_000_000 + (index as u64 * 3_571) % 50_000_000,
            }
        })
        .collect();
    Listing {
        entries,
        unreadable: 0,
        truncated: false,
    }
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS.get(unit).copied().unwrap_or("TB"))
}

/// `YYYY-MM-DD HH:MM` in UTC, from the civil-from-days algorithm (no calendar crate needed).
pub fn utc_time(seconds: u64) -> String {
    if seconds == 0 {
        return String::new();
    }
    let days = (seconds / 86_400) as i64;
    let (hour, minute) = ((seconds % 86_400) / 3_600, (seconds % 3_600) / 60);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_times_read_like_a_file_manager() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(utc_time(0), "");
        assert_eq!(utc_time(1_700_000_000), "2023-11-14 22:13");
        assert_eq!(utc_time(951_782_400), "2000-02-29 00:00");
    }

    #[test]
    fn kinds_come_from_the_extension_but_not_from_a_leading_dot() {
        assert_eq!(kind_of("Main.RS"), "rs");
        assert_eq!(kind_of(".gitignore"), "");
        assert_eq!(kind_of("Makefile"), "");
    }
}
