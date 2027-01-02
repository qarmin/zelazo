use serde::{Deserialize, Serialize};

/// Something rare that is true of a node or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeMark {
    /// This node is meant to stand out of the box it is in (a badge on the corner of an icon), so it is not content
    /// that overflows.
    Overhangs,
    /// Acting on this node or anything in it destroys data or changes the device: an explorer leaves it alone.
    Destructive,
    /// What the node carries (`EventKind::Carry`) can be let go on the node itself and on the nodes in it.
    CarriesWithin,
}

/// The marks of a node, in the order of `NodeMark`; serialized as a list. In one byte, since every `Node` has them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "Vec<NodeMark>", into = "Vec<NodeMark>")]
pub struct NodeMarks(u8);

impl NodeMark {
    const ALL: [Self; 3] = [Self::Overhangs, Self::Destructive, Self::CarriesWithin];

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

impl NodeMarks {
    pub const fn contains(self, mark: NodeMark) -> bool {
        self.0 & mark.bit() != 0
    }

    pub const fn set(&mut self, mark: NodeMark, on: bool) {
        if on {
            self.0 |= mark.bit();
        } else {
            self.0 &= !mark.bit();
        }
    }

    pub const fn insert(&mut self, mark: NodeMark) {
        self.set(mark, true);
    }

    pub(crate) const fn bits(self) -> u8 {
        self.0
    }
}

impl From<Vec<NodeMark>> for NodeMarks {
    fn from(list: Vec<NodeMark>) -> Self {
        let mut marks = Self::default();
        for mark in list {
            marks.insert(mark);
        }
        marks
    }
}

impl From<NodeMarks> for Vec<NodeMark> {
    fn from(marks: NodeMarks) -> Self {
        NodeMark::ALL.into_iter().filter(|&mark| marks.contains(mark)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_keeps_every_mark() {
        let marks = NodeMarks::from(NodeMark::ALL.to_vec());
        let json = serde_json::to_string(&marks).unwrap();
        assert_eq!(json, r#"["overhangs","destructive","carries_within"]"#);
        assert_eq!(serde_json::from_str::<NodeMarks>(&json).unwrap(), marks);
        let mut one = marks;
        one.set(NodeMark::Destructive, false);
        assert_eq!(Vec::from(one), [NodeMark::Overhangs, NodeMark::CarriesWithin]);
    }
}
