use std::ops::Range;

use zelazo_app::{Element, ViewCx};
use zelazo_behavior::{byte_to_char, ensure_visible};
use zelazo_ir::{
    Align, Dimension, Edges, LayoutStyle, NodeKey, Overflow, Position, Role, Size, State, Style, TextAlign, Token,
    Value, WritingDirection,
};

use crate::field_look::FieldLook;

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
/// The scroll request of a field that Ctrl+A selected whole, which scrolls nothing; the caret is revealed by the next one.
pub(crate) const ALL_SELECTED: u64 = u64::MAX - 1;

zelazo_ir::named_enum! {
    /// What a field draws over its text; the name ends the node's key.
    enum Mark: "mark" {
        Selection => "selection",
        Composition => "composition",
        ActiveSegment => "composition-active",
        Caret => "caret",
        Drop => "drop",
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
    align: TextAlign,
    max_chars: u32,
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

impl Shown {
    /// `value` with a caret at the byte `at`.
    pub(crate) fn at(value: &str, at: usize) -> Self {
        Self {
            text: value.to_owned(),
            caret: at,
            anchor: at,
            composed: None,
            segment: None,
        }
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
        align: TextAlign::Start,
        max_chars: 0,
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

    /// Where the text stands in a field wider than it (a sum at the right, a PIN in the middle); longer text starts at
    /// the left padding and scrolls as usual.
    #[must_use]
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    /// The most characters a user can type or paste here, what does not fit is left out; 0 is no limit. A longer value
    /// the application gives is shown whole and can only get shorter.
    #[must_use]
    pub fn max_chars(mut self, max: u32) -> Self {
        self.max_chars = max;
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
    pub fn build<Msg>(self) -> Element<Msg> {
        self.build_with_popup(None)
    }

    /// [`Self::build`] with an element hung on the caret, such as the list of [`with_completion`](crate::with_completion);
    /// it is left out while the field shows no caret.
    pub fn build_with_popup<Msg>(mut self, popup: Option<Element<Msg>>) -> Element<Msg> {
        let from_right = self.cx.direction() == WritingDirection::Rtl;
        if from_right {
            self.align = match self.align {
                TextAlign::Start => TextAlign::End,
                TextAlign::Center => TextAlign::Center,
                TextAlign::End => TextAlign::Start,
            };
        }
        let mut look = self.look.take().unwrap_or_else(|| FieldLook::of(self.cx));
        let shown = if self.disabled { None } else { self.shown() };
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
        let drop = self.drop_mark(&look);
        look.padding.left += self.text_shift(&look, shown.as_ref());
        let marks = shown
            .as_ref()
            .map_or_default(|shown| self.marks(shown, &look, Mark::Caret));
        let (selection, caret): (Vec<_>, Vec<_>) = marks.into_iter().partition(|(is_caret, _)| !is_caret);
        let children = selection
            .into_iter()
            .map(|(_, element)| element)
            .chain(self.room(TextAlign::Start))
            .chain([text])
            .chain(self.room(TextAlign::End))
            .chain(
                caret
                    .into_iter()
                    .map(|(_, element)| element)
                    .zip([popup])
                    .map(|(caret, popup)| caret.with_children(popup)),
            )
            .chain(drop);
        let reveal = match &shown {
            Some(shown) => self.reveal(shown, &look),
            None if from_right => {
                self.cx.scrolls_with_text(self.key);
                Some((BACK_TO_START, f32::MAX))
            }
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
            .max_chars(self.max_chars)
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

    /// What takes the free room on the side the text is aligned away from. The text could not be padded there instead:
    /// a field as wide as its content would then never get narrower.
    fn room<Msg>(&self, side: TextAlign) -> Option<Element<Msg>> {
        let taken = self.align == TextAlign::Center || (self.align == TextAlign::End && side == TextAlign::Start);
        let name = if side == TextAlign::Start { "-before" } else { "-after" };
        taken.then(|| Element::container(NodeKey::joined(self.key, name)).grow())
    }

    /// How far right of the left padding the aligned text starts, for what is placed over it.
    fn text_shift(&self, look: &FieldLook, shown: Option<&Shown>) -> f32 {
        let share = match self.align {
            TextAlign::Start => return 0.0,
            TextAlign::Center => 0.5,
            TextAlign::End => 1.0,
        };
        let text = match (&self.placeholder, shown) {
            (Some(placeholder), Some(shown)) if shown.text.is_empty() => placeholder,
            (_, Some(shown)) => &shown.text,
            _ => return 0.0,
        };
        let width = self.cx.text_width(text, look.typography.as_str());
        match (width, self.cx.viewport(self.key)) {
            (Some(width), Some(field)) => {
                ((field.width - look.padding.left - look.padding.right - width) * share).max(0.0)
            }
            _ => 0.0,
        }
    }

    /// The padding and `width_chars` probe characters; `Auto` without a text engine or for no characters.
    fn least_width(&self, look: &FieldLook) -> Dimension {
        let probe: String = std::iter::repeat_n(WIDTH_PROBE, self.width_chars as usize).collect();
        match self.cx.text_width(&probe, look.typography.as_str()) {
            Some(text) if self.width_chars > 0 => Dimension::Px(text + look.padding.left + look.padding.right),
            _ => Dimension::Auto,
        }
    }

    /// Where selected text dragged over the field would go, with or without the focus.
    fn drop_mark<Msg>(&self, look: &FieldLook) -> Option<Element<Msg>> {
        let at = self.cx.text_drop(self.key)?;
        let shown = self.veiled_shown(Shown::at(&self.value, at));
        let mut look = look.clone();
        look.padding.left += self.text_shift(&look, Some(&shown));
        let (_, mark) = self.marks(&shown, &look, Mark::Drop).pop()?;
        Some(mark)
    }

    /// `None` without focus.
    fn shown(&self) -> Option<Shown> {
        shown_with_focus(self.cx, self.key, &self.value).map(|shown| self.veiled_shown(shown))
    }

    fn veiled_shown(&self, shown: Shown) -> Shown {
        if !self.masked {
            return shown;
        }
        // Every character became a dot, so a place in the text is that many dots in.
        let dots = |byte: usize| byte_to_char(&shown.text, byte) * MASK.len_utf8();
        Shown {
            caret: dots(shown.caret),
            anchor: dots(shown.anchor),
            composed: shown.composed.as_ref().map(|range| dots(range.start)..dots(range.end)),
            segment: shown.segment.as_ref().map(|range| dots(range.start)..dots(range.end)),
            text: self.veiled(&shown.text),
        }
    }

    /// Where a focused field must be scrolled so that its caret shows. The request number changes with the caret
    /// and the text, so wheel scrolling in between is left alone.
    fn reveal(&self, shown: &Shown, look: &FieldLook) -> Option<(u64, f32)> {
        if shown.text.is_empty() {
            // In sight in a field of any width, so the view is not built once more for the width of a new one.
            return Some((0, 0.0));
        }
        if self.cx.is_all_selected(self.key) {
            return Some((ALL_SELECTED, self.cx.scroll(self.key).x as f32));
        }
        let offsets = self.cx.caret_offsets(&shown.text, look.typography.as_str())?;
        let width = self.cx.viewport(self.key)?.width;
        let index = byte_to_char(&shown.text, shown.caret).min(offsets.len().saturating_sub(1));
        let caret = *offsets.get(index)?;
        let end = self.cx.text_width(&shown.text, look.typography.as_str())?;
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
    /// with the offsets of the shaped text; nothing without a text engine. `caret` is what the last mark is named.
    fn marks<Msg>(&self, shown: &Shown, look: &FieldLook, caret: Mark) -> Vec<(bool, Element<Msg>)> {
        let Some(offsets) = self.cx.caret_offsets(&shown.text, look.typography.as_str()) else {
            return Vec::new();
        };
        let x_of = |byte: usize| {
            let index = byte_to_char(&shown.text, byte).min(offsets.len().saturating_sub(1));
            offsets.get(index).copied().unwrap_or(0.0)
        };
        let boxes = |range: Range<usize>| {
            let chars = byte_to_char(&shown.text, range.start)..byte_to_char(&shown.text, range.end);
            let spans = self
                .cx
                .selected_spans(&shown.text, look.typography.as_str(), &chars, None);
            match spans {
                Some(spans) => spans.into_iter().map(|(_, left, right)| (left, right)).collect(),
                None => vec![(x_of(range.start), x_of(range.end))],
            }
        };
        let left = look.padding.left;
        let line_height = look.height - look.padding.top - look.padding.bottom;
        let mark = |which: Mark, part: usize, x: f32, width: f32, (top, height): (f32, f32), fill: &Token| {
            let role = if which == Mark::Caret { Role::Caret } else { Role::Group };
            let key = match part {
                0 => NodeKey::formatted(format_args!("{}-{which}", self.key)),
                _ => NodeKey::formatted(format_args!("{}-{which}-{part}", self.key)),
            };
            Element::new(key, role)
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
        let under = |thickness: f32| (line_height - thickness, thickness);
        let covered = [
            (Mark::Selection, shown.selected(), whole, &look.selection),
            (
                Mark::Composition,
                shown.composed.clone(),
                under(COMPOSITION_LINE),
                &look.text,
            ),
            (
                Mark::ActiveSegment,
                shown.segment.clone(),
                under(ACTIVE_SEGMENT_LINE),
                &look.text,
            ),
        ];
        let mut marks = Vec::new();
        for (which, range, across, fill) in covered {
            let parts = range.map_or_default(boxes).into_iter().enumerate();
            marks.extend(parts.map(|(part, (from, to))| (false, mark(which, part, from, to - from, across, fill))));
        }
        marks.push((
            true,
            mark(caret, 0, x_of(shown.caret), CARET_WIDTH, whole, look.caret_color()),
        ));
        marks
    }
}

#[cfg(test)]
#[path = "text_input_tests.rs"]
mod tests;
