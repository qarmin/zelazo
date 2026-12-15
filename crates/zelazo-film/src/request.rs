//! `--film SCRIPT` and the options that go with it, for the command line of an application.

use std::path::PathBuf;

zelazo_ir::named_enum! {
    /// The options of a film; each but `--film` needs it.
    pub enum FilmFlag: "option" {
        Film => "--film",
        Out => "--film-out",
        Check => "--film-check",
        Frames => "--film-frames",
        At => "--film-at",
    }
}

/// What a film run does with its script.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FilmTask {
    /// Every film of the script as a video file.
    #[default]
    Render,
    /// Only the script read and its steps carried out, no frame drawn: what an author runs after each edit.
    Check,
    /// Pictures of every film as PNG files at `at` milliseconds, every second when empty.
    Frames { at: Vec<u64> },
}

/// What `--film SCRIPT [--film-out DIR] [--film-check | --film-frames [--film-at MS,MS...]]` asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilmRequest {
    pub script: Option<PathBuf>,
    /// Where the films go: `tmp/films/<script stem>` when not given.
    pub out: Option<PathBuf>,
    pub task: FilmTask,
    check: bool,
    frames: bool,
    at: Vec<u64>,
}

impl FilmRequest {
    /// Takes `arg` and its value when it is an option of a film; an error says what is wrong with the value.
    pub fn take(&mut self, arg: &str, rest: &mut impl Iterator<Item = String>) -> Result<bool, String> {
        let Ok(flag) = arg.parse::<FilmFlag>() else {
            return Ok(false);
        };
        let mut value = || rest.next().ok_or_else(|| format!("{arg} needs a value"));
        match flag {
            FilmFlag::Film => self.script = Some(PathBuf::from(value()?)),
            FilmFlag::Out => self.out = Some(PathBuf::from(value()?)),
            FilmFlag::Check => self.check = true,
            FilmFlag::Frames => self.frames = true,
            FilmFlag::At => {
                self.at = value()?
                    .split(',')
                    .map(|ms| {
                        ms.trim()
                            .parse()
                            .map_err(|_| format!("{arg}: {ms:?} is not milliseconds"))
                    })
                    .collect::<Result<_, _>>()?;
            }
        }
        self.task = match (self.check, self.frames) {
            (true, _) => FilmTask::Check,
            (false, true) => FilmTask::Frames { at: self.at.clone() },
            (false, false) => FilmTask::Render,
        };
        Ok(true)
    }

    pub fn given(&self) -> bool {
        *self != Self::default()
    }

    /// The script, or what is wrong with the options given without one or together.
    pub fn script(&self) -> Result<&std::path::Path, String> {
        if self.check && self.frames {
            return Err("--film-check and --film-frames do not go together".to_owned());
        }
        if !self.at.is_empty() && !self.frames {
            return Err("--film-at goes with --film-frames".to_owned());
        }
        self.script
            .as_deref()
            .ok_or_else(|| "the --film-* options go with --film SCRIPT".to_owned())
    }

    pub fn out_dir(&self, script: &std::path::Path) -> PathBuf {
        self.out.clone().unwrap_or_else(|| {
            let stem = script.file_stem().unwrap_or_default();
            PathBuf::from("tmp").join("films").join(stem)
        })
    }
}
