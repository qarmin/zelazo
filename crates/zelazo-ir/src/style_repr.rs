use std::{
    hash::{Hash, Hasher},
    ops::{Deref, DerefMut},
};

use serde::{Deserialize, Serialize};

use crate::{
    BorderOpening, Style, Token, WritingDirection,
    style::{Corners, FocusRing, MediaFit, Px, Sampling, Shown, Transform, Travel},
    text_style::{TextDecoration, TextPlacement, TextSpan},
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Effects {
    pub variant: Option<Token>,
    pub elevation: Option<Token>,
    pub motion: Option<Token>,
    /// Percent (0 to 100) of the node's and its subtree's opacity; with a motion it fades rather than jumps.
    pub opacity: Option<u8>,
    /// How wide the `border` is; [`crate::BORDER_WIDTH`] without it.
    pub border_width: Option<Px>,
    /// A dashed `border`: dashes this long with gaps this long, from the end of the top left corner clockwise.
    pub border_dash: Option<[Px; 2]>,
    /// Where the `border` is open; all around the box without it.
    pub border_open: Option<BorderOpening>,
    /// The corners `radius` rounds; all of them without it.
    pub corners: Option<Corners>,
    /// How a text node sets its text in its box.
    pub text: Option<TextPlacement>,
    /// How far below where its box sets it a text node draws its text (above for a negative value), the box staying
    /// where layout put it: a baseline that has to match another toolkit's to the pixel.
    pub text_shift: Option<Px>,
    /// Parts of a text node's text in other colors than its foreground.
    pub text_spans: Vec<TextSpan>,
    pub text_decoration: TextDecoration,
    /// How a video node puts a frame of another shape into its box; stretched over it without it.
    pub fit: Option<MediaFit>,
    /// How an image node samples its picture scaled to another size; blended without it.
    pub sampling: Option<Sampling>,
    pub focus_ring: Option<FocusRing>,
    /// Painted hovered or pressed without the pointer.
    pub shown: Option<Shown>,
    /// Hovered and pressed together with the nearest ancestor that hears the pointer: the box of a checkbox, the
    /// track of a slider.
    pub part: bool,
    /// Never lit by the pointer (no `-hover` or `-pressed` colors) although it listens to it: the frame of a list whose
    /// rows are lit instead.
    pub steady: bool,
    /// The `-hover` and `-pressed` colors change the fill and the text of a field too, not only its border.
    pub lit_whole: bool,
    /// Drawn moved and scaled against its box, with its subtree.
    pub transform: Option<Transform>,
    /// Where a node with a motion of its own is drawn when it appears, moving from there to its `transform`.
    pub enter: Option<Transform>,
    /// Whether a node with a motion of its own whose laid out box moves (another parent, another place) is drawn going
    /// there from the old one.
    pub travel: Travel,
    /// The direction of the text and rows of the node and its subtree.
    pub direction: Option<WritingDirection>,
    /// What lies under the node's box is drawn blurred by this standard deviation (a frosted panel).
    pub backdrop_blur: Option<Px>,
    /// The node and its subtree take their colors from this theme, which the view registered by its name
    /// (`ViewCx::themed`); sizes, type and motion stay those of the window's theme.
    pub theme: Option<String>,
}

static NO_EFFECTS: Effects = Effects {
    variant: None,
    elevation: None,
    motion: None,
    opacity: None,
    border_width: None,
    border_dash: None,
    border_open: None,
    corners: None,
    text: None,
    text_shift: None,
    text_spans: Vec::new(),
    text_decoration: TextDecoration::NONE,
    fit: None,
    sampling: None,
    focus_ring: None,
    shown: None,
    part: false,
    steady: false,
    lit_whole: false,
    transform: None,
    enter: None,
    travel: Travel::Jumps,
    direction: None,
    backdrop_blur: None,
    theme: None,
};

/// `Effects` allocated only once something writes to them; an empty slot reads as no effects.
#[derive(Clone, Debug, Default)]
pub struct EffectsSlot(Option<Box<Effects>>);

impl Deref for EffectsSlot {
    type Target = Effects;

    fn deref(&self) -> &Effects {
        self.0.as_deref().unwrap_or(&NO_EFFECTS)
    }
}

impl DerefMut for EffectsSlot {
    fn deref_mut(&mut self) -> &mut Effects {
        self.0.get_or_insert_default()
    }
}

impl PartialEq for EffectsSlot {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for EffectsSlot {}

impl Hash for EffectsSlot {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (**self).hash(state);
    }
}

impl From<Effects> for EffectsSlot {
    fn from(effects: Effects) -> Self {
        Self((effects != NO_EFFECTS).then(|| Box::new(effects)))
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct StyleRepr {
    #[serde(skip_serializing_if = "Option::is_none")]
    variant: Option<Token>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fill: Option<Token>,
    #[serde(skip_serializing_if = "Option::is_none")]
    foreground: Option<Token>,
    #[serde(skip_serializing_if = "Option::is_none")]
    border: Option<Token>,
    #[serde(skip_serializing_if = "Option::is_none")]
    radius: Option<Token>,
    #[serde(skip_serializing_if = "Option::is_none")]
    elevation: Option<Token>,
    #[serde(skip_serializing_if = "Option::is_none")]
    typography: Option<Token>,
    #[serde(skip_serializing_if = "Option::is_none")]
    motion: Option<Token>,
    #[serde(skip_serializing_if = "Option::is_none")]
    opacity: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    border_width: Option<Px>,
    #[serde(skip_serializing_if = "Option::is_none")]
    border_dash: Option<[Px; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    border_open: Option<BorderOpening>,
    #[serde(skip_serializing_if = "Option::is_none")]
    corners: Option<Corners>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<TextPlacement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text_shift: Option<Px>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    text_spans: Vec<TextSpan>,
    #[serde(skip_serializing_if = "TextDecoration::is_none")]
    text_decoration: TextDecoration,
    #[serde(skip_serializing_if = "Option::is_none")]
    fit: Option<MediaFit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sampling: Option<Sampling>,
    #[serde(skip_serializing_if = "Option::is_none")]
    focus_ring: Option<FocusRing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shown: Option<Shown>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    part: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    steady: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    lit_whole: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    transform: Option<Transform>,
    #[serde(skip_serializing_if = "Option::is_none")]
    enter: Option<Transform>,
    #[serde(skip_serializing_if = "Travel::is_jump")]
    travel: Travel,
    #[serde(skip_serializing_if = "Option::is_none")]
    direction: Option<WritingDirection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    backdrop_blur: Option<Px>,
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<String>,
}

impl From<StyleRepr> for Style {
    fn from(repr: StyleRepr) -> Self {
        Self {
            fill: repr.fill,
            foreground: repr.foreground,
            border: repr.border,
            radius: repr.radius,
            typography: repr.typography,
            effects: Effects {
                variant: repr.variant,
                elevation: repr.elevation,
                motion: repr.motion,
                opacity: repr.opacity,
                border_width: repr.border_width,
                border_dash: repr.border_dash,
                border_open: repr.border_open,
                corners: repr.corners,
                text: repr.text,
                text_shift: repr.text_shift,
                text_spans: repr.text_spans,
                text_decoration: repr.text_decoration,
                fit: repr.fit,
                sampling: repr.sampling,
                focus_ring: repr.focus_ring,
                shown: repr.shown,
                part: repr.part,
                steady: repr.steady,
                lit_whole: repr.lit_whole,
                transform: repr.transform,
                enter: repr.enter,
                travel: repr.travel,
                direction: repr.direction,
                backdrop_blur: repr.backdrop_blur,
                theme: repr.theme,
            }
            .into(),
        }
    }
}

impl From<Style> for StyleRepr {
    fn from(style: Style) -> Self {
        let effects = style.effects.0.map_or_default(|effects| *effects);
        Self {
            variant: effects.variant,
            fill: style.fill,
            foreground: style.foreground,
            border: style.border,
            radius: style.radius,
            elevation: effects.elevation,
            typography: style.typography,
            motion: effects.motion,
            opacity: effects.opacity,
            border_width: effects.border_width,
            border_dash: effects.border_dash,
            border_open: effects.border_open,
            corners: effects.corners,
            text: effects.text,
            text_shift: effects.text_shift,
            text_spans: effects.text_spans,
            text_decoration: effects.text_decoration,
            fit: effects.fit,
            sampling: effects.sampling,
            focus_ring: effects.focus_ring,
            shown: effects.shown,
            part: effects.part,
            steady: effects.steady,
            lit_whole: effects.lit_whole,
            transform: effects.transform,
            enter: effects.enter,
            travel: effects.travel,
            direction: effects.direction,
            backdrop_blur: effects.backdrop_blur,
            theme: effects.theme,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_written_back_to_none_leave_the_default_style() {
        let mut style = Style::default();
        style.effects.opacity = Some(50);
        assert!(!style.is_default());
        style.effects.opacity = None;
        assert!(style.is_default());
        assert_eq!(serde_json::to_string(&style).unwrap(), "{}");
    }

    #[test]
    fn effects_keep_their_names_and_place_in_json() {
        let mut style = Style {
            fill: Some(Token::new("color.surface")),
            typography: Some(Token::new("typography.body")),
            ..Style::default()
        };
        style.effects.variant = Some(Token::new("hover"));
        style.effects.elevation = Some(Token::new("elevation.low"));
        style.effects.opacity = Some(40);
        let json = serde_json::to_string(&style).unwrap();
        assert_eq!(
            json,
            r#"{"variant":"hover","fill":"color.surface","elevation":"elevation.low","typography":"typography.body","opacity":40}"#
        );
        assert_eq!(serde_json::from_str::<Style>(&json).unwrap(), style);
    }
}
