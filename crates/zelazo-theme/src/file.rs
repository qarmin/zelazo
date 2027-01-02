use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use zelazo_ir::{Code, DataValue, Diagnostic};

use crate::{
    FontFeature,
    compose::{Base, SchemeVariant},
    raster::{TextAdvances, TextCoverage, TextHinting, TextPosition},
};

pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scheme {
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum FontFamily {
    Sans,
    Mono,
    Named(String),
}

impl From<String> for FontFamily {
    fn from(name: String) -> Self {
        match name.as_str() {
            "sans" => Self::Sans,
            "mono" => Self::Mono,
            _ => Self::Named(name),
        }
    }
}

impl From<FontFamily> for String {
    fn from(family: FontFamily) -> Self {
        match family {
            FontFamily::Sans => "sans".to_owned(),
            FontFamily::Mono => "mono".to_owned(),
            FontFamily::Named(name) => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Typography {
    pub family: FontFamily,
    pub size: f32,
    #[serde(default = "default_weight")]
    pub weight: u16,
    pub line_height: f32,
    #[serde(default)]
    pub letter_spacing: f32,
    /// Asks for the family's italic face; a family without one gets its upright face slanted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    /// What the font does besides its usual forms: `["tnum", "-liga"]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<FontFeature>,
    /// Set for every token by the theme's `text_advances`.
    #[serde(default, skip_serializing_if = "TextAdvances::is_fractional")]
    pub advances: TextAdvances,
    /// Parts of the one text this sets that have another face or size; a token of a theme has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<crate::TypePart>,
}

fn default_weight() -> u16 {
    400
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Curve {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Motion {
    None,
    Ease { duration_ms: u32, curve: Curve },
    Spring { stiffness: f32, damping: f32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElevationDef {
    #[serde(default)]
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    #[serde(default)]
    pub spread: f32,
    pub color: String,
}

/// The theme as written by a person. Colors are text because they may be `@color.name` aliases.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeFile {
    pub format: u32,
    pub name: String,
    /// A built-in theme or a `.toml` file (relative to this one) whose tokens this file overrides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<Base>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheme: Option<Scheme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_motion: Option<String>,
    /// Without it glyphs are hinted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_hinting: Option<TextHinting>,
    /// Without it the scheme decides (`TextCoverage::of_scheme`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_coverage: Option<TextCoverage>,
    /// Without it glyphs stand on quarter pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_position: Option<TextPosition>,
    /// Without it each type token keeps its own (fractional unless it names one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_advances: Option<TextAdvances>,
    /// The width of the focus ring; 2px when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_ring_width: Option<f32>,
    /// How far out of the edge of the focused node's box the middle of the focus ring lies; 0 when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_ring_offset: Option<f32>,
    /// Colors whose `-hover`, `-pressed`, `_weak` and `_strong` shades are derived from them in OKLCH, replacing the
    /// ones a base theme wrote by hand, so a theme that changes `accent` gets hover and pressed colors to match.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shades: Vec<String>,
    /// State colors (`accent-pressed`) that an overlay left as the base theme had them although it changed their seed
    /// (`accent`); found by `merge`, reported by `assemble`.
    #[serde(skip)]
    pub stale_states: Vec<String>,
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
    /// With `dark`, the file is a pair: the tokens above are shared and each variant adds its own over them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<Box<SchemeVariant>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark: Option<Box<SchemeVariant>>,
    /// A third variant of such a pair, shown while the system shows high contrast; an empty table is the built-in one
    /// under the shared tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_contrast: Option<Box<SchemeVariant>>,
}

#[derive(Deserialize)]
struct Header {
    format: Option<u32>,
}

const STATE_SUFFIXES: [&str; 4] = ["-hover", "-pressed", "-selected", "-disabled"];

impl ThemeFile {
    /// The version is read before the full schema so that a newer file reports its version, not an unknown key; the
    /// text is parsed once for both.
    pub fn from_toml(text: &str) -> Result<Self, Diagnostic> {
        let parsed = toml::de::DeTable::parse(text).map_err(|error| malformed(text, &error))?;
        let header = Header::deserialize(toml::de::Deserializer::from(parsed.clone()))
            .map_err(|error| malformed(text, &error))?;
        match header.format {
            Some(FORMAT_VERSION) => {}
            Some(found) => {
                let message =
                    format!("theme format {found} is not supported, this build reads format {FORMAT_VERSION}");
                return Err(
                    Diagnostic::new(Code::UnsupportedThemeFormat, message).with("found", DataValue::Int(found.into()))
                );
            }
            None => {
                let message = "the theme has no `format` key";
                return Err(
                    Diagnostic::new(Code::UnsupportedThemeFormat, message).hint("start the file with `format = 1`")
                );
            }
        }
        Self::deserialize(toml::de::Deserializer::from(parsed)).map_err(|error| malformed(text, &error))
    }

    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    /// Tokens of `overlay` replace the ones of `base`; scalar settings of `overlay` win when present.
    pub fn merge(mut base: Self, overlay: Self) -> Self {
        let newly_stale = stale_states(&base, &overlay);
        base.name = overlay.name;
        base.extends = None;
        base.scheme = overlay.scheme.or(base.scheme);
        base.default_motion = overlay.default_motion.or(base.default_motion);
        base.text_hinting = overlay.text_hinting.or(base.text_hinting);
        base.text_coverage = overlay.text_coverage.or(base.text_coverage);
        base.text_advances = overlay.text_advances.or(base.text_advances);
        base.text_position = overlay.text_position.or(base.text_position);
        base.focus_ring_width = overlay.focus_ring_width.or(base.focus_ring_width);
        base.focus_ring_offset = overlay.focus_ring_offset.or(base.focus_ring_offset);
        for seed in &overlay.shades {
            if !base.shades.contains(seed) {
                base.shades.push(seed.clone());
            }
        }
        base.stale_states.extend(newly_stale);
        base.stale_states.extend(overlay.stale_states.iter().cloned());
        base.color.extend(overlay.color);
        base.space.extend(overlay.space);
        base.radius.extend(overlay.radius);
        base.elevation.extend(overlay.elevation);
        base.typography.extend(overlay.typography);
        base.motion.extend(overlay.motion);
        base
    }
}

/// The state colors of seeds that `overlay` changes without deriving or overriding them; one that is an alias of
/// another color (`@color.surface_variant`) follows that color, so it is not stale.
fn stale_states(base: &ThemeFile, overlay: &ThemeFile) -> Vec<String> {
    let derived = |seed: &str| base.shades.iter().chain(&overlay.shades).any(|shaded| shaded == seed);
    let mut stale = Vec::new();
    for (seed, value) in &overlay.color {
        if base.color.get(seed).is_none_or(|old| old == value) || derived(seed) {
            continue;
        }
        for suffix in STATE_SUFFIXES {
            let variant = format!("{seed}{suffix}");
            let literal = base.color.get(&variant).is_some_and(|value| !value.starts_with('@'));
            if literal && !overlay.color.contains_key(&variant) {
                stale.push(variant);
            }
        }
    }
    stale
}

fn malformed(text: &str, error: &toml::de::Error) -> Diagnostic {
    let diagnostic = Diagnostic::new(Code::MalformedTheme, error.message().to_owned());
    match error.span() {
        Some(span) => {
            let (line, column) = line_and_column(text, span.start);
            diagnostic
                .with("line", DataValue::Int(line))
                .with("column", DataValue::Int(column))
        }
        None => diagnostic,
    }
}

fn line_and_column(text: &str, offset: usize) -> (i64, i64) {
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |last| last.chars().count()) + 1;
    (
        i64::try_from(line).unwrap_or(i64::MAX),
        i64::try_from(column).unwrap_or(i64::MAX),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = "format = 1\nname = \"x\"\nscheme = \"dark\"\n";

    #[test]
    fn minimal_file_parses_with_empty_tables() {
        let file = ThemeFile::from_toml(MINIMAL).unwrap();
        assert_eq!(file.name, "x");
        assert_eq!(file.scheme, Some(Scheme::Dark));
        assert!(file.color.is_empty() && file.extends.is_none());
    }

    #[test]
    fn integers_are_accepted_where_numbers_are_expected_and_defaults_apply() {
        let text = format!("{MINIMAL}[type.body]\nfamily = \"sans\"\nsize = 14\nline_height = 20\n[space]\nmd = 12\n");
        let file = ThemeFile::from_toml(&text).unwrap();
        let body = &file.typography["body"];
        assert_eq!((body.size.to_bits(), body.weight), (14.0f32.to_bits(), 400));
        assert_eq!(file.space["md"].to_bits(), 12.0f32.to_bits());
    }

    #[test]
    fn font_families_map_known_names() {
        assert_eq!(FontFamily::from("mono".to_owned()), FontFamily::Mono);
        assert_eq!(
            FontFamily::from("Inter".to_owned()),
            FontFamily::Named("Inter".to_owned())
        );
        assert_eq!(String::from(FontFamily::Sans), "sans");
    }

    #[test]
    fn version_problems_are_reported_before_schema_problems() {
        let newer = ThemeFile::from_toml("format = 2\nbrand_new_key = true\n").unwrap_err();
        assert_eq!(newer.code, Code::UnsupportedThemeFormat);
        let missing = ThemeFile::from_toml("name = \"x\"\n").unwrap_err();
        assert_eq!(missing.code, Code::UnsupportedThemeFormat);
        assert!(missing.hint.is_some());
    }

    #[test]
    fn syntax_and_schema_errors_carry_a_position() {
        let broken = ThemeFile::from_toml("format = 1\nname = \n").unwrap_err();
        assert_eq!(broken.code, Code::MalformedTheme);
        assert_eq!(broken.data["line"], DataValue::Int(2));
        let typo = ThemeFile::from_toml(&format!("{MINIMAL}colour = 1\n")).unwrap_err();
        assert_eq!(typo.code, Code::MalformedTheme);
        assert!(typo.message.contains("colour"), "{}", typo.message);
        assert_eq!(typo.data["line"], DataValue::Int(4));
    }

    #[test]
    fn merge_overlays_tokens_and_keeps_the_rest() {
        let base = ThemeFile::from_toml(&format!("{MINIMAL}[color]\na = \"#000\"\nb = \"#111\"\n")).unwrap();
        let overlay =
            ThemeFile::from_toml("format = 1\nname = \"y\"\nextends = \"dark\"\n[color]\nb = \"#222\"\nc = \"#333\"\n")
                .unwrap();
        let merged = ThemeFile::merge(base, overlay);
        assert_eq!(merged.name, "y");
        assert_eq!(merged.scheme, Some(Scheme::Dark));
        assert!(merged.extends.is_none());
        assert_eq!(
            merged.color.values().map(String::as_str).collect::<Vec<_>>(),
            ["#000", "#222", "#333"]
        );
    }

    #[test]
    fn toml_round_trips() {
        let file = ThemeFile::from_toml(&format!(
            "{MINIMAL}[color]\na = \"#000\"\n[motion.quick]\nkind = \"ease\"\nduration_ms = 100\ncurve = \"ease_out\"\n"
        ))
        .unwrap();
        assert_eq!(ThemeFile::from_toml(&file.to_toml().unwrap()).unwrap(), file);
    }
}
