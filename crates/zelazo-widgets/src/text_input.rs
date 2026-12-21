use std::ops::Range;

use zelazo_app::{Element, Space, ViewCx};
use zelazo_behavior::{byte_to_char, ensure_visible};
use zelazo_ir::{
    Align, Dimension, Edges, LayoutStyle, NodeKey, Overflow, Position, Role, Size, State, Style, Token, Value,
    tokens::{color, radius, typography},
};
use zelazo_theme::ControlSizes;

use crate::style::{boxed, token};

const CARET_WIDTH: f32 = 1.0;
/// How many characters wide a field is when its application does not say, as a browser's `<input size>`.
const DEFAULT_WIDTH_CHARS: u32 = 20;
/// The character whose width stands for the width of every character of a field.
const WIDTH_PROBE: char = '0';
/// Thickness of the line under text an input method is composing, and under its active segment (egui's widths).
const COMPOSITION_LINE: f32 = 1.0;
const ACTIVE_SEGMENT_LINE: f32 = 2.0;
/// What a masked field shows for every character of its value.
const MASK: char = '\u{2022}';
/// The scroll request of a field that lost focus: it shows the start of its value, like a browser's input. It differs
/// from every caret request, so the caret is revealed again when focus comes back.
const BACK_TO_START: u64 = u64::MAX;

/// How a field looks: its box, its text and where the text stands in the box. The default is the look of the
/// bundled themes; an application with a design of its own gives every field its own.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldLook {
    /// The box: fill, border, radius.
    pub style: Style,
    pub typography: Token,
    /// The text, and the caret unless `caret` names its own color.
    pub text: Token,
    /// The caret's own color (Material's text field has a caret in the primary color over dark text).
    pub caret: Option<Token>,
    pub placeholder: Token,
    pub disabled_text: Token,
    /// The border of a field whose value is not accepted.
    pub invalid: Token,
    pub selection: Token,
    /// The letters of the selected text; they keep `text` when the theme does not define this token.
    pub selected_text: Token,
    /// Room between the box and the text.
    pub padding: Edges<f32>,
    /// The least height of the box; the caret and the selection are as high as what the padding leaves of it.
    pub height: f32,
}

impl FieldLook {
    pub(crate) fn caret_color(&self) -> &Token {
        self.caret.as_ref().unwrap_or(&self.text)
    }
}

impl FieldLook {
    /// The stock look with the control sizes and spacing of the context's theme.
    pub fn of(cx: &ViewCx) -> Self {
        let sizes = cx.controls();
        Self {
            padding: Edges::symmetric(sizes.padding_y, cx.space(Space::Md)),
            height: sizes.height,
            ..Self::default()
        }
    }
}

impl Default for FieldLook {
    fn default() -> Self {
        let sizes = ControlSizes::default();
        Self {
            style: boxed(color::SURFACE, Some(color::BORDER), radius::SM),
            typography: token(typography::BODY),
            text: token(color::ON_SURFACE),
            caret: None,
            placeholder: token(color::ON_SURFACE_MUTED),
            disabled_text: token(color::ON_SURFACE_MUTED),
            invalid: token(color::DANGER),
            selection: token(color::SELECTION),
            selected_text: token(color::TEXT_SELECTED),
            padding: Edges::symmetric(sizes.padding_y, 12.0),
            height: sizes.height,
        }
    }
}

zelazo_ir::named_enum! {
    /// What a field draws over its text; the name ends the node's key.
    enum Mark: "mark" {
        Selection => "selection",
        Composition => "composition",
        ActiveSegment => "composition-active",
        Caret => "caret",
    }
}

/// A single line text field. The application owns the text; the field only shows it and reports changes.
/// Caret, selection and editing live in `zelazo-behavior::TextField` and the UI store; the field draws the caret
/// and the selection it reads from there while it has focus.
pub struct TextInput<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    name: String,
    value: String,
    placeholder: Option<String>,
    disabled: bool,
    invalid: bool,
    read_only: bool,
    masked: bool,
    width_chars: u32,
    centered_in: Option<f32>,
    look: Option<FieldLook>,
}

/// What a focused field shows: its value with the text an input method is composing put in at the caret.
pub(crate) struct Shown {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
    /// The bytes of `text` that are being composed and not yet in the value.
    pub composed: Option<Range<usize>>,
    /// The bytes of `text` the input method converts now, within `composed`.
    pub segment: Option<Range<usize>>,
}

impl Shown {
    /// The selected bytes of `text`, `None` without a selection.
    pub fn selected(&self) -> Option<Range<usize>> {
        (self.caret != self.anchor).then(|| self.caret.min(self.anchor)..self.caret.max(self.anchor))
    }
}

/// `style` with the selected letters of `shown` in the look's color for them, when the theme has that color.
pub(crate) fn with_selected_letters(cx: &ViewCx, style: Style, shown: Option<&Shown>, look: &FieldLook) -> Style {
    match shown.and_then(Shown::selected) {
        Some(range) if cx.theme().optional_color(&look.selected_text).is_some() => {
            style.text_color(range, look.selected_text.clone())
        }
        _ => style,
    }
}

/// What the field `key` with `value` shows while it has focus; `None` without focus.
pub(crate) fn shown_with_focus(cx: &ViewCx, key: &str, value: &str) -> Option<Shown> {
    let cursor = cx.caret(key)?;
    let composition = cx.composition(key).filter(|(text, _)| !text.is_empty());
    Some(match (composition, value.split_at_checked(cursor.caret)) {
        (Some((composed, inner)), Some((head, tail))) => Shown {
            text: format!("{head}{composed}{tail}"),
            caret: head.len() + inner,
            anchor: head.len() + inner,
            composed: Some(head.len()..head.len() + composed.len()),
            segment: cx
                .composition_segment(key)
                .map(|segment| head.len() + segment.start..head.len() + segment.end),
        },
        _ => Shown {
            text: value.to_owned(),
            caret: cursor.caret,
            anchor: cursor.anchor,
            composed: None,
            segment: None,
        },
    })
}

pub fn text_input<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    name: impl Into<String>,
    value: impl Into<String>,
) -> TextInput<'a> {
    TextInput {
        cx,
        key,
        name: name.into(),
        value: value.into(),
        placeholder: None,
        disabled: false,
        invalid: false,
        read_only: false,
        masked: false,
        width_chars: DEFAULT_WIDTH_CHARS,
        centered_in: None,
        look: None,
    }
}

impl TextInput<'_> {
    /// Shown in the muted color while the field is empty.
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The value is not accepted: the border turns `FieldLook::invalid` and the node says so (`State::invalid`).
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Text that can be selected and copied but not changed, as a summary line.
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// A dot for every character, as a password is shown. The value of the node is still the text itself.
    #[must_use]
    pub fn masked(mut self, masked: bool) -> Self {
        self.masked = masked;
        self
    }

    /// The field is at least `chars` characters wide (20 by default), measured with its typography as `0` characters
    /// and its padding, whether it is empty or typed into; in a column it still stretches, past it long text widens it.
    #[must_use]
    pub fn width_chars(mut self, chars: u32) -> Self {
        self.width_chars = chars;
        self
    }

    /// The text sits in the middle of `width` (the room between the paddings of a field of a fixed width) while it fits;
    /// longer text starts at the left padding and scrolls as usual.
    #[must_use]
    pub fn centered_in(mut self, width: f32) -> Self {
        self.centered_in = Some(width);
        self
    }

    /// The look of an application's own design instead of the bundled one.
    #[must_use]
    pub fn look(mut self, look: FieldLook) -> Self {
        self.look = Some(look);
        self
    }

    /// The text as the field shows it: itself, or a dot for each of its characters.
    fn veiled(&self, text: &str) -> String {
        if self.masked {
            text.chars().map(|_| MASK).collect()
        } else {
            text.to_owned()
        }
    }

    /// Attach `on_input` and `on_submit` from [`ElementExt`](crate::ElementExt) to the result.
    pub fn build<Msg>(mut self) -> Element<Msg> {
        let mut look = self.look.take().unwrap_or_else(|| FieldLook::of(self.cx));
        let shown = if self.disabled { None } else { self.shown() };
        look.padding.left += self.centering(&look, shown.as_ref());
        let composing = shown.as_ref().is_some_and(|shown| shown.composed.is_some());
        let shown_placeholder = (self.value.is_empty() && !composing)
            .then_some(self.placeholder.as_deref())
            .flatten();
        let text_key = NodeKey::joined(self.key, "-text");
        let lettered = |color: &Token| Style {
            foreground: Some(color.clone()),
            typography: Some(look.typography.clone()),
            ..Style::default()
        };
        let text = match shown_placeholder {
            Some(placeholder) => Element::text(text_key, placeholder.to_owned()).style(lettered(&look.placeholder)),
            None => Element::text(
                text_key,
                shown
                    .as_ref()
                    .map_or_else(|| self.veiled(&self.value), |shown| shown.text.clone()),
            )
            .style(with_selected_letters(
                self.cx,
                lettered(if self.disabled { &look.disabled_text } else { &look.text }),
                shown.as_ref(),
                &look,
            )),
        }
        .layout(LayoutStyle {
            shrink: 0.0,
            ..LayoutStyle::default()
        });
        let layout = LayoutStyle {
            padding: look.padding,
            min_size: Size {
                width: self.least_width(&look),
                height: Dimension::Px(look.height),
            },
            align_items: Align::Center,
            overflow_x: Overflow::ScrollHidden,
            ..LayoutStyle::default()
        };
        let mut style = look.style.clone();
        if self.disabled {
            style.foreground = Some(look.disabled_text.clone());
        } else if self.invalid {
            style.border = Some(look.invalid.clone());
        }
        let marks = shown.as_ref().map_or_default(|shown| self.marks(shown, &look));
        let (selection, caret): (Vec<_>, Vec<_>) = marks.into_iter().partition(|(is_caret, _)| !is_caret);
        let children = selection
            .into_iter()
            .chain([(false, text)])
            .chain(caret)
            .map(|(_, element)| element);
        let reveal = match &shown {
            Some(shown) => self.reveal(shown, &look),
            None => (self.cx.scroll(self.key).x != 0.0).then_some((BACK_TO_START, 0.0)),
        };
        let field = Element::new(self.key, Role::TextInput)
            .named(self.name)
            .state(State {
                disabled: self.disabled,
                invalid: self.invalid,
                read_only: self.read_only,
                value: Some(Value::Text(self.value)),
                ..State::default()
            })
            .layout(layout)
            .style(style)
            .with_children(children);
        let field = if self.masked {
            field.input_mode(zelazo_ir::InputMode::Password)
        } else {
            field
        };
        match reveal {
            Some((request, x)) => field.scroll_to_point(request, f64::from(x), 0.0),
            None => field,
        }
    }

    /// How far the text moves right of the left padding to stand in the middle of `centered_in`.
    fn centering(&self, look: &FieldLook, shown: Option<&Shown>) -> f32 {
        let Some(inner) = self.centered_in else {
            return 0.0;
        };
        let text = match (&self.placeholder, shown) {
            (Some(placeholder), _) if self.value.is_empty() => placeholder.clone(),
            (_, Some(shown)) => shown.text.clone(),
            _ => self.veiled(&self.value),
        };
        self.cx
            .caret_offsets(&text, look.typography.as_str())
            .and_then(|offsets| offsets.last().copied())
            .map_or(0.0, |width| ((inner - width) / 2.0).max(0.0))
    }

    /// The padding and `width_chars` probe characters; `Auto` without a text engine or for no characters.
    fn least_width(&self, look: &FieldLook) -> Dimension {
        let probe: String = std::iter::repeat_n(WIDTH_PROBE, self.width_chars as usize).collect();
        match self
            .cx
            .caret_offsets(&probe, look.typography.as_str())
            .and_then(|offsets| offsets.last().copied())
        {
            Some(text) if self.width_chars > 0 => Dimension::Px(text + look.padding.left + look.padding.right),
            _ => Dimension::Auto,
        }
    }

    /// `None` without focus.
    fn shown(&self) -> Option<Shown> {
        let shown = shown_with_focus(self.cx, self.key, &self.value)?;
        if !self.masked {
            return Some(shown);
        }
        // Every character became a dot, so a place in the text is that many dots in.
        let dots = |byte: usize| byte_to_char(&shown.text, byte) * MASK.len_utf8();
        Some(Shown {
            caret: dots(shown.caret),
            anchor: dots(shown.anchor),
            composed: shown.composed.as_ref().map(|range| dots(range.start)..dots(range.end)),
            segment: shown.segment.as_ref().map(|range| dots(range.start)..dots(range.end)),
            text: self.veiled(&shown.text),
        })
    }

    /// Where a focused field must be scrolled so that its caret shows. The request number changes with the caret
    /// and the text, so wheel scrolling in between is left alone.
    fn reveal(&self, shown: &Shown, look: &FieldLook) -> Option<(u64, f32)> {
        let offsets = self.cx.caret_offsets(&shown.text, look.typography.as_str())?;
        let width = self.cx.viewport(self.key)?.width;
        let index = byte_to_char(&shown.text, shown.caret).min(offsets.len().saturating_sub(1));
        let (caret, end) = (*offsets.get(index)?, *offsets.last()?);
        let viewport = (width - look.padding.left - look.padding.right).max(CARET_WIDTH);
        let x = ensure_visible(
            self.cx.scroll(self.key).x,
            f64::from(caret),
            f64::from(CARET_WIDTH),
            f64::from(end + CARET_WIDTH),
            f64::from(viewport),
        ) as f32;
        Some((((shown.caret as u64) << 32) ^ shown.text.len() as u64, x))
    }

    /// The selection box, the line under composed text and the caret (flagged `true`) of a focused field, placed
    /// with the offsets of the shaped text; nothing without a text engine.
    fn marks<Msg>(&self, shown: &Shown, look: &FieldLook) -> Vec<(bool, Element<Msg>)> {
        let Some(offsets) = self.cx.caret_offsets(&shown.text, look.typography.as_str()) else {
            return Vec::new();
        };
        let x_of = |byte: usize| {
            let index = byte_to_char(&shown.text, byte).min(offsets.len().saturating_sub(1));
            offsets.get(index).copied().unwrap_or(0.0)
        };
        let (caret, anchor) = (x_of(shown.caret), x_of(shown.anchor));
        let left = look.padding.left;
        let line_height = look.height - look.padding.top - look.padding.bottom;
        let mark = |which: Mark, x: f32, width: f32, (top, height): (f32, f32), fill: &Token| {
            let role = if which == Mark::Caret { Role::Caret } else { Role::Group };
            Element::new(NodeKey::formatted(format_args!("{}-{which}", self.key)), role)
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges {
                        top: Some(look.padding.top + top),
                        left: Some(left + x),
                        right: None,
                        bottom: None,
                    },
                    size: Size {
                        width: Dimension::Px(width),
                        height: Dimension::Px(height),
                    },
                    ..LayoutStyle::default()
                })
                .style(Style {
                    fill: Some(fill.clone()),
                    ..Style::default()
                })
        };
        let whole = (0.0, line_height);
        let mut marks = Vec::new();
        if shown.caret != shown.anchor {
            let (from, to) = (caret.min(anchor), caret.max(anchor));
            marks.push((false, mark(Mark::Selection, from, to - from, whole, &look.selection)));
        }
        if let Some(composed) = &shown.composed {
            let (a, b) = (x_of(composed.start), x_of(composed.end));
            let (from, to) = (a.min(b), a.max(b));
            let under = (line_height - COMPOSITION_LINE, COMPOSITION_LINE);
            marks.push((false, mark(Mark::Composition, from, to - from, under, &look.text)));
        }
        if let Some(segment) = &shown.segment {
            let (a, b) = (x_of(segment.start), x_of(segment.end));
            let (from, to) = (a.min(b), a.max(b));
            let under = (line_height - ACTIVE_SEGMENT_LINE, ACTIVE_SEGMENT_LINE);
            marks.push((false, mark(Mark::ActiveSegment, from, to - from, under, &look.text)));
        }
        marks.push((true, mark(Mark::Caret, caret, CARET_WIDTH, whole, look.caret_color())));
        marks
    }
}

#[cfg(test)]
#[path = "text_input_tests.rs"]
mod tests;
