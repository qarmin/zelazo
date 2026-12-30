use std::fmt;

use zelazo_ir::{NodeKey, Role};

/// How a test names a node: by its stable key, by its index path from the window root, by a point in the window, by
/// a point of a node, or by what a user sees of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Selector {
    Key(NodeKey),
    Idx(Vec<u32>),
    Point(f32, f32),
    /// The point `(x, y)` of the node with this key, from its top left corner: a place on a canvas, a chart or a
    /// slider without working out where the node lies in the window.
    At(NodeKey, f32, f32),
    Find(Find),
}

/// A node named by what it shows: its text or name, its role, the subtree it is in. Exactly one node must match
/// unless `nth` picks one of several; of nested matches (a named button and its label) the outermost counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Find {
    /// The whole text or name of the node; with a role, also the text of anything inside it.
    pub text: Option<String>,
    /// A part of that text.
    pub contains: Option<String>,
    pub role: Option<Role>,
    /// Only nodes inside the node of this key.
    pub within: Option<NodeKey>,
    /// Which of several matches, in tree order from 0.
    pub nth: Option<usize>,
}

impl Find {
    pub fn text(text: &str) -> Self {
        Self {
            text: Some(text.to_owned()),
            ..Self::default()
        }
    }

    pub fn containing(part: &str) -> Self {
        Self {
            contains: Some(part.to_owned()),
            ..Self::default()
        }
    }

    pub fn role(role: Role) -> Self {
        Self {
            role: Some(role),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn with_role(mut self, role: Role) -> Self {
        self.role = Some(role);
        self
    }

    #[must_use]
    pub fn within(mut self, key: &str) -> Self {
        self.within = Some(NodeKey::new(key));
        self
    }

    #[must_use]
    pub fn nth(mut self, index: usize) -> Self {
        self.nth = Some(index);
        self
    }
}

impl From<Find> for Selector {
    fn from(find: Find) -> Self {
        Self::Find(find)
    }
}

impl fmt::Display for Find {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        if let Some(text) = &self.text {
            parts.push(format!("text {text:?}"));
        }
        if let Some(part) = &self.contains {
            parts.push(format!("text containing {part:?}"));
        }
        if let Some(role) = self.role {
            parts.push(format!("role {}", role.as_str()));
        }
        if let Some(key) = &self.within {
            parts.push(format!("within {:?}", key.as_str()));
        }
        if let Some(index) = self.nth {
            parts.push(format!("match {index}"));
        }
        if parts.is_empty() {
            parts.push("any node".to_owned());
        }
        f.write_str(&parts.join(", "))
    }
}

impl Selector {
    pub fn key(key: &str) -> Self {
        Self::Key(NodeKey::new(key))
    }

    pub fn idx(path: &[u32]) -> Self {
        Self::Idx(path.to_vec())
    }

    pub fn at(key: &str, x: f32, y: f32) -> Self {
        Self::At(NodeKey::new(key), x, y)
    }
}

impl From<&str> for Selector {
    fn from(key: &str) -> Self {
        Self::key(key)
    }
}

impl From<&String> for Selector {
    fn from(key: &String) -> Self {
        Self::key(key.as_str())
    }
}

impl From<String> for Selector {
    fn from(key: String) -> Self {
        Self::key(&key)
    }
}

impl From<&NodeKey> for Selector {
    fn from(key: &NodeKey) -> Self {
        Self::Key(key.clone())
    }
}

impl From<NodeKey> for Selector {
    fn from(key: NodeKey) -> Self {
        Self::Key(key)
    }
}

impl From<Vec<u32>> for Selector {
    fn from(path: Vec<u32>) -> Self {
        Self::Idx(path)
    }
}

impl From<(f32, f32)> for Selector {
    fn from((x, y): (f32, f32)) -> Self {
        Self::Point(x, y)
    }
}

impl fmt::Display for Selector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key(key) => write!(f, "key {:?}", key.as_str()),
            Self::Idx(path) => write!(f, "index path {path:?}"),
            Self::Point(x, y) => write!(f, "point ({x}, {y})"),
            Self::At(key, x, y) => write!(f, "point ({x}, {y}) of key {:?}", key.as_str()),
            Self::Find(find) => find.fmt(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectors_convert_from_the_common_forms_and_describe_themselves() {
        assert_eq!(Selector::from("save"), Selector::Key(NodeKey::new("save")));
        assert_eq!(Selector::from(vec![0, 2]), Selector::idx(&[0, 2]));
        assert_eq!(Selector::from((10.0, 20.5)), Selector::Point(10.0, 20.5));
        assert_eq!(Selector::key("a").to_string(), "key \"a\"");
        assert_eq!(Selector::idx(&[1]).to_string(), "index path [1]");
        assert_eq!(Selector::Point(1.0, 2.0).to_string(), "point (1, 2)");
        assert_eq!(
            Selector::at("chart", 3.0, 4.5).to_string(),
            "point (3, 4.5) of key \"chart\""
        );
        let find = Find::text("Login").with_role(Role::Button).within("dialog").nth(1);
        assert_eq!(
            Selector::from(find).to_string(),
            "text \"Login\", role button, within \"dialog\", match 1"
        );
        assert_eq!(Find::default().to_string(), "any node");
    }
}
