use std::borrow::Cow;

use zelazo_ir::{Interaction, Node, NodeKey, Role, Shown, Style, Token};
use zelazo_layout::NodeLayout;
use zelazo_theme::Theme;

use crate::inherit::TextStyle;

/// The node whose hover and press a part shows: the nearest ancestor that hears the pointer or is shown in a state.
pub(super) fn owner<'t>(
    placed: &NodeLayout,
    sources: &[&'t Node],
    nodes: &'t [NodeLayout],
) -> Option<(&'t Node, &'t NodeKey)> {
    let mut at = placed.parent;
    while let Some(index) = at {
        let (source, node) = (sources.get(index)?, nodes.get(index)?);
        if (source.listens.highlights() && !source.style.effects.steady) || source.style.effects.shown.is_some() {
            return Some((source, &node.key));
        }
        at = node.parent;
    }
    None
}

/// `style` with the colors of the state the node is in: inside a selected node every color takes its `-selected`
/// variant, and on top of that inside a disabled one its `-disabled` variant, else the `-hover` or `-pressed` one of the
/// node itself or the one a part belongs to (`surface-selected-hover`). A variant the theme lacks leaves the color.
pub(super) fn with_interaction<'s>(
    style: Cow<'s, Style>,
    (source, key): (&Node, &NodeKey),
    inherited: &TextStyle,
    interaction: &Interaction,
    theme: &Theme,
) -> Cow<'s, Style> {
    let selected = inherited.selected.then_some("selected");
    if inherited.disabled {
        return with_variants(style, theme, selected, Some("disabled"), false);
    }
    let shown = source.style.effects.shown;
    let lit = source.listens.highlights() && !source.style.effects.steady;
    let interactive = !source.state.disabled && (lit || shown.is_some());
    // Fields change only their border under the pointer, as in egui, iced and Material, and a text area or an
    // editor does not change at all: lighting a whole page of text for a pointer that merely crosses it is noise.
    let (pointer_lights, border_only) = match source.role {
        Role::TextArea => (false, false),
        Role::TextInput | Role::ComboBox | Role::SpinButton => (true, true),
        _ => (true, false),
    };
    let pointer = if !interactive || !pointer_lights {
        None
    } else if shown == Some(Shown::Pressed) || interaction.pressed.as_ref() == Some(key) {
        Some("pressed")
    } else if shown == Some(Shown::Hovered) || interaction.hover.as_ref() == Some(key) {
        Some("hover")
    } else {
        None
    };
    with_variants(style, theme, selected, pointer, border_only)
}

fn with_variants<'s>(
    style: Cow<'s, Style>,
    theme: &Theme,
    first: Option<&str>,
    then: Option<&str>,
    border_only: bool,
) -> Cow<'s, Style> {
    if first.is_none() && then.is_none() {
        return style;
    }
    let defined = |name: String| {
        let candidate = Token::new(name);
        theme.optional_color(&candidate).is_some().then_some(candidate)
    };
    let variant = |token: Option<Token>, pointer: bool| {
        token.map(|base| {
            let base = first
                .and_then(|suffix| defined(format!("{}-{suffix}", base.as_str())))
                .unwrap_or(base);
            then.filter(|_| pointer)
                .and_then(|suffix| defined(format!("{}-{suffix}", base.as_str())))
                .unwrap_or(base)
        })
    };
    let mut style = style.into_owned();
    style.fill = variant(style.fill.take(), !border_only);
    style.border = variant(style.border.take(), true);
    style.foreground = variant(style.foreground.take(), !border_only);
    Cow::Owned(style)
}
