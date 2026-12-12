use serde::{Deserialize, Serialize};

use crate::style::Px;

/// A side of a box, clockwise from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    /// Clockwise from the top.
    pub const fn index(self) -> usize {
        match self {
            Self::Top => 0,
            Self::Right => 1,
            Self::Bottom => 2,
            Self::Left => 3,
        }
    }
}

/// Where a `border` is open instead of going all around its box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum BorderOpening {
    /// An opening in the top edge: where it starts from the left edge of the box and how long it is (the outline of a
    /// text field around its floating label).
    Gap { start: Px, length: Px },
    /// Drawn only along the sides from `first` clockwise to `last` (one side when they are the same, all four when
    /// `last` is just before `first`); a rounded corner at an open end is drawn halfway.
    Sides { first: Side, last: Side },
}

impl BorderOpening {
    /// For a digest.
    pub fn words(self) -> [u32; 3] {
        match self {
            Self::Gap { start, length } => [0, start.0.to_bits(), length.0.to_bits()],
            Self::Sides { first, last } => [1, first.index() as u32, last.index() as u32],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opening_reads_back_from_json() {
        let sides = BorderOpening::Sides {
            first: Side::Left,
            last: Side::Top,
        };
        let json = serde_json::to_string(&sides).unwrap();
        assert_eq!(json, r#"{"sides":{"first":"left","last":"top"}}"#);
        assert_eq!(serde_json::from_str::<BorderOpening>(&json).unwrap(), sides);
        let gap: BorderOpening = serde_json::from_str(r#"{"gap":{"start":3.0,"length":4.0}}"#).unwrap();
        assert_eq!(
            gap,
            BorderOpening::Gap {
                start: Px(3.0),
                length: Px(4.0)
            }
        );
        serde_json::from_str::<BorderOpening>(r#"{"gap":{"start":3.0,"length":4.0,"end":1.0}}"#).unwrap_err();
    }
}
