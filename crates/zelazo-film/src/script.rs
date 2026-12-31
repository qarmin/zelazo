//! The film script: a TOML file that says which variants of an application to shoot, what happens to them and when,
//! and which films to make of it. Steps are either the generic actions every application understands or actions of
//! the application's own, told apart by the name in `action`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, de::DeserializeOwned};

use crate::FilmError;

pub const SCRIPT_FORMAT: u32 = 1;
const DEFAULT_FPS: u32 = 60;
const MAX_FPS: u32 = 120;
const DEFAULT_HOLD_MS: u64 = 1000;
const MAX_SCALE: u32 = 4;
/// The id of the only variant of a script that names none.
pub const MAIN_VARIANT: &str = "main";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScript {
    format: u32,
    #[serde(default = "default_fps")]
    fps: u32,
    size: Option<[u32; 2]>,
    #[serde(default = "default_hold")]
    hold_ms: u64,
    #[serde(default)]
    cursor: bool,
    #[serde(default, rename = "variant")]
    variants: Vec<RawVariant>,
    #[serde(rename = "film")]
    films: Vec<Film>,
    #[serde(default, rename = "step")]
    steps: Vec<toml::Table>,
}

const fn default_fps() -> u32 {
    DEFAULT_FPS
}

const fn default_hold() -> u64 {
    DEFAULT_HOLD_MS
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawVariant {
    id: String,
    #[serde(default)]
    label: String,
    setup: Option<toml::Value>,
}

/// One version of the application the script shoots, built by the production from `setup`.
#[derive(Debug)]
pub struct Variant<V> {
    pub id: String,
    pub label: String,
    pub setup: Option<V>,
}

/// How the shots of the variants are put into one film.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// Every variant side by side in one film, `columns` per row.
    #[default]
    Grid,
    /// One film per variant, `<stem>-<id>.<ext>`.
    Each,
}

/// The part of the window a film shows: a node by its key, as it lies when the film starts, or a rectangle
/// `[x, y, width, height]` in pixels.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Crop {
    Node(String),
    Rect([u32; 4]),
}

/// One film to make of the shots.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Film {
    pub file: PathBuf,
    #[serde(default)]
    pub layout: Layout,
    pub columns: Option<u32>,
    pub crop: Option<Crop>,
    /// Every pixel drawn as a square this many pixels wide, nearest neighbour: a small part of the window made big.
    #[serde(default = "one")]
    pub scale: u32,
    /// The ids of the variants this film shows, all when empty.
    #[serde(default)]
    pub variants: Vec<String>,
}

const fn one() -> u32 {
    1
}

/// The actions every application understands.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Generic {
    /// The text under the film from now on; an empty one hides it.
    Caption { text: String },
    /// A click on the node with the key `target`.
    Press { target: String },
    /// `text` typed into the node with the key `target`.
    Type { target: String, text: String },
    /// The text of the field with the key `target` replaced by `text`.
    Replace { target: String, text: String },
    /// A key pressed, written as in a menu (`Ctrl+A`, `Enter`, `F5`); the focused node gets it.
    Key {
        #[serde(deserialize_with = "chord")]
        chord: zelazo_app::KeyChord,
    },
    /// A wheel turned over the node with the key `target`, in pixels.
    Scroll {
        target: String,
        #[serde(default)]
        dx: f32,
        #[serde(default)]
        dy: f32,
    },
}

const GENERIC_ACTIONS: [&str; 6] = ["caption", "press", "type", "replace", "key", "scroll"];

fn chord<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<zelazo_app::KeyChord, D::Error> {
    let text = String::deserialize(deserializer)?;
    text.parse().map_err(serde::de::Error::custom)
}

#[derive(Debug)]
pub enum Action<A> {
    Generic(Generic),
    App(A),
}

#[derive(Debug)]
pub struct Step<A> {
    pub at_ms: u64,
    pub action: Action<A>,
}

/// A script read and checked: steps in time order, the films' variants known.
#[derive(Debug)]
pub struct Script<V, A> {
    pub fps: u32,
    pub size: Option<(u32, u32)>,
    pub duration_ms: u64,
    pub cursor: bool,
    pub variants: Vec<Variant<V>>,
    pub films: Vec<Film>,
    pub steps: Vec<Step<A>>,
}

impl<V: DeserializeOwned, A: DeserializeOwned> Script<V, A> {
    pub fn read(path: &Path) -> Result<Self, FilmError> {
        let text = std::fs::read_to_string(path).map_err(|error| FilmError::Read(path.to_owned(), error))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, FilmError> {
        let raw: RawScript = toml::from_str(text).map_err(|error| FilmError::Script(error.to_string()))?;
        if raw.format != SCRIPT_FORMAT {
            return Err(FilmError::Script(format!(
                "format {} is not {SCRIPT_FORMAT}, the one this build reads",
                raw.format
            )));
        }
        if !(1..=MAX_FPS).contains(&raw.fps) {
            return Err(FilmError::Script(format!(
                "fps {} is not between 1 and {MAX_FPS}",
                raw.fps
            )));
        }
        let variants = variants(raw.variants)?;
        check_films(&raw.films, &variants)?;
        let steps = steps(raw.steps)?;
        let last = steps.last().map_or(0, |step| step.at_ms);
        Ok(Self {
            fps: raw.fps,
            size: raw.size.map(Into::into),
            duration_ms: last + raw.hold_ms,
            cursor: raw.cursor,
            variants,
            films: raw.films,
            steps,
        })
    }
}

impl<V, A> Script<V, A> {
    /// How many frames each film has: one at 0 ms and one every `1000 / fps` up to the end.
    pub fn frame_count(&self) -> u64 {
        self.duration_ms * u64::from(self.fps) / 1000 + 1
    }

    pub fn frame_ms(&self, frame: u64) -> u64 {
        (frame * 1000 + u64::from(self.fps) / 2) / u64::from(self.fps)
    }

    /// The indexes into `variants` a film shows.
    pub fn shown(&self, film: &Film) -> Vec<usize> {
        if film.variants.is_empty() {
            return (0..self.variants.len()).collect();
        }
        film.variants
            .iter()
            .filter_map(|id| self.variants.iter().position(|variant| variant.id == *id))
            .collect()
    }

    /// The caption a film shows at `ms`: the text of the last caption step at or before it.
    pub fn caption_at(&self, ms: u64) -> &str {
        self.steps
            .iter()
            .take_while(|step| step.at_ms <= ms)
            .filter_map(|step| match &step.action {
                Action::Generic(Generic::Caption { text }) => Some(text.as_str()),
                _ => None,
            })
            .last()
            .unwrap_or_default()
    }

    pub fn has_captions(&self) -> bool {
        self.steps
            .iter()
            .any(|step| matches!(step.action, Action::Generic(Generic::Caption { .. })))
    }
}

fn variants<V: DeserializeOwned>(raw: Vec<RawVariant>) -> Result<Vec<Variant<V>>, FilmError> {
    if raw.is_empty() {
        return Ok(vec![Variant {
            id: MAIN_VARIANT.to_owned(),
            label: String::new(),
            setup: None,
        }]);
    }
    let mut variants: Vec<Variant<V>> = Vec::with_capacity(raw.len());
    for variant in raw {
        if variant.id.is_empty() || variants.iter().any(|known| known.id == variant.id) {
            return Err(FilmError::Script(format!(
                "variant id {:?} is empty or used twice",
                variant.id
            )));
        }
        let setup = variant
            .setup
            .map(toml::Value::try_into)
            .transpose()
            .map_err(|error| FilmError::Script(format!("variant {:?}: setup: {error}", variant.id)))?;
        variants.push(Variant {
            id: variant.id,
            label: variant.label,
            setup,
        });
    }
    Ok(variants)
}

fn check_films<V>(films: &[Film], variants: &[Variant<V>]) -> Result<(), FilmError> {
    if films.is_empty() {
        return Err(FilmError::Script("the script makes no [[film]]".to_owned()));
    }
    for film in films {
        let name = film.file.display();
        if !(1..=MAX_SCALE).contains(&film.scale) {
            return Err(FilmError::Script(format!(
                "film {name}: scale {} is not between 1 and {MAX_SCALE}",
                film.scale
            )));
        }
        if film.columns == Some(0) {
            return Err(FilmError::Script(format!("film {name}: columns must be at least 1")));
        }
        if let Some(unknown) = film
            .variants
            .iter()
            .find(|id| !variants.iter().any(|variant| variant.id == **id))
        {
            return Err(FilmError::Script(format!("film {name}: no variant {unknown:?}")));
        }
        if let Some(Crop::Rect([_, _, 0, _] | [_, _, _, 0])) = film.crop {
            return Err(FilmError::Script(format!("film {name}: the crop is empty")));
        }
    }
    Ok(())
}

fn steps<A: DeserializeOwned>(raw: Vec<toml::Table>) -> Result<Vec<Step<A>>, FilmError> {
    let mut steps = Vec::with_capacity(raw.len());
    let mut previous = 0;
    for (index, mut table) in raw.into_iter().enumerate() {
        let wrong = |message: String| FilmError::Step { index, message };
        let at_ms = match table.remove("at_ms") {
            Some(toml::Value::Integer(at)) => u64::try_from(at).map_err(|_| wrong("at_ms is negative".to_owned()))?,
            _ => return Err(wrong("at_ms must be a whole number of milliseconds".to_owned())),
        };
        if at_ms < previous {
            return Err(wrong(format!(
                "at_ms {at_ms} comes before the step above it ({previous})"
            )));
        }
        previous = at_ms;
        let generic = match table.get("action") {
            Some(toml::Value::String(name)) => GENERIC_ACTIONS.contains(&name.as_str()),
            _ => return Err(wrong("action must name what the step does".to_owned())),
        };
        let value = toml::Value::Table(table);
        let action = if generic {
            Action::Generic(value.try_into().map_err(|error| wrong(error.to_string()))?)
        } else {
            Action::App(value.try_into().map_err(|error| wrong(error.to_string()))?)
        };
        steps.push(Step { at_ms, action });
    }
    Ok(steps)
}

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;
