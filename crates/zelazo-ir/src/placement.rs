//! Where layout puts a node besides where the flow of its parent puts it.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Placement {
    /// Where the flow of its parent puts it.
    #[default]
    Flow,
    /// Moved, with what is in it, the least it takes to lie inside the window: a popup opened near an edge.
    KeptInWindow,
    /// Against the box of its parent, the anchor: a tooltip, a menu or a popover.
    Anchored(Anchor),
}

impl Placement {
    pub fn is_flow(&self) -> bool {
        *self == Self::Flow
    }

    pub(crate) fn digest_words(&self) -> [u64; 2] {
        match self {
            Self::Flow => [0, 0],
            Self::KeptInWindow => [1, 0],
            Self::Anchored(anchor) => [
                2 | u64::from(anchor.side as u8) << 2
                    | u64::from(anchor.align as u8) << 4
                    | u64::from(anchor.fit) << 6
                    | u64::from(anchor.bridge) << 7,
                u64::from(anchor.gap.to_bits()) | u64::from(anchor.margin.to_bits()) << 32,
            ],
        }
    }
}

/// How a box floats against its anchor: on which side, lined up how, how far from it and how far it keeps from the
/// edges of the window. When the window cuts it on its side and the opposite side leaves more room, it goes there;
/// along the side it slides into the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Anchor {
    pub side: AnchorSide,
    pub align: AnchorAlign,
    /// Between the anchor and the box.
    pub gap: f32,
    /// Between the box and the edges of the window.
    pub margin: f32,
    /// Cut to the room the window leaves it on the side it goes to (and across), its content scrolling, where it
    /// would otherwise slide over the anchor: a long menu.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fit: bool,
    /// The gap between the anchor and the box is the box's for the pointer, so a hover crosses from the anchor into
    /// the box without leaving them: a submenu beside its item. What lies on the straight way there is not hovered.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bridge: bool,
}

impl Anchor {
    pub fn new(side: AnchorSide) -> Self {
        Self {
            side,
            ..Self::default()
        }
    }

    pub fn align(mut self, align: AnchorAlign) -> Self {
        self.align = align;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = margin;
        self
    }

    /// Cut to the room the window leaves it; give the box `overflow: scroll` so its content scrolls.
    pub fn fit(mut self) -> Self {
        self.fit = true;
        self
    }

    /// The pointer finds the box in the gap between it and the anchor too.
    pub fn bridge(mut self) -> Self {
        self.bridge = true;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnchorSide {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

impl AnchorSide {
    pub fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}

/// Where the box lies along the side of the anchor: its start edge at the anchor's start, centred, or end at end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnchorAlign {
    #[default]
    Start,
    Center,
    End,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_names_the_side_and_alignment() {
        let placement = Placement::Anchored(Anchor::new(AnchorSide::Top).align(AnchorAlign::Center).gap(4.0));
        let json = serde_json::to_string(&placement).unwrap();
        assert_eq!(
            json,
            r#"{"anchored":{"side":"top","align":"center","gap":4.0,"margin":0.0}}"#
        );
        assert_eq!(serde_json::from_str::<Placement>(&json).unwrap(), placement);
        let fitted = Placement::Anchored(Anchor::new(AnchorSide::Bottom).fit());
        let json = serde_json::to_string(&fitted).unwrap();
        assert!(json.contains(r#""fit":true"#));
        assert_eq!(serde_json::from_str::<Placement>(&json).unwrap(), fitted);
        assert_eq!(
            serde_json::from_str::<Placement>(r#""kept_in_window""#).unwrap(),
            Placement::KeptInWindow
        );
    }

    #[test]
    fn digest_tells_placements_apart() {
        let anchored = |anchor| Placement::Anchored(anchor).digest_words();
        let words = [
            Placement::Flow.digest_words(),
            Placement::KeptInWindow.digest_words(),
            anchored(Anchor::new(AnchorSide::Top)),
            anchored(Anchor::new(AnchorSide::Right)),
            anchored(Anchor::new(AnchorSide::Top).align(AnchorAlign::End)),
            anchored(Anchor::new(AnchorSide::Top).gap(8.0)),
            anchored(Anchor::new(AnchorSide::Top).margin(8.0)),
        ];
        for (index, word) in words.iter().enumerate() {
            assert!(!words[..index].contains(word), "{index}");
        }
    }
}
