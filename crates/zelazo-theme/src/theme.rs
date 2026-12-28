use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use zelazo_ir::{
    Code, DataValue, Diagnostic, Diagnostics, NodePath, Style, Token,
    tokens::{short_name, typography},
};

use crate::{
    color::Color,
    file::{FORMAT_VERSION, Motion, Scheme, Typography},
    raster::TextRaster,
    token::{Category, is_valid_name, parse_token},
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
}

/// The ring drawn around the node with the keyboard focus: `width` pixels wide, its middle `offset` pixels out from
/// the edge of the node's box (on the edge at 0), its corners following the node's. M3, a 3px ring 2px out: 3 and 3.5.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FocusRingLook {
    pub width: f32,
    pub offset: f32,
}

impl Default for FocusRingLook {
    fn default() -> Self {
        Self {
            width: 2.0,
            offset: 0.0,
        }
    }
}

impl FocusRingLook {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands over a reference"
    )]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Every token resolved to a concrete value; this is what widgets read and what `tokens.json` snapshots contain.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Theme {
    pub format: u32,
    pub name: String,
    pub scheme: Scheme,
    pub default_motion: String,
    pub text_raster: TextRaster,
    #[serde(skip_serializing_if = "FocusRingLook::is_default")]
    pub focus_ring: FocusRingLook,
    pub color: BTreeMap<String, Color>,
    pub space: BTreeMap<String, f32>,
    pub radius: BTreeMap<String, f32>,
    pub elevation: BTreeMap<String, Shadow>,
    #[serde(rename = "type")]
    pub typography: BTreeMap<String, Typography>,
    pub motion: BTreeMap<String, Motion>,
    /// How much larger than written the `type.*` tokens are, for whoever sizes a box by the text in it.
    #[serde(skip)]
    pub text_scale: TextScale,
    /// The themes subtrees name, laid over this one (`ViewCx::themed`).
    #[serde(skip)]
    pub nested: crate::Nested,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedStyle {
    pub fill: Option<Color>,
    pub foreground: Option<Color>,
    pub border: Option<Color>,
    pub radius: Option<f32>,
    pub elevation: Option<Shadow>,
    pub typography: Option<Typography>,
    pub motion: Motion,
}

impl Theme {
    /// The theme with every motion token jumping instead of moving: what a user who asked the system for reduced
    /// motion gets.
    #[must_use]
    pub fn without_motion(mut self) -> Self {
        for motion in self.motion.values_mut() {
            *motion = Motion::None;
        }
        self
    }

    /// The theme with every `type.*` token's size, line height and letter spacing times `scale`: what a user who
    /// asked the system for larger text gets, apart from the zoom of the whole interface.
    #[must_use]
    pub fn with_text_scale(mut self, scale: TextScale) -> Self {
        if scale == TextScale::ONE {
            return self;
        }
        for typography in self.typography.values_mut() {
            typography.size *= scale.0;
            typography.line_height *= scale.0;
            typography.letter_spacing *= scale.0;
        }
        self.text_scale = TextScale(self.text_scale.0 * scale.0);
        self
    }

    /// How much taller the user's larger text made a line of `type.body`; 0 for text at its own size or smaller.
    pub fn line_growth(&self) -> f32 {
        if self.text_scale <= TextScale::ONE {
            return 0.0;
        }
        let line = (self.typography.get(short_name(typography::BODY))).map_or(0.0, |body| body.line_height);
        (line - line / self.text_scale.0).round()
    }

    /// `size` as much larger as the user's larger text, in even pixels, so that what was centred stays so.
    pub fn beside_text(&self, size: f32) -> f32 {
        if self.text_scale <= TextScale::ONE {
            return size;
        }
        size + (size * (self.text_scale.0 - 1.0) / 2.0).ceil() * 2.0
    }

    pub const fn format() -> u32 {
        FORMAT_VERSION
    }

    /// A `color.*` token, or a literal `#rgb`, `#rrggbb` or `#rrggbbaa`: content such as a picked color or a chart
    /// series has its own color, the theme's are for everything else. A suffix `/NN` takes NN percent of the
    /// color's opacity (`color.accent/25`), so a translucent shade of a theme color needs no token of its own.
    pub fn color(&self, token: &Token) -> Result<Color, Diagnostic> {
        if let Some(color) = Self::defined(&self.color, token, Category::Color) {
            return Ok(*color);
        }
        if let Some((base, percent)) = token.as_str().rsplit_once('/') {
            let invalid = || {
                Diagnostic::new(
                    Code::InvalidColor,
                    format!("the opacity in {} is not a percent from 0 to 100", token.as_str()),
                )
                .with("token", DataValue::Text(token.as_str().to_owned()))
            };
            let percent: u8 = percent.parse().ok().filter(|p| *p <= 100).ok_or_else(invalid)?;
            let color = self.color(&Token::from(base))?;
            return Ok(Color {
                a: (u16::from(color.a) * u16::from(percent) / 100) as u8,
                ..color
            });
        }
        if token.as_str().starts_with('#') {
            return Color::parse(token.as_str()).map_err(|error| {
                Diagnostic::new(Code::InvalidColor, error.to_string())
                    .with("token", DataValue::Text(token.as_str().to_owned()))
            });
        }
        self.lookup(&self.color, token, Category::Color).copied()
    }

    /// `color` of a token the theme may leave out, as an optional variant or look: `None` where `color` fails,
    /// without building its diagnostic, which looks for the closest name among all the theme's colors.
    pub fn optional_color(&self, token: &Token) -> Option<Color> {
        if let Some(color) = Self::defined(&self.color, token, Category::Color) {
            return Some(*color);
        }
        let derived = token.as_str().contains('/') || token.as_str().starts_with('#');
        derived.then(|| self.color(token).ok()).flatten()
    }

    /// `space` of a token the theme may leave out, without building the diagnostic of a missing one.
    pub fn optional_space(&self, token: &Token) -> Option<f32> {
        Self::defined(&self.space, token, Category::Space).copied()
    }

    /// `motion` of a token the theme may leave out, without building the diagnostic of a missing one.
    pub fn optional_motion(&self, token: &Token) -> Option<Motion> {
        Self::defined(&self.motion, token, Category::Motion).copied()
    }

    pub fn space(&self, token: &Token) -> Result<f32, Diagnostic> {
        self.lookup(&self.space, token, Category::Space).copied()
    }

    /// A `radius.*` token, or a literal number of pixels (`"6"`, `"2.5"`) where a design gives the radius itself.
    pub fn radius(&self, token: &Token) -> Result<f32, Diagnostic> {
        if let Some(radius) = Self::defined(&self.radius, token, Category::Radius) {
            return Ok(*radius);
        }
        if token.as_str().starts_with(|first: char| first.is_ascii_digit())
            && let Ok(pixels) = token.as_str().parse::<f32>()
            && pixels.is_finite()
        {
            return Ok(pixels);
        }
        self.lookup(&self.radius, token, Category::Radius).copied()
    }

    pub fn elevation(&self, token: &Token) -> Result<Shadow, Diagnostic> {
        self.lookup(&self.elevation, token, Category::Elevation).copied()
    }

    pub fn typography(&self, token: &Token) -> Result<Typography, Diagnostic> {
        self.lookup(&self.typography, token, Category::Type).cloned()
    }

    pub fn motion(&self, token: &Token) -> Result<Motion, Diagnostic> {
        self.lookup(&self.motion, token, Category::Motion).copied()
    }

    /// The motion used when a style names none; a validated theme always defines it.
    pub fn default_motion(&self) -> Motion {
        self.motion.get(&self.default_motion).copied().unwrap_or(Motion::None)
    }

    /// Resolves every token of `style`; a token that cannot be resolved becomes a diagnostic and `None`, never a panic.
    pub fn resolve(&self, style: &Style, node: Option<&NodePath>) -> (ResolvedStyle, Diagnostics) {
        let mut found = Diagnostics::default();
        let resolved = ResolvedStyle {
            fill: style
                .fill
                .as_ref()
                .and_then(|token| take(self.color(token), node, &mut found)),
            foreground: style
                .foreground
                .as_ref()
                .and_then(|token| take(self.color(token), node, &mut found)),
            border: style
                .border
                .as_ref()
                .and_then(|token| take(self.color(token), node, &mut found)),
            radius: style
                .radius
                .as_ref()
                .and_then(|token| take(self.radius(token), node, &mut found)),
            elevation: style
                .effects
                .elevation
                .as_ref()
                .and_then(|token| take(self.elevation(token), node, &mut found)),
            typography: style
                .typography
                .as_ref()
                .and_then(|token| take(self.typography(token), node, &mut found)),
            motion: style
                .effects
                .motion
                .as_ref()
                .and_then(|token| take(self.motion(token), node, &mut found))
                .unwrap_or_else(|| self.default_motion()),
        };
        (resolved, found)
    }

    fn lookup<'a, T>(
        &self,
        map: &'a BTreeMap<String, T>,
        token: &Token,
        wanted: Category,
    ) -> Result<&'a T, Diagnostic> {
        if let Some(value) = Self::defined(map, token, wanted) {
            return Ok(value);
        }
        let reference = parse_token(token)?;
        if reference.category != wanted {
            let message = format!(
                "token {token:?} is a {} token but a {} token is needed here",
                reference.category.prefix(),
                wanted.prefix()
            );
            return Err(Diagnostic::new(Code::WrongTokenCategory, message)
                .hint(format!("use a `{}.*` token", wanted.prefix()))
                .with("token", DataValue::Text(token.as_str().to_owned())));
        }
        map.get(reference.name)
            .ok_or_else(|| self.unknown(token, wanted, reference.name, map.keys()))
    }

    /// The value of a well-formed token the theme defines, without building the diagnostics of the slow path.
    fn defined<'a, T>(map: &'a BTreeMap<String, T>, token: &Token, wanted: Category) -> Option<&'a T> {
        let name = token.as_str().strip_prefix(wanted.prefix())?.strip_prefix('.')?;
        if is_valid_name(name) { map.get(name) } else { None }
    }

    fn unknown<'k>(
        &self,
        token: &Token,
        category: Category,
        name: &str,
        known: impl Iterator<Item = &'k String>,
    ) -> Diagnostic {
        let message = format!("token {token:?} is not defined by the theme {:?}", self.name);
        let closest = known
            .map(|candidate| (strsim::levenshtein(candidate, name), candidate))
            .min();
        let hint = match closest {
            Some((distance, candidate)) if distance <= 2 => {
                format!("did you mean `{}.{candidate}`?", category.prefix())
            }
            _ => format!("define it in the `[{}]` table of the theme file", category.prefix()),
        };
        Diagnostic::new(Code::UnknownToken, message)
            .hint(hint)
            .with("token", DataValue::Text(token.as_str().to_owned()))
    }
}

fn take<T>(result: Result<T, Diagnostic>, node: Option<&NodePath>, found: &mut Diagnostics) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(diagnostic) => {
            found.push(match node {
                Some(path) => diagnostic.at(path),
                None => diagnostic,
            });
            None
        }
    }
}

/// How much larger than the theme says text is drawn, from [`TextScale::MIN`] to [`TextScale::MAX`].
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct TextScale(f32);

impl TextScale {
    pub const ONE: Self = Self(1.0);
    pub const MIN: f32 = 0.5;
    pub const MAX: f32 = 3.0;

    /// `None` for a scale that is not a finite number; one outside the range is brought into it.
    pub fn new(scale: f32) -> Option<Self> {
        scale.is_finite().then(|| Self(scale.clamp(Self::MIN, Self::MAX)))
    }

    pub fn get(self) -> f32 {
        self.0
    }
}

impl Default for TextScale {
    fn default() -> Self {
        Self::ONE
    }
}
