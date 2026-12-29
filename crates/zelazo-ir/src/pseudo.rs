//! Texts as a longer language would have them, to see what a layout does with them before anybody translates it.

use crate::{Node, Primitive, Role, TextContent};

const OPENS: char = '[';
const CLOSES: char = ']';
const PADDING: &str = "~";
/// Longer padding is several words, or a paragraph would end in one that no line has room for.
const PADDING_WORD: usize = 8;
/// Fewer letters are a unit, a column of a clock or a letter that stands for an icon.
const LEAST_LETTERS: usize = 3;

/// A text as the pseudo-locale shows it: in brackets, letters accented, about a third longer. A layout that only fits
/// the original language overflows, and a text that was never translated stands out because it has no brackets.
pub fn pseudo(text: &str) -> String {
    let accented: String = text.chars().map(accent).collect();
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let mut padding = String::new();
    for at in 0..letters.div_ceil(3) {
        if at > 0 && at % PADDING_WORD == 0 {
            padding.push(' ');
        }
        padding.push_str(PADDING);
    }
    format!("{OPENS}{accented}{padding}{CLOSES}")
}

/// Shows the texts of the tree and its tooltips through [`pseudo()`], for an application without translations too. What
/// is typed (fields, editors), texts colored in parts and numbers stay as they are, and so does what already is in
/// brackets, so that doing it twice does nothing more.
pub fn pseudo_tree(root: &mut Node) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if matches!(node.role, Role::TextInput | Role::TextArea) {
            continue;
        }
        let plain = node.style.effects.text_spans.is_empty();
        if let Primitive::Text(text) = &mut node.kind
            && plain
        {
            lengthen(text);
        }
        if let Some(description) = &mut node.description {
            lengthen(description);
        }
        stack.extend(&mut node.children);
    }
}

fn lengthen(content: &mut TextContent) {
    let (TextContent::Literal(text) | TextContent::Message(text)) = content;
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    if letters >= LEAST_LETTERS && !(text.starts_with(OPENS) && text.ends_with(CLOSES)) {
        *text = pseudo(text);
    }
}

fn accent(c: char) -> char {
    match c {
        'a' => 'á',
        'e' => 'é',
        'i' => 'í',
        'o' => 'ó',
        'u' => 'ú',
        'y' => 'ý',
        'c' => 'ç',
        'n' => 'ñ',
        's' => 'š',
        'z' => 'ž',
        'A' => 'Å',
        'E' => 'É',
        'I' => 'Î',
        'O' => 'Ö',
        'U' => 'Ü',
        'C' => 'Ç',
        'N' => 'Ñ',
        'S' => 'Š',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pseudo_texts_are_bracketed_accented_and_longer() {
        assert_eq!(pseudo("Save"), "[Šávé~~]");
        assert_eq!(pseudo(""), "[]");
        assert!(pseudo(&"word ".repeat(12)).ends_with(" ~~~~~~~~ ~~~~~~~~]"));
        assert!(pseudo("Settings").chars().count() >= "Settings".len() * 13 / 10);
    }

    #[test]
    fn a_tree_shows_longer_texts_once_and_leaves_what_is_typed_and_numbers() {
        let mut root = Node::container("root").with_children([
            Node::text("title", "Save"),
            Node::text("clock", "12:30"),
            Node::new("name", Role::TextInput).with_children([Node::text("typed", "Letters")]),
        ]);
        root.description = Some(Box::new(TextContent::Literal("Hint".to_owned())));
        pseudo_tree(&mut root);
        pseudo_tree(&mut root);
        let shown = |at: usize| match &root.children[at].kind {
            Primitive::Text(TextContent::Literal(text)) => text.as_str(),
            other => panic!("no text: {other:?}"),
        };
        assert_eq!((shown(0), shown(1)), ("[Šávé~~]", "12:30"));
        let typed = &root.children[2].children[0].kind;
        assert_eq!(typed, &Primitive::Text(TextContent::Literal("Letters".to_owned())));
        assert_eq!(
            root.description,
            Some(Box::new(TextContent::Literal("[Híñt~~]".to_owned())))
        );
    }
}
