//! A keyboard shortcut drawn as keys, for a tooltip, a list of shortcuts or an empty page that says what to press.

use zelazo_app::{Element, Key, KeyChord, Modifiers, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, Justify, LayoutStyle, NodeKey, Role, Size,
    tokens::{color, radius, typography},
};

use crate::style::{boxed, token};

const HEIGHT: f32 = 22.0;

/// The keys of `chord` side by side, the modifiers first. A screen reader hears them as one, `Ctrl+Shift+N`.
pub fn key_caps<Msg>(cx: &ViewCx, key: &str, chord: KeyChord) -> Element<Msg> {
    let caps = words(chord)
        .into_iter()
        .enumerate()
        .map(|(index, word)| cap(cx, &NodeKey::formatted(format_args!("{key}-{index}")), word));
    Element::new(key, Role::Label)
        .named(chord.to_string())
        .layout(LayoutStyle {
            gap: cx.space(Space::Xs),
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .with_children(caps)
}

fn cap<Msg>(cx: &ViewCx, key: &NodeKey, word: String) -> Element<Msg> {
    let mut style = boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM);
    style.foreground = Some(token(color::ON_SURFACE));
    style.typography = Some(token(typography::CAPTION));
    Element::container(key.clone())
        .layout(LayoutStyle {
            padding: Edges::symmetric(0.0, cx.space(Space::Sm)),
            min_size: Size {
                width: Dimension::Px(cx.line_box(HEIGHT)),
                height: Dimension::Px(cx.line_box(HEIGHT)),
            },
            justify: Justify::Center,
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(style)
        .child(Element::text(NodeKey::joined(key.as_str(), "-text"), word))
}

fn words(chord: KeyChord) -> Vec<String> {
    let alone = KeyChord::new(chord.key, Modifiers::NONE).to_string();
    let whole = chord.to_string();
    // The key may be `+` itself, so only what stands before it is split.
    let before = whole.strip_suffix(&alone).unwrap_or_default();
    let mut words: Vec<String> = before
        .split('+')
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    words.push(match chord.key {
        Key::PageUp => "Page Up".to_owned(),
        Key::PageDown => "Page Down".to_owned(),
        Key::PrintScreen => "Print Screen".to_owned(),
        Key::ContextMenu => "Menu".to_owned(),
        _ => alone,
    });
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modifiers_come_first_and_plus_is_a_key_too() {
        let caps = |text: &str| words(text.parse().unwrap());
        assert_eq!(caps("Shift+Ctrl+n"), ["Ctrl", "Shift", "N"]);
        assert_eq!(caps("Ctrl++"), ["Ctrl", "+"]);
        assert_eq!(caps("F5"), ["F5"]);
        assert_eq!(caps("Alt+PageUp"), ["Alt", "Page Up"]);
    }

    #[test]
    fn a_reader_hears_the_whole_shortcut() {
        let chord = "Ctrl+Shift+N".parse().unwrap();
        let node = key_caps::<()>(&ViewCx::default(), "k", chord).build().node;
        assert_eq!(node.name, Some("Ctrl+Shift+N".into()));
        assert_eq!(node.children.len(), 3);
    }
}
