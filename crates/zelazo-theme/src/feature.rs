//! OpenType features of a font, as a theme names them: `tnum`, `-calt`, `ss01=2`.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

const TAG_LENGTH: usize = 4;

/// A feature of a font switched on or off: figures of one width (`tnum`), a slashed zero (`zero`), small capitals
/// (`smcp`), no ligatures (`-liga`, in a font for code `-calt`). A font without the feature is set as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FontFeature {
    tag: [u8; TAG_LENGTH],
    value: u16,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "font feature {0:?} is not written as `tnum` (on), `-liga` (off) or `ss01=2` (one of several forms), with a tag of \
     four characters"
)]
pub struct InvalidFeature(String);

impl FontFeature {
    pub const fn tag(self) -> [u8; TAG_LENGTH] {
        self.tag
    }

    /// 0 is off, 1 on; a feature with several forms counts them.
    pub const fn value(self) -> u16 {
        self.value
    }
}

impl FromStr for FontFeature {
    type Err = InvalidFeature;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || InvalidFeature(text.to_owned());
        let (name, value) = match (text.strip_prefix('-'), text.split_once('=')) {
            (Some(name), _) => (name, 0),
            (None, Some((name, value))) => (name, value.parse().map_err(|_| invalid())?),
            (None, None) => (text, 1),
        };
        let tag: [u8; TAG_LENGTH] = name.as_bytes().try_into().map_err(|_| invalid())?;
        if !tag.iter().all(u8::is_ascii_alphanumeric) {
            return Err(invalid());
        }
        Ok(Self { tag, value })
    }
}

impl TryFrom<String> for FontFeature {
    type Error = InvalidFeature;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl fmt::Display for FontFeature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tag = self.tag.escape_ascii();
        match self.value {
            0 => write!(f, "-{tag}"),
            1 => write!(f, "{tag}"),
            value => write!(f, "{tag}={value}"),
        }
    }
}

impl From<FontFeature> for String {
    fn from(feature: FontFeature) -> Self {
        feature.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feature_is_written_on_off_or_with_a_number() {
        for (text, tag, value) in [("tnum", *b"tnum", 1), ("-calt", *b"calt", 0), ("ss01=2", *b"ss01", 2)] {
            let feature: FontFeature = text.parse().unwrap();
            assert_eq!((feature.tag(), feature.value()), (tag, value));
            assert_eq!(feature.to_string(), text);
        }
        assert_eq!("liga=0".parse::<FontFeature>().unwrap().to_string(), "-liga");
        for wrong in ["", "-", "tabular", "liga=", "liga=x", "li a", "-liga=1", "\u{17c}ga"] {
            assert!(wrong.parse::<FontFeature>().is_err(), "{wrong:?}");
        }
    }
}
