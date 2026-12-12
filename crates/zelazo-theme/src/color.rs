use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a color, use #rgb, #rrggbb or #rrggbbaa")]
pub struct ColorError(pub String);

impl Color {
    /// Opaque white: what leaves an image as it is when it multiplies it.
    pub const fn white() -> Self {
        Self::rgb(255, 255, 255)
    }

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands over a reference"
    )]
    pub fn is_white(&self) -> bool {
        *self == Self::white()
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn parse(text: &str) -> Result<Self, ColorError> {
        let invalid = || ColorError(text.to_owned());
        let hex = text.strip_prefix('#').ok_or_else(invalid)?;
        let digits: Vec<u8> = hex
            .chars()
            .map(|c| c.to_digit(16).and_then(|digit| u8::try_from(digit).ok()))
            .collect::<Option<_>>()
            .ok_or_else(invalid)?;
        let pair = |high: u8, low: u8| high * 16 + low;
        match digits.as_slice() {
            [r, g, b] => Ok(Self::rgb(r * 17, g * 17, b * 17)),
            [r1, r0, g1, g0, b1, b0] => Ok(Self::rgb(pair(*r1, *r0), pair(*g1, *g0), pair(*b1, *b0))),
            [r1, r0, g1, g0, b1, b0, a1, a0] => Ok(Self::rgba(
                pair(*r1, *r0),
                pair(*g1, *g0),
                pair(*b1, *b0),
                pair(*a1, *a0),
            )),
            _ => Err(invalid()),
        }
    }

    /// `#rrggbb`, or `#rrggbbaa` when not opaque: what `parse` and a color token read back.
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    /// WCAG 2.x relative luminance of the color's RGB, alpha is ignored.
    pub fn relative_luminance(self) -> f64 {
        let linear = |channel: u8| {
            let value = f64::from(channel) / 255.0;
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// WCAG contrast ratio between two colors, from 1.0 (identical) to 21.0 (black on white).
    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.relative_luminance(), other.relative_luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)?;
        if self.a != 255 {
            write!(f, "{:02x}", self.a)?;
        }
        Ok(())
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_three_lengths_case_insensitively() {
        assert_eq!(Color::parse("#fa0").unwrap(), Color::rgb(0xff, 0xaa, 0x00));
        assert_eq!(Color::parse("#1B1d23").unwrap(), Color::rgb(0x1b, 0x1d, 0x23));
        assert_eq!(Color::parse("#00000066").unwrap(), Color::rgba(0, 0, 0, 0x66));
    }

    #[test]
    fn rejects_malformed_text() {
        for bad in [
            "",
            "#",
            "fff",
            "#ff",
            "#ggg",
            "#12345",
            "#1234567",
            "#123456789",
            "rgb(1,2,3)",
        ] {
            assert_eq!(Color::parse(bad), Err(ColorError(bad.to_owned())), "{bad}");
        }
    }

    #[test]
    fn display_round_trips_and_hides_full_alpha() {
        assert_eq!(Color::rgb(1, 2, 3).to_string(), "#010203");
        assert_eq!(Color::rgba(1, 2, 3, 4).to_string(), "#01020304");
        assert_eq!(
            Color::parse(&Color::rgba(9, 8, 7, 6).to_string()).unwrap(),
            Color::rgba(9, 8, 7, 6)
        );
    }

    #[test]
    fn contrast_matches_known_wcag_values() {
        let black = Color::rgb(0, 0, 0);
        let white = Color::rgb(255, 255, 255);
        assert!((black.contrast(white) - 21.0).abs() < 1e-9);
        assert!((white.contrast(black) - 21.0).abs() < 1e-9);
        assert!((white.contrast(white) - 1.0).abs() < 1e-9);
        let grey = Color::rgb(0x76, 0x76, 0x76);
        assert!((grey.contrast(white) - 4.54).abs() < 0.01);
    }

    #[test]
    fn serde_uses_the_hex_text() {
        assert_eq!(serde_json::to_string(&Color::rgb(255, 0, 0)).unwrap(), "\"#ff0000\"");
        assert_eq!(
            serde_json::from_str::<Color>("\"#0f0\"").unwrap(),
            Color::rgb(0, 255, 0)
        );
        serde_json::from_str::<Color>("\"red\"").unwrap_err();
    }
}
