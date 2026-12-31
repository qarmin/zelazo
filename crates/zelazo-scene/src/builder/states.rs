use std::borrow::Cow;

use zelazo_ir::{Diagnostic, Interaction, Node, NodeKey, Role, Shown, Style, Token};
use zelazo_layout::NodeLayout;
use zelazo_theme::{Color, Theme};

use crate::inherit::TextStyle;

const SELECTED: &str = "selected";
const HOVER: &str = "hover";
const PRESSED: &str = "pressed";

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

/// The node inside this one that takes the focus for it, when the pointer or the focus is on either: a box around a field
/// (`input_group`) shows the states of the field.
pub(super) fn boxed_target<'s>(
    source: &'s Node,
    placed: &NodeLayout,
    nodes: &[NodeLayout],
    interaction: &Interaction,
) -> Option<&'s NodeKey> {
    let target = source.forward_focus()?;
    let touched = [&interaction.hover, &interaction.pressed, &interaction.focus];
    if !touched
        .into_iter()
        .flatten()
        .any(|key| *key == placed.key || key == target)
    {
        return None;
    }
    // In tree order a subtree is the run of nodes after its root whose parents are inside it.
    let mut inside = nodes
        .iter()
        .skip(placed.index + 1)
        .take_while(|node| node.parent.is_some_and(|parent| parent >= placed.index));
    inside.any(|node| node.key == *target).then_some(target)
}

/// `style` with the colors of the state the node is in: inside a selected node every color takes its `-selected`
/// variant, and on top of that inside a disabled one its `-disabled` variant, else the `-hover` or `-pressed` one of the
/// node itself or the one a part belongs to (`surface-selected-hover`). A variant the theme lacks leaves the color.
pub(super) fn with_interaction<'s>(
    style: Cow<'s, Style>,
    (source, key, target): (&Node, &NodeKey, Option<&NodeKey>),
    inherited: &TextStyle,
    interaction: &Interaction,
    theme: &Theme,
) -> Cow<'s, Style> {
    let selected = inherited.selected.then_some(SELECTED);
    if inherited.disabled {
        return with_variants(style, theme, selected, Some("disabled"), false);
    }
    let shown = source.style.effects.shown;
    let lit = (source.listens.highlights() || target.is_some()) && !source.style.effects.steady;
    let is_on = |place: &Option<NodeKey>| {
        place
            .as_ref()
            .is_some_and(|place| place == key || Some(place) == target)
    };
    let interactive = !source.state.disabled && (lit || shown.is_some());
    // Fields change only their border under the pointer, as in egui, iced and Material, and a text area or an
    // editor does not change at all: lighting a whole page of text for a pointer that merely crosses it is noise.
    let (pointer_lights, border_only) = match source.role {
        _ if source.style.effects.lit_whole => (true, false),
        Role::TextArea | Role::SelectableText => (false, false),
        Role::TextInput | Role::ComboBox | Role::SpinButton => (true, true),
        _ if target.is_some() || (shown.is_some() && source.forward_focus().is_some()) => (true, true),
        _ => (true, false),
    };
    let pointer = if !interactive || !pointer_lights {
        None
    } else if shown == Some(Shown::Pressed) || is_on(&interaction.pressed) {
        Some(PRESSED)
    } else if shown == Some(Shown::Hovered) || is_on(&interaction.hover) {
        Some(HOVER)
    } else {
        None
    };
    with_variants(style, theme, selected, pointer, border_only)
}

/// The color a part of a text names, inside a selected node its `-selected` variant (`accent_text-selected-hover` or
/// `accent_text-selected` for `accent_text-hover`). Not the `-disabled` one: that of an accent is meant for the fill of a
/// button and would hide the letters.
pub(crate) fn part_color(token: &Token, theme: &Theme, selected: bool) -> Result<Color, Diagnostic> {
    if !selected {
        return theme.color(token);
    }
    let under_pointer = token
        .as_str()
        .rsplit_once('-')
        .filter(|(_, state)| [HOVER, PRESSED].contains(state));
    let variant = match under_pointer {
        Some((base, state)) => variant_of(&Token::new(base.to_owned()), theme, Some(SELECTED))
            .map(|base| variant_of(&base, theme, Some(state)).unwrap_or(base)),
        None => variant_of(token, theme, Some(SELECTED)),
    };
    theme.color(variant.as_ref().unwrap_or(token))
}

/// The token of `base` with the suffix of a state, when the theme has it.
fn variant_of(base: &Token, theme: &Theme, suffix: Option<&str>) -> Option<Token> {
    let candidate = Token::new(format!("{}-{}", base.as_str(), suffix?));
    theme.optional_color(&candidate).is_some().then_some(candidate)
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
    let variant = |token: Option<Token>, pointer: bool| {
        token.map(|base| {
            let base = variant_of(&base, theme, first).unwrap_or(base);
            variant_of(&base, theme, then.filter(|_| pointer)).unwrap_or(base)
        })
    };
    let mut style = style.into_owned();
    style.fill = variant(style.fill.take(), !border_only);
    style.border = variant(style.border.take(), true);
    style.foreground = variant(style.foreground.take(), !border_only);
    Cow::Owned(style)
}
