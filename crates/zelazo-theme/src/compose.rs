//! Theme files that build on others: `extends` of a built-in theme or of another file, and a light and a dark
//! variant in one file, which load as a [`ThemeChoice`] the system's dark mode setting picks from.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use zelazo_ir::{Code, Diagnostic, Diagnostics};

use crate::{
    Builtin, Loaded, ThemeChoice, assemble, builtin_file,
    file::{ElevationDef, Motion, Scheme, ThemeFile, Typography},
};

/// How long a chain of files extending files may be.
const MAX_DEPTH: usize = 16;

/// What `extends` names: a built-in theme by its name, or a file by a path ending in `.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Base {
    Builtin(Builtin),
    File(PathBuf),
}

impl TryFrom<String> for Base {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        if text.ends_with(".toml") {
            return Ok(Self::File(PathBuf::from(text)));
        }
        text.parse()
            .map(Self::Builtin)
            .map_err(|error: zelazo_ir::UnknownName| format!("{error}, or a path to a .toml file"))
    }
}

impl From<Base> for String {
    fn from(base: Base) -> Self {
        match base {
            Base::Builtin(which) => which.as_str().to_owned(),
            Base::File(path) => path.to_string_lossy().into_owned(),
        }
    }
}

/// The `[light]`, `[dark]` or `[high_contrast]` table of a file with the first two: what that variant builds on and the
/// tokens it sets.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchemeVariant {
    /// The name of the file when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The built-in theme of the variant's name when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<Base>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub color: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub space: BTreeMap<String, f32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub radius: BTreeMap<String, f32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub elevation: BTreeMap<String, ElevationDef>,
    #[serde(default, rename = "type", skip_serializing_if = "BTreeMap::is_empty")]
    pub typography: BTreeMap<String, Typography>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub motion: BTreeMap<String, Motion>,
}

/// A theme file loaded as one theme or as a light and dark pair, with what is worth a look but not fatal.
#[derive(Debug)]
pub struct LoadedChoice {
    pub choice: ThemeChoice,
    pub warnings: Diagnostics,
    /// Every file the theme was read from: the file itself first, then the files it extends, all the way down.
    pub files: Vec<PathBuf>,
}

/// The files being extended right now (to find a cycle) and every file read so far.
#[derive(Default)]
pub(crate) struct Chain {
    open: Vec<PathBuf>,
    read: Vec<PathBuf>,
}

/// Parses a theme file, which may be a light and dark pair; `dir` is where files it extends are found (none for a text
/// that comes from no file, which can then extend only built-in themes).
pub fn load_choice(text: &str, dir: Option<&Path>) -> Result<LoadedChoice, Diagnostics> {
    let file = ThemeFile::from_toml(text).map_err(single)?;
    let mut chain = Chain::default();
    match (file.light.clone(), file.dark.clone()) {
        (None, None) if file.high_contrast.is_none() => {
            let loaded = assemble::assemble(resolve(file, dir, &mut chain).map_err(single)?)?;
            Ok(LoadedChoice {
                choice: loaded.theme.into(),
                warnings: loaded.warnings,
                files: chain.read,
            })
        }
        (Some(light), Some(dark)) => {
            if file.extends.is_some() {
                let message = "a file with light and dark variants names `extends` in each variant";
                return Err(single(Diagnostic::new(Code::MalformedTheme, message).hint(
                    "move `extends` into `[light]` and `[dark]`, or leave it out for the built-in ones",
                )));
            }
            let light = variant(&file, *light, Builtin::Light, dir, &mut chain)?;
            let dark = variant(&file, *dark, Builtin::Dark, dir, &mut chain)?;
            let mut warnings = light.warnings;
            warnings.extend(dark.warnings);
            let mut choice = ThemeChoice::system(light.theme, dark.theme);
            if let Some(high_contrast) = file.high_contrast.clone() {
                let loaded = variant(&file, *high_contrast, Builtin::HighContrast, dir, &mut chain)?;
                warnings.extend(loaded.warnings);
                choice = choice.with_high_contrast(loaded.theme);
            }
            Ok(LoadedChoice {
                choice,
                warnings,
                files: chain.read,
            })
        }
        _ => Err(single(
            Diagnostic::new(Code::MalformedTheme, "the file has not both `[light]` and `[dark]`")
                .hint("give both, or no variant and set `scheme`"),
        )),
    }
}

/// Reads a theme file from disk; files it extends are found next to it.
pub fn load_file(path: &Path) -> Result<LoadedChoice, Diagnostics> {
    let text = read(path).map_err(single)?;
    let mut loaded = load_choice(&text, path.parent())?;
    loaded.files.insert(0, path.to_path_buf());
    Ok(loaded)
}

fn variant(
    shared: &ThemeFile,
    own: SchemeVariant,
    builtin: Builtin,
    dir: Option<&Path>,
    chain: &mut Chain,
) -> Result<Loaded, Diagnostics> {
    let base = own.extends.clone().unwrap_or(Base::Builtin(builtin));
    let scheme = match builtin {
        Builtin::Light => Some(Scheme::Light),
        Builtin::Dark => Some(Scheme::Dark),
        Builtin::Neon | Builtin::HighContrast => None,
    };
    let base = base_file(&base, dir, chain).map_err(single)?;
    let shared = ThemeFile {
        light: None,
        dark: None,
        high_contrast: None,
        ..shared.clone()
    };
    let own = ThemeFile {
        format: shared.format,
        name: own.name.unwrap_or_else(|| shared.name.clone()),
        extends: None,
        scheme,
        default_motion: None,
        text_hinting: None,
        text_coverage: None,
        text_advances: None,
        text_position: None,
        focus_ring_width: None,
        focus_ring_offset: None,
        shades: Vec::new(),
        stale_states: Vec::new(),
        color: own.color,
        space: own.space,
        radius: own.radius,
        elevation: own.elevation,
        typography: own.typography,
        motion: own.motion,
        light: None,
        dark: None,
        high_contrast: None,
    };
    assemble::assemble(ThemeFile::merge(ThemeFile::merge(base, shared), own))
}

/// `file` with what it extends under it, all the way down.
pub(crate) fn resolve(file: ThemeFile, dir: Option<&Path>, chain: &mut Chain) -> Result<ThemeFile, Diagnostic> {
    match file.extends.clone() {
        None => Ok(file),
        Some(base) => Ok(ThemeFile::merge(base_file(&base, dir, chain)?, file)),
    }
}

fn base_file(base: &Base, dir: Option<&Path>, chain: &mut Chain) -> Result<ThemeFile, Diagnostic> {
    let relative = match base {
        Base::Builtin(which) => return builtin_file(*which),
        Base::File(relative) => relative,
    };
    let Some(dir) = dir else {
        let message = format!("the theme extends {} but was read from no file", relative.display());
        return Err(Diagnostic::new(Code::ThemeFileUnreadable, message)
            .hint("load it with `load_file`, so the files it extends are found next to it"));
    };
    let path = dir.join(relative);
    let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
    if chain.open.contains(&canonical) || chain.open.len() >= MAX_DEPTH {
        let names: Vec<String> = chain.open.iter().map(|path| path.display().to_string()).collect();
        let message = format!(
            "theme files extend each other in a cycle: {} -> {}",
            names.join(" -> "),
            path.display()
        );
        return Err(Diagnostic::new(Code::ThemeExtendsCycle, message));
    }
    chain.open.push(canonical);
    if !chain.read.contains(&path) {
        chain.read.push(path.clone());
    }
    let file = ThemeFile::from_toml(&read(&path)?).map_err(|problem| {
        let message = format!("{}: {}", path.display(), problem.message);
        Diagnostic { message, ..problem }
    })?;
    if has_variants(&file) {
        let message = format!("{} has light and dark variants and cannot be extended", path.display());
        return Err(Diagnostic::new(Code::MalformedTheme, message));
    }
    let resolved = resolve(file, path.parent(), chain);
    chain.open.pop();
    resolved
}

fn read(path: &Path) -> Result<String, Diagnostic> {
    std::fs::read_to_string(path).map_err(|error| {
        Diagnostic::new(
            Code::ThemeFileUnreadable,
            format!("cannot read {}: {error}", path.display()),
        )
    })
}

fn single(diagnostic: Diagnostic) -> Diagnostics {
    let mut all = Diagnostics::default();
    all.push(diagnostic);
    all
}

fn has_variants(file: &ThemeFile) -> bool {
    file.light.is_some() || file.dark.is_some() || file.high_contrast.is_some()
}

/// The theme a single-theme loader gives for a file that is a pair: none, with a hint.
pub(crate) fn not_a_pair(file: &ThemeFile) -> Result<(), Diagnostic> {
    if !has_variants(file) {
        return Ok(());
    }
    Err(Diagnostic::new(
        Code::MalformedTheme,
        "the file has light and dark variants, not one theme",
    )
    .hint("load it with `load_choice` or `load_file`"))
}
