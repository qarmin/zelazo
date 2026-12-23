//! Access keys: the underlined letter of a menu or an item, which opens or picks it from the keyboard.

use zelazo_app::{Element, Key, Modifiers, ViewCx};
use zelazo_ir::{
    BORDER_WIDTH, Dimension, Edges, LayoutStyle, NodeKey, Position, Role, Size, Token,
    tokens::{color, typography},
};

use crate::style::colored;

/// From the middle of a line of text down to the line under a letter, in font sizes: just below the baseline.
const LINE_BELOW_MIDDLE: f32 = 0.5;

fn same_letter(one: char, other: char) -> bool {
    one.to_lowercase().eq(other.to_lowercase())
}

/// The letter `key` asks for inside an open menu, where no modifier is needed.
pub(crate) fn plain_letter(key: Key, modifiers: Modifiers) -> Option<char> {
    match key {
        Key::Char(letter) if !(modifiers.ctrl || modifiers.alt || modifiers.meta) => Some(letter),
        _ => None,
    }
}

/// The letter `key` asks for anywhere in the window: with Alt and nothing else.
pub(crate) fn alt_letter(key: Key, modifiers: Modifiers) -> Option<char> {
    match key {
        Key::Char(letter) if modifiers == Modifiers::ALT => Some(letter),
        _ => None,
    }
}

/// The first of `access_keys` that is `letter`, whatever its case.
pub(crate) fn position_of(access_keys: &[Option<char>], letter: char) -> Option<usize> {
    access_keys
        .iter()
        .position(|access| access.is_some_and(|access| same_letter(access, letter)))
}

/// `text`, the body text `label` as the node `key`, with a line under the first `access` in it. A label without that letter
/// (a translation), or a view without a text engine, leaves the text as it is; the key works all the same.
pub(crate) fn underlined<Msg>(
    cx: &ViewCx,
    key: &NodeKey,
    text: Element<Msg>,
    label: &str,
    access: Option<char>,
) -> Element<Msg> {
    let Some((left, right, top)) = access.and_then(|access| place(cx, label, access)) else {
        return text;
    };
    let line = Element::new(NodeKey::joined(key.as_str(), "-access"), Role::Group)
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(top),
                left: Some(left),
                right: None,
                bottom: None,
            },
            size: Size {
                width: Dimension::Px(right - left),
                height: Dimension::Px(BORDER_WIDTH),
            },
            ..LayoutStyle::default()
        })
        .style(colored(Some(color::ON_SURFACE), None));
    Element::container(NodeKey::joined(key.as_str(), "-box"))
        .layout(LayoutStyle {
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(text)
        .child(line)
}

/// The left and right end of the line under `access` in `label`, and how far down it is.
fn place(cx: &ViewCx, label: &str, access: char) -> Option<(f32, f32, f32)> {
    let index = label.chars().position(|letter| same_letter(letter, access))?;
    let offsets = cx.caret_offsets(label, typography::BODY)?;
    let (one, other) = (*offsets.get(index)?, *offsets.get(index + 1)?);
    let body = cx.theme().typography(&Token::new(typography::BODY)).ok()?;
    let top = body.line_height / 2.0 + body.size * LINE_BELOW_MIDDLE;
    Some((one.min(other), one.max(other), top.round()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_is_found_whatever_its_case_and_only_with_the_right_modifiers() {
        let keys = [None, Some('F'), Some('ł')];
        assert_eq!(position_of(&keys, 'f'), Some(1));
        assert_eq!(position_of(&keys, 'Ł'), Some(2));
        assert_eq!(position_of(&keys, 'x'), None);
        assert_eq!(alt_letter(Key::Char('f'), Modifiers::ALT), Some('f'));
        assert_eq!(alt_letter(Key::Char('f'), Modifiers::NONE), None);
        assert_eq!(plain_letter(Key::Char('f'), Modifiers::SHIFT), Some('f'));
        assert_eq!(plain_letter(Key::Char('f'), Modifiers::CTRL), None);
    }
}
