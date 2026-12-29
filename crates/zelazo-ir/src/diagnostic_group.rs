//! Diagnostics as a person reads them: one fault told once, however many nodes have it.

use std::{
    collections::HashMap,
    fmt,
    hash::{DefaultHasher, Hash, Hasher},
};

use crate::{Code, DataValue, Diagnostic, NodeKey};

/// Diagnostics that are one fault many times over: the same code with the same words at nodes whose keys differ only in
/// numbers, as in the rows of a list.
#[derive(Clone, Debug, PartialEq)]
pub struct DiagnosticGroup {
    /// The first of them.
    pub first: Diagnostic,
    /// The nodes of the others.
    pub also: Vec<NodeKey>,
    /// How many there are, those without a node too.
    pub count: usize,
}

/// In the data of [`Code::ContentOverflows`](crate::Code::ContentOverflows): the key of the node that reaches out furthest.
pub const FURTHEST_OUT: &str = "furthest_out";

/// What the diagnostics of a group have in common, worked out without allocating: a window looks at every frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DiagnosticShape(u64);

impl Diagnostic {
    /// The key of the node it is about.
    pub fn key(&self) -> Option<&NodeKey> {
        self.node.as_ref()?.keys().last()
    }

    pub fn shape(&self) -> DiagnosticShape {
        let mut hasher = DefaultHasher::new();
        self.code.hash(&mut hasher);
        let key = self.key().map_or("", NodeKey::as_str);
        let words = match self.data.get(FURTHEST_OUT) {
            // One node that reaches out is told of by every box it reaches out of.
            Some(DataValue::Text(furthest)) => [furthest.as_str(), ""],
            // Mended in one place for all of them: how the data gets into keys, the fonts of the application.
            _ if matches!(self.code, Code::InvalidKey | Code::MissingGlyph) => ["", ""],
            _ => [self.message.as_str(), key],
        };
        for text in words {
            letters(text).for_each(|letter| letter.hash(&mut hasher));
            hasher.write_u8(u8::MAX);
        }
        DiagnosticShape(hasher.finish())
    }
}

impl DiagnosticGroup {
    pub fn of<'a>(diagnostics: impl IntoIterator<Item = &'a Diagnostic>) -> Vec<Self> {
        let mut places = HashMap::new();
        let mut groups: Vec<Self> = Vec::new();
        for diagnostic in diagnostics {
            let place = *places.entry(diagnostic.shape()).or_insert(groups.len());
            match groups.get_mut(place) {
                Some(group) => {
                    group.count += 1;
                    let mut other = diagnostic.clone();
                    // Mended in the innermost box, a fault is gone in those around it too.
                    if is_around(&group.first, diagnostic) {
                        std::mem::swap(&mut group.first, &mut other);
                    }
                    group.also.extend(other.key().cloned());
                }
                None => groups.push(Self {
                    first: diagnostic.clone(),
                    also: Vec::new(),
                    count: 1,
                }),
            }
        }
        fold_around(groups)
    }
}

/// Without a node that reaches out furthest it is the text or the scrolled content of one, which every box around it
/// tells of in its own words.
fn has_no_culprit(diagnostic: &Diagnostic) -> bool {
    diagnostic.code == Code::ContentOverflows && !diagnostic.data.contains_key(FURTHEST_OUT)
}

fn fold_around(mut groups: Vec<DiagnosticGroup>) -> Vec<DiagnosticGroup> {
    let mut at = 0;
    while let Some(outer) = groups.get(at) {
        let inside = groups.iter().position(|inner| {
            [outer, inner].iter().all(|group| has_no_culprit(&group.first)) && is_around(&outer.first, &inner.first)
        });
        let Some(inside) = inside else {
            at += 1;
            continue;
        };
        let outer = groups.remove(at);
        if let Some(inner) = groups.get_mut(if inside > at { inside - 1 } else { inside }) {
            inner.count += outer.count;
            let mut also: Vec<NodeKey> = outer.first.key().cloned().into_iter().chain(outer.also).collect();
            also.append(&mut inner.also);
            inner.also = also;
        }
    }
    groups
}

fn is_around(outer: &Diagnostic, inner: &Diagnostic) -> bool {
    let (Some(outer), Some(inner)) = (&outer.node, &inner.node) else {
        return false;
    };
    inner.depth() > outer.depth() && inner.idx().starts_with(outer.idx())
}

impl fmt::Display for DiagnosticGroup {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{} ", self.first.code)?;
        if let Some(key) = self.first.key() {
            write!(out, "{key}: ")?;
        }
        write!(out, "{}", self.first.message)?;
        if self.count > 1 {
            write_more(out, self.count - 1, self.also.last().map(NodeKey::as_str))?;
        }
        match &self.first.hint {
            Some(hint) => write!(out, "; {hint}"),
            None => Ok(()),
        }
    }
}

/// Where the words of one fault end and how many more have it begins.
pub const MORE_LIKE_IT: &str = " (and ";

/// Says that `more` have the same fault, the `last` one by its key.
pub fn write_more(out: &mut fmt::Formatter<'_>, more: usize, last: Option<&str>) -> fmt::Result {
    write!(out, "{MORE_LIKE_IT}{more} more like it")?;
    if let Some(last) = last {
        write!(out, ", up to {last}")?;
    }
    write!(out, ")")
}

/// The text with every run of digits as one mark.
pub fn numberless(text: &str) -> String {
    letters(text).collect()
}

fn letters(text: &str) -> impl Iterator<Item = char> {
    let mut in_number = false;
    text.chars().filter_map(move |letter| {
        let follows = std::mem::replace(&mut in_number, letter.is_ascii_digit());
        match (letter.is_ascii_digit(), follows) {
            (false, _) => Some(letter),
            (true, false) => Some('#'),
            (true, true) => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NodePath;

    fn at(key: &str, width: u32) -> Diagnostic {
        let mut path = NodePath::default();
        path.push(NodeKey::new("list"), 0);
        path.push(NodeKey::new(key), 0);
        Diagnostic::new(Code::ContentOverflows, format!("children reach {width} units out"))
            .at(&path)
            .hint("clip it")
    }

    #[test]
    fn one_fault_of_many_rows_is_told_once() {
        let found = [at("row-1", 5), at("row-2", 17), at("title", 5), at("row-30", 5)];
        let groups = DiagnosticGroup::of(&found);
        let told: Vec<String> = groups.iter().map(ToString::to_string).collect();
        assert_eq!(
            told,
            [
                "W-LAYOUT-003 row-1: children reach 5 units out (and 2 more like it, up to row-30); clip it",
                "W-LAYOUT-003 title: children reach 5 units out; clip it",
            ]
        );
    }

    #[test]
    fn a_node_that_reaches_out_of_many_boxes_is_told_at_the_innermost() {
        let mut path = NodePath::root(&NodeKey::new("root"));
        let mut found = Vec::new();
        for key in ["page", "card", "row"] {
            path.push(NodeKey::new(key), 0);
            let out = Diagnostic::new(Code::ContentOverflows, format!("out of {key}"));
            found.push(out.at(&path).with(FURTHEST_OUT, DataValue::Text("title".to_owned())));
        }
        let groups = DiagnosticGroup::of(&found);
        assert_eq!(groups.len(), 1);
        assert_eq!(
            groups[0].to_string(),
            "W-LAYOUT-003 row: out of row (and 2 more like it, up to card)"
        );
    }

    #[test]
    fn a_text_wider_than_every_box_around_it_is_told_at_the_text() {
        let mut path = NodePath::root(&NodeKey::new("root"));
        let mut found = Vec::new();
        for (key, width) in [("page", 5), ("card", 9), ("title", 12)] {
            path.push(NodeKey::new(key), 0);
            found.push(Diagnostic::new(Code::ContentOverflows, format!("{width} out of {key}")).at(&path));
        }
        let groups = DiagnosticGroup::of(&found);
        assert_eq!(groups.len(), 1, "{groups:?}");
        assert_eq!((groups[0].first.key().unwrap().as_str(), groups[0].count), ("title", 3));
        found.remove(1);
        let mut elsewhere = NodePath::root(&NodeKey::new("root"));
        elsewhere.push(NodeKey::new("aside"), 7);
        found.push(Diagnostic::new(Code::ContentOverflows, "5 out of aside").at(&elsewhere));
        assert_eq!(DiagnosticGroup::of(&found).len(), 2);
    }

    #[test]
    fn one_without_a_node_has_only_its_words() {
        let found = [Diagnostic::new(Code::TaskPanicked, "boom")];
        assert_eq!(DiagnosticGroup::of(&found)[0].to_string(), "E-APP-003 boom");
    }
}
