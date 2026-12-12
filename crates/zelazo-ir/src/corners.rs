use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::style::Token;

/// How one corner of a box is rounded.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Corner {
    /// By the box's `radius`; `true` in the IR.
    #[default]
    Radius,
    /// Not at all; `false` in the IR.
    Square,
    /// By a radius of its own: a `radius.*` token or a number of pixels (`"6"`), as a string in the IR.
    Token(Token),
}

impl Serialize for Corner {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Radius => serializer.serialize_bool(true),
            Self::Square => serializer.serialize_bool(false),
            Self::Token(token) => token.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Corner {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Rounds(bool),
            Token(Token),
        }
        Ok(match Repr::deserialize(deserializer)? {
            Repr::Rounds(true) => Self::Radius,
            Repr::Rounds(false) => Self::Square,
            Repr::Token(token) => Self::Token(token),
        })
    }
}

impl Corner {
    /// Two bits for a digest: which of the three it is.
    pub(crate) const fn bits(&self) -> u8 {
        match self {
            Self::Radius => 0,
            Self::Square => 1,
            Self::Token(_) => 2,
        }
    }

    pub fn token(&self) -> Option<&Token> {
        match self {
            Self::Token(token) => Some(token),
            Self::Radius | Self::Square => None,
        }
    }
}

/// The radius of each corner of a box (CSS `border-*-radius`, Slint, egui `CornerRadius`, iced): its `radius`, square
/// or a radius of its own. The default rounds all four by the box's `radius`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Corners {
    pub top_left: Corner,
    pub top_right: Corner,
    pub bottom_right: Corner,
    pub bottom_left: Corner,
}

impl Corners {
    pub const ALL: Self = Self::only(true, true, true, true);
    pub const NONE: Self = Self::only(false, false, false, false);
    pub const TOP: Self = Self::only(true, true, false, false);
    pub const BOTTOM: Self = Self::only(false, false, true, true);
    pub const LEFT: Self = Self::only(true, false, false, true);
    pub const RIGHT: Self = Self::only(false, true, true, false);

    /// The corners that take the box's `radius`, clockwise from the top left as CSS orders them; the others are square.
    pub const fn only(top_left: bool, top_right: bool, bottom_right: bool, bottom_left: bool) -> Self {
        const fn corner(rounds: bool) -> Corner {
            if rounds { Corner::Radius } else { Corner::Square }
        }
        Self {
            top_left: corner(top_left),
            top_right: corner(top_right),
            bottom_right: corner(bottom_right),
            bottom_left: corner(bottom_left),
        }
    }

    /// A radius of its own for every corner, clockwise from the top left: `radius.*` tokens or numbers of pixels.
    pub fn radii(
        top_left: impl Into<Token>,
        top_right: impl Into<Token>,
        bottom_right: impl Into<Token>,
        bottom_left: impl Into<Token>,
    ) -> Self {
        Self {
            top_left: Corner::Token(top_left.into()),
            top_right: Corner::Token(top_right.into()),
            bottom_right: Corner::Token(bottom_right.into()),
            bottom_left: Corner::Token(bottom_left.into()),
        }
    }

    /// Clockwise from the top left.
    pub fn each(&self) -> [&Corner; 4] {
        [&self.top_left, &self.top_right, &self.bottom_right, &self.bottom_left]
    }

    pub fn is_all(&self) -> bool {
        *self == Self::ALL
    }

    /// Two bits per corner, clockwise from the top left, for a digest.
    pub fn bits(&self) -> u8 {
        self.each()
            .iter()
            .enumerate()
            .fold(0, |bits, (index, corner)| bits | corner.bits() << (2 * index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_read_the_old_booleans_and_tokens_and_write_them_back() {
        let json = r#"{"top_left":"radius.md","top_right":"radius.md","bottom_right":false,"bottom_left":"4"}"#;
        let corners: Corners = serde_json::from_str(json).unwrap();
        assert_eq!(
            corners,
            Corners {
                bottom_right: Corner::Square,
                ..Corners::radii("radius.md", "radius.md", "0", "4")
            }
        );
        assert_eq!(serde_json::to_string(&corners).unwrap(), json);
        let old: Corners = serde_json::from_str(r#"{"top_right":false}"#).unwrap();
        assert_eq!(old, Corners::only(true, false, true, true));
        serde_json::from_str::<Corners>(r#"{"top":true}"#).unwrap_err();
        assert_ne!(Corners::LEFT.bits(), Corners::RIGHT.bits());
    }
}
