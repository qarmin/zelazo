//! Where log lines come from: a made-up service that logs at a steady rate, or a file that is read as it grows.

use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    pub const ALL: [Self; 4] = [Self::Debug, Self::Info, Self::Warn, Self::Error];

    pub fn name(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }

    /// The level a line states, the way most loggers write it; lines that state none count as info.
    pub fn of(text: &str) -> Self {
        let head = text.get(..text.len().min(64)).unwrap_or(text);
        [Self::Error, Self::Warn, Self::Debug]
            .into_iter()
            .find(|level| head.contains(level.name()))
            .unwrap_or(Self::Info)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub level: Level,
    pub text: String,
}

impl Line {
    pub fn new(text: String) -> Self {
        Self {
            level: Level::of(&text),
            text,
        }
    }
}

/// The source and how far it has been read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Feed {
    /// `per_tick` made-up lines each time, numbered from `next`.
    Synthetic { next: u64, per_tick: u64 },
    /// New bytes after `offset`; a partial last line waits in `pending` for its end.
    File {
        path: PathBuf,
        offset: u64,
        pending: String,
    },
}

/// How often a live feed is read.
pub const TICK: Duration = Duration::from_millis(100);

const WORDS: [&str; 8] = [
    "request", "cache", "session", "upload", "query", "worker", "socket", "token",
];

/// Line `n` of the made-up service: the same on every run.
pub fn synthetic_line(n: u64) -> String {
    let level = match n % 23 {
        0 => Level::Error,
        5 | 11 => Level::Warn,
        3 | 7 | 13 | 17 | 19 => Level::Debug,
        _ => Level::Info,
    };
    let word = WORDS.get((n % WORDS.len() as u64) as usize).copied().unwrap_or("event");
    let (seconds, millis) = (n / 10, (n % 10) * 100);
    format!(
        "{:02}:{:02}:{:02}.{millis:03} {:<5} {word} #{n} took {} ms",
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60,
        level.name(),
        (n * 37) % 900
    )
}

impl Feed {
    /// Reads what arrived since the last call and returns it with the feed moved on. Errors of a file become one line
    /// that says so, so a vanished log is visible instead of silent.
    pub fn read(self) -> (Vec<Line>, Self) {
        match self {
            Self::Synthetic { next, per_tick } => {
                let lines = (next..next + per_tick).map(|n| Line::new(synthetic_line(n))).collect();
                (
                    lines,
                    Self::Synthetic {
                        next: next + per_tick,
                        per_tick,
                    },
                )
            }
            Self::File {
                path,
                offset,
                mut pending,
            } => {
                let mut bytes = Vec::new();
                let read = std::fs::File::open(&path).and_then(|mut file| {
                    let length = file.metadata()?.len();
                    // A file that got shorter was rotated or truncated: start over.
                    let from = if length < offset { 0 } else { offset };
                    file.seek(SeekFrom::Start(from))?;
                    std::io::BufReader::new(file).read_to_end(&mut bytes)?;
                    Ok(from)
                });
                let from = match read {
                    Ok(from) => from,
                    Err(error) => {
                        let line = Line {
                            level: Level::Error,
                            text: format!("cannot read {}: {error}", path.display()),
                        };
                        return (vec![line], Self::File { path, offset, pending });
                    }
                };
                pending.push_str(&String::from_utf8_lossy(&bytes));
                let complete = pending.rfind('\n').map_or(0, |end| end + 1);
                let rest = pending.split_off(complete);
                let lines = pending.lines().map(|text| Line::new(text.to_owned())).collect();
                (
                    lines,
                    Self::File {
                        path,
                        offset: from + bytes.len() as u64,
                        pending: rest,
                    },
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_come_from_the_start_of_the_line() {
        assert_eq!(Level::of("12:00 ERROR disk full"), Level::Error);
        assert_eq!(Level::of("[WARN] slow"), Level::Warn);
        assert_eq!(Level::of("plain text"), Level::Info);
        assert_eq!(Level::of(&synthetic_line(0)), Level::Error);
        assert_eq!(Level::of(&synthetic_line(5)), Level::Warn);
    }

    #[test]
    fn a_file_is_read_as_it_grows_and_a_partial_line_waits_for_its_end() {
        let path = std::env::temp_dir().join(format!("zelazo-log-feed-{}.log", std::process::id()));
        std::fs::write(&path, "one\ntwo\nthr").unwrap();
        let feed = Feed::File {
            path: path.clone(),
            offset: 0,
            pending: String::new(),
        };
        let (lines, feed) = feed.read();
        assert_eq!(
            lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
            ["one", "two"]
        );
        std::fs::write(&path, "one\ntwo\nthree\nWARN four\n").unwrap();
        let (lines, feed) = feed.read();
        assert_eq!(
            lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
            ["three", "WARN four"]
        );
        assert_eq!(lines[1].level, Level::Warn);
        std::fs::write(&path, "new\n").unwrap();
        let (lines, _) = feed.read();
        assert_eq!(
            lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
            ["new"],
            "truncated: from the start"
        );
        std::fs::remove_file(&path).unwrap();
    }
}
