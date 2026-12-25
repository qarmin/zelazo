use serde::{Deserialize, Serialize};

use crate::file::Scheme;

/// How the share of a pixel a glyph covers becomes the opacity its color is blended with. Blending happens on sRGB
/// values, so with coverage taken as it is light text on a dark ground looks thinner than dark text on a light one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextCoverage {
    /// Opacity is the coverage: right for dark text on a light ground.
    #[default]
    Linear,
    /// Opacity is `2c - c^2`: edges of light text on a dark ground get as full as dark text on a light one gets
    /// them (egui's dark mode default, close to a gamma of 0.5 but sharper).
    Fuller,
    /// That share of the way from `Linear` to `Fuller` (`c + t (c - c^2)`), for matching another renderer's text
    /// weight: Chrome's light text on a dark ground lies about halfway. Theme file: `text_coverage = { lifted = 50 }`.
    Lifted(Lift),
}

/// A share in percent strictly between 0 and 100: the two ends are `Linear` and `Fuller`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Lift(u8);

impl Lift {
    pub const fn new(percent: u8) -> Option<Self> {
        if percent > 0 && percent < 100 {
            Some(Self(percent))
        } else {
            None
        }
    }

    pub const fn percent(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Lift {
    type Error = String;

    fn try_from(percent: u8) -> Result<Self, String> {
        Self::new(percent).ok_or_else(|| format!("a lift of {percent}%: 0 is `linear`, 100 is `fuller`, 1-99 between"))
    }
}

impl From<Lift> for u8 {
    fn from(lift: Lift) -> Self {
        lift.0
    }
}

/// Whether glyph outlines are fitted to the pixel grid before they are filled. Glyphs keep their advances either way,
/// so hinting never moves a line or a caret.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextHinting {
    /// The outlines as the font draws them.
    Off,
    /// The font's own instructions, or the automatic hinter for a font without them, tuned for anti-aliasing
    /// (`FreeType`'s and egui's default): stems and the tops and bottoms of letters land on whole pixels.
    #[default]
    Smooth,
}

/// Where a glyph's origin is drawn across: on the nearest quarter pixel (`GLYPH_STEPS` of `zelazo-text`), even glyph
/// spacing as egui and `FreeType` with subpixel positioning set it, or on the nearest whole pixel as Chrome on Linux
/// (`FreeType` without subpixel positioning) draws, also for a text box placed at a fraction of a pixel. Down, glyphs
/// stand on whole pixels either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextPosition {
    #[default]
    Quarter,
    Whole,
}

impl TextPosition {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands over a reference"
    )]
    pub fn is_quarter(&self) -> bool {
        *self == Self::Quarter
    }

    /// How many places a pixel has across.
    pub const fn steps(self) -> u32 {
        match self {
            Self::Quarter => 4,
            Self::Whole => 1,
        }
    }
}

/// Where glyphs of a line stand along it. Layout, measuring, carets and both renderers read the same positions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAdvances {
    /// The shaped advances as they are.
    #[default]
    Fractional,
    /// Each glyph's own advance and its kerning rounded to whole pixels on their own, letter spacing added as it
    /// is: how Chrome on Linux (`FreeType` without subpixel positioning) sets text.
    Pixel,
    /// `Pixel` of a text drawn at another scale: whole multiples of what one pixel of layout became, so its glyphs
    /// stand where the text was measured and its caret goes.
    Stepped(AdvanceStep),
}

/// How many pixels a pixel of layout became; never of a theme, only of a scaled drawing.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AdvanceStep(pub f32);

impl PartialEq for AdvanceStep {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for AdvanceStep {}

impl std::hash::Hash for AdvanceStep {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

impl TextAdvances {
    /// What the advances are whole multiples of; `None` when they are as shaped.
    pub fn step(self) -> Option<f32> {
        match self {
            Self::Fractional => None,
            Self::Pixel => Some(1.0),
            Self::Stepped(AdvanceStep(step)) => Some(step),
        }
    }

    /// The advances of the same text drawn `factor` times larger.
    #[must_use]
    pub fn scaled(self, factor: f32) -> Self {
        match self.step().map(|step| step * factor) {
            None => Self::Fractional,
            Some(1.0) => Self::Pixel,
            Some(step) => Self::Stepped(AdvanceStep(step)),
        }
    }

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands over a reference"
    )]
    pub fn is_fractional(&self) -> bool {
        *self == Self::Fractional
    }
}

/// How glyphs of a text are turned into pixels; both renderers draw a text by it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextRaster {
    pub hinting: TextHinting,
    pub coverage: TextCoverage,
    #[serde(default, skip_serializing_if = "TextPosition::is_quarter")]
    pub position: TextPosition,
}

impl TextRaster {
    /// The outlines as the font draws them, with coverage as it is.
    pub const PLAIN: Self = Self {
        hinting: TextHinting::Off,
        coverage: TextCoverage::Linear,
        position: TextPosition::Quarter,
    };

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands over a reference"
    )]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl TextCoverage {
    /// What a theme of `scheme` uses when its file names no curve.
    pub const fn of_scheme(scheme: Scheme) -> Self {
        match scheme {
            Scheme::Light => Self::Linear,
            Scheme::Dark => Self::Fuller,
        }
    }

    pub const fn is_linear(self) -> bool {
        matches!(self, Self::Linear)
    }

    /// A different byte for every curve, for digests of what a text looks like.
    pub const fn tag(self) -> u8 {
        match self {
            Self::Linear => 0,
            Self::Fuller => 1,
            Self::Lifted(lift) => 100 + lift.0,
        }
    }

    /// The opacity of a pixel covered `coverage / 255`, in whole steps so every renderer gets the same bytes.
    pub const fn apply(self, coverage: u8) -> u8 {
        match self {
            Self::Linear => coverage,
            Self::Fuller => {
                let c = coverage as u32;
                ((c * (510 - c) + 127) / 255) as u8
            }
            Self::Lifted(lift) => {
                let (c, t) = (coverage as u32, lift.0 as u32);
                ((c * 25_500 + t * c * (255 - c) + 12_750) / 25_500) as u8
            }
        }
    }

    pub fn apply_all(self, coverage: &mut [u8]) {
        if !self.is_linear() {
            for value in coverage {
                *value = self.apply(*value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fuller_curve_keeps_its_ends_and_lifts_the_edges() {
        assert_eq!(TextCoverage::Fuller.apply(0), 0);
        assert_eq!(TextCoverage::Fuller.apply(255), 255);
        assert_eq!(TextCoverage::Fuller.apply(128), 192);
        assert_eq!(TextCoverage::Linear.apply(128), 128);
        assert!((1..=255u8).all(|c| TextCoverage::Fuller.apply(c) >= TextCoverage::Fuller.apply(c - 1)));
        let half = TextCoverage::Lifted(Lift::new(50).unwrap());
        assert_eq!((half.apply(0), half.apply(128), half.apply(255)), (0, 160, 255));
        for c in 0..=255u8 {
            let (linear, fuller) = (TextCoverage::Linear.apply(c), TextCoverage::Fuller.apply(c));
            assert!((linear..=fuller).contains(&half.apply(c)), "{c}");
            let ends = [1, 99].map(|percent| TextCoverage::Lifted(Lift::new(percent).unwrap()).apply(c));
            assert!(
                ends[0].abs_diff(linear) <= 1 && ends[1].abs_diff(fuller) <= 1,
                "{c}: {ends:?}"
            );
        }
        assert_eq!((Lift::new(0), Lift::new(100)), (None, None));
        assert_eq!(TextCoverage::of_scheme(Scheme::Dark), TextCoverage::Fuller);
        assert_eq!(TextCoverage::of_scheme(Scheme::Light), TextCoverage::Linear);
    }
}
