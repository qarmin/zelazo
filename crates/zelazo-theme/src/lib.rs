mod accent;
mod assemble;
mod choice;
mod color;
mod colors;
mod compose;
mod controls;
mod feature;
mod file;
mod nested;
mod oklch;
mod parts;
mod raster;
mod required;
mod theme;
mod token;

use std::sync::LazyLock;

pub use assemble::Loaded;
pub use choice::ThemeChoice;
pub use color::{Color, ColorError};
pub use compose::{Base, LoadedChoice, SchemeVariant, load_choice, load_file};
pub use controls::ControlSizes;
pub use feature::{FontFeature, InvalidFeature};
pub use file::{Curve, ElevationDef, FORMAT_VERSION, FontFamily, Motion, Scheme, ThemeFile, Typography};
pub use nested::Nested;
pub use parts::TypePart;
pub use raster::{AdvanceStep, Lift, TextAdvances, TextCoverage, TextHinting, TextPosition, TextRaster};
pub use required::{CONTRAST_PAIRS, REQUIRED};
pub use theme::{FocusRingLook, ResolvedStyle, Shadow, TextScale, Theme};
pub use token::{Category, TokenRef, is_valid_name, parse_token};
use zelazo_ir::{Diagnostic, Diagnostics};

const DARK_TOML: &str = include_str!("../themes/dark.toml");
const LIGHT_TOML: &str = include_str!("../themes/light.toml");
const NEON_TOML: &str = include_str!("../themes/neon.toml");
const HIGH_CONTRAST_TOML: &str = include_str!("../themes/high_contrast.toml");

zelazo_ir::named_enum! {
    /// The themes every application has, by the names the command lines, the control protocol and `extends` in a
    /// theme file take.
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Builtin: "built-in theme" {
        Dark => "dark",
        Light => "light",
        Neon => "neon",
        HighContrast => "high_contrast",
    }
}

static DARK: LazyLock<Theme> = LazyLock::new(|| {
    load(DARK_TOML)
        .expect("the built-in dark theme is valid, a test covers it")
        .theme
});
static LIGHT: LazyLock<Theme> = LazyLock::new(|| {
    load(LIGHT_TOML)
        .expect("the built-in light theme is valid, a test covers it")
        .theme
});
static NEON: LazyLock<Theme> = LazyLock::new(|| {
    load(NEON_TOML)
        .expect("the built-in neon theme is valid, a test covers it")
        .theme
});
static HIGH_CONTRAST: LazyLock<Theme> = LazyLock::new(|| {
    load(HIGH_CONTRAST_TOML)
        .expect("the built-in high contrast theme is valid, a test covers it")
        .theme
});

/// Parses one theme written by a person, applies `extends` of a built-in theme and validates the result; a file that
/// extends other files or holds a light and dark pair loads with [`load_file`] or [`load_choice`].
pub fn load(text: &str) -> Result<Loaded, Diagnostics> {
    let file = ThemeFile::from_toml(text).map_err(single)?;
    compose::not_a_pair(&file).map_err(single)?;
    let merged = compose::resolve(file, None, &mut compose::Chain::default()).map_err(single)?;
    assemble::assemble(merged)
}

pub(crate) fn builtin_file(base: Builtin) -> Result<ThemeFile, Diagnostic> {
    ThemeFile::from_toml(match base {
        Builtin::Dark => DARK_TOML,
        Builtin::Light => LIGHT_TOML,
        Builtin::Neon => NEON_TOML,
        Builtin::HighContrast => HIGH_CONTRAST_TOML,
    })
}

fn single(diagnostic: Diagnostic) -> Diagnostics {
    let mut all = Diagnostics::default();
    all.push(diagnostic);
    all
}

impl Theme {
    pub fn dark() -> Self {
        DARK.clone()
    }

    pub fn light() -> Self {
        LIGHT.clone()
    }

    pub fn neon() -> Self {
        NEON.clone()
    }

    /// White on black with a yellow accent, every text pair above 7:1, a 3 px focus ring and no shadows.
    pub fn high_contrast() -> Self {
        HIGH_CONTRAST.clone()
    }

    pub fn builtin(which: Builtin) -> Self {
        match which {
            Builtin::Dark => Self::dark(),
            Builtin::Light => Self::light(),
            Builtin::Neon => Self::neon(),
            Builtin::HighContrast => Self::high_contrast(),
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}
