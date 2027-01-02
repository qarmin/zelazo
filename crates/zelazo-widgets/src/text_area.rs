use zelazo_app::{Element, Space, ViewCx};
use zelazo_behavior::{byte_to_char, ensure_visible};
use zelazo_ir::{
    Dimension, Edges, FlexDirection, LayoutStyle, NodeKey, Overflow, Position, Role, Size, State, Style, TextAlign,
    TextOverflow, Token, Value,
};

use crate::{
    field_look::FieldLook,
    text_input::{ALL_SELECTED, Shown, shown_with_focus, with_selected_letters},
};

const CARET_WIDTH: f32 = 1.0;

/// A text field of several lines: the text wraps at the width of the box, Enter starts a new line, and a text
/// longer than the box scrolls down with the caret. The application owns the text, as with [`text_input`]
/// (`on_input` reports every change; Enter does not submit). The whole text is laid out, so what the user puts in stops
/// at 16 MiB (`W-APP-011`); a document belongs in a [`code_editor`](crate::code_editor()).
///
/// [`text_input`]: crate::text_input()
pub struct TextArea<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    name: String,
    value: String,
    placeholder: Option<String>,
    disabled: bool,
    invalid: bool,
    read_only: bool,
    max_chars: u32,
    align: TextAlign,
    vertical_align: TextAlign,
    look: Option<FieldLook>,
}

pub fn text_area<'a>(cx: &'a ViewCx, key: &'a str, name: impl Into<String>, value: impl Into<String>) -> TextArea<'a> {
    TextArea {
        cx,
        key,
        name: name.into(),
        value: value.into(),
        placeholder: None,
        disabled: false,
        invalid: false,
        read_only: false,
        max_chars: 0,
        align: TextAlign::Start,
        vertical_align: TextAlign::Start,
        look: None,
    }
}

/// One mark over the text: the caret, or a part of the selection.
struct Mark {
    name: String,
    x: f32,
    top: f32,
    width: f32,
    lines: u32,
    caret: bool,
}

impl TextArea<'_> {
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

    /// The most characters a user can type or paste here, line breaks among them; as
    /// [`TextInput::max_chars`](crate::TextInput::max_chars).
    #[must_use]
    pub fn max_chars(mut self, max: u32) -> Self {
        self.max_chars = max;
        self
    }

    /// Where each line of the text stands in the width of the area.
    #[must_use]
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    /// Where a text lower than the area stands in it; a longer one starts at the top and scrolls as usual.
    #[must_use]
    pub fn vertical_align(mut self, align: TextAlign) -> Self {
        self.vertical_align = align;
        self
    }

    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// The look of an application's own design; `height` is the height of the box.
    #[must_use]
    pub fn look(mut self, look: FieldLook) -> Self {
        self.look = Some(look);
        self
    }

    /// Attach `on_input` from [`ElementExt`](crate::ElementExt) to the result.
    pub fn build<Msg>(self) -> Element<Msg> {
        self.build_with_popup(None)
    }

    /// [`Self::build`] with an element hung on the caret, such as the list of [`with_completion`](crate::with_completion);
    /// it is left out while the field shows no caret.
    pub fn build_with_popup<Msg>(mut self, popup: Option<Element<Msg>>) -> Element<Msg> {
        let look = self.look.take().unwrap_or_else(|| {
            let pad = self.cx.space(Space::Md);
            FieldLook {
                padding: Edges::all(pad),
                height: 4.0 * self.cx.space(Space::Lg) + 2.0 * pad,
                ..FieldLook::default()
            }
        });
        let line_height = self
            .cx
            .theme()
            .typography(&look.typography)
            .map_or(20.0, |typography| typography.line_height);
        let shown = if self.disabled {
            None
        } else {
            shown_with_focus(self.cx, self.key, &self.value)
        };
        let text_key = NodeKey::joined(self.key, "-text");
        let lettered = |color: &Token| {
            Style {
                foreground: Some(color.clone()),
                typography: Some(look.typography.clone()),
                ..Style::default()
            }
            .text_align(self.align)
            .text_vertical(TextAlign::Start)
            .text_overflow(TextOverflow::BreakWords)
        };
        let composing = shown.as_ref().is_some_and(|shown| shown.composed.is_some());
        let placeholder = (self.value.is_empty() && !composing)
            .then_some(self.placeholder.as_deref())
            .flatten();
        let text = match placeholder {
            Some(placeholder) => Element::text(text_key, placeholder.to_owned()).style(lettered(&look.placeholder)),
            None => Element::text(
                text_key,
                shown
                    .as_ref()
                    .map_or_else(|| self.value.clone(), |shown| shown.text.clone()),
            )
            .style(with_selected_letters(
                self.cx,
                lettered(if self.disabled { &look.disabled_text } else { &look.text }),
                shown.as_ref(),
                &look,
            )),
        }
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        });
        let wrap_width = self
            .cx
            .wrap_width(self.key)
            .map(|width| (width - look.padding.left - look.padding.right).max(1.0));
        let marks = match (&shown, wrap_width) {
            (Some(shown), Some(width)) => self.marks(shown, &look, (width, line_height)),
            _ => Vec::new(),
        };
        let drop = self
            .cx
            .text_drop(self.key)
            .zip(wrap_width)
            .and_then(|(at, width)| {
                self.marks(&Shown::at(&self.value, at), &look, (width, line_height))
                    .pop()
            })
            .map(|mark| Mark {
                name: "drop".to_owned(),
                caret: false,
                ..mark
            });
        let reveal = marks.iter().find(|mark| mark.caret).map(|caret| {
            let height = self.cx.viewport(self.key).map_or(look.height, |size| size.height);
            let view = (height - look.padding.top - look.padding.bottom).max(line_height);
            let y = self.cx.scroll(self.key).y;
            if self.cx.is_all_selected(self.key) {
                return (ALL_SELECTED, y);
            }
            let y = ensure_visible(
                y,
                f64::from(caret.top),
                f64::from(line_height),
                f64::MAX,
                f64::from(view),
            );
            let request = shown
                .as_ref()
                .map_or(0, |shown| ((shown.caret as u64) << 32) ^ shown.text.len() as u64);
            (request, y)
        });
        let mut style = look.style.clone();
        if self.disabled {
            style.foreground = Some(look.disabled_text.clone());
        } else if self.invalid {
            style.border = Some(look.invalid.clone());
        }
        let (selection, caret): (Vec<_>, Vec<_>) = marks.into_iter().partition(|mark| !mark.caret);
        let fill = |mark: Mark, color: &Token| {
            Element::new(
                NodeKey::formatted(format_args!("{}-{}", self.key, mark.name)),
                if mark.caret { Role::Caret } else { Role::Group },
            )
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: Some(look.padding.top + mark.top),
                    left: Some(look.padding.left + mark.x),
                    right: None,
                    bottom: None,
                },
                size: Size {
                    width: Dimension::Px(mark.width),
                    height: Dimension::Px(mark.lines as f32 * line_height),
                },
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(color.clone()),
                ..Style::default()
            })
        };
        let mut children: Vec<Element<Msg>> = selection.into_iter().map(|mark| fill(mark, &look.selection)).collect();
        children.extend(self.room(TextAlign::Start));
        children.push(text);
        children.extend(self.room(TextAlign::End));
        children.extend(
            (caret.into_iter().zip([popup])).map(|(mark, popup)| fill(mark, look.caret_color()).with_children(popup)),
        );
        children.extend(drop.map(|mark| fill(mark, look.caret_color())));
        let field = Element::new(self.key, Role::TextArea)
            .named(self.name)
            .state(State {
                disabled: self.disabled,
                invalid: self.invalid,
                read_only: self.read_only,
                value: Some(Value::Text(self.value)),
                ..State::default()
            })
            .layout(LayoutStyle {
                padding: look.padding,
                direction: FlexDirection::Column,
                min_size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(look.height),
                },
                overflow_y: Overflow::ScrollHidden,
                ..LayoutStyle::default()
            })
            .style(style)
            .max_chars(self.max_chars)
            .with_children(children);
        match reveal {
            Some((request, y)) => field.scroll_to_point(request, 0.0, y),
            None => field,
        }
    }

    /// What takes the free room over or under a text that does not start at the top.
    fn room<Msg>(&self, side: TextAlign) -> Option<Element<Msg>> {
        let align = self.vertical_align;
        let taken = align == TextAlign::Center || (align == TextAlign::End && side == TextAlign::Start);
        let name = if side == TextAlign::Start { "-above" } else { "-below" };
        taken.then(|| Element::container(NodeKey::joined(self.key, name)).grow())
    }

    /// How far under the top padding a text of this height starts.
    fn room_above(&self, look: &FieldLook, text: f32) -> f32 {
        let share = match self.vertical_align {
            TextAlign::Start => return 0.0,
            TextAlign::Center => 0.5,
            TextAlign::End => 1.0,
        };
        let height = self.cx.viewport(self.key).map_or(look.height, |size| size.height);
        ((height - look.padding.top - look.padding.bottom - text) * share).max(0.0)
    }

    /// The caret and the selection of a focused area; nothing without a text engine. The selection is a box for its
    /// first and its last line and, where the text starts at the left, one for all lines between them, so selecting a
    /// long text costs no node per line.
    fn marks(&self, shown: &Shown, look: &FieldLook, (width, line_height): (f32, f32)) -> Vec<Mark> {
        // Before anything is typed the caret stands at the placeholder.
        let text = match &self.placeholder {
            Some(placeholder) if shown.text.is_empty() => placeholder,
            _ => &shown.text,
        };
        let Some(places) = self
            .cx
            .wrapped_carets(text, look.typography.as_str(), width, self.align)
        else {
            return Vec::new();
        };
        let place = |byte: usize| {
            let index = byte_to_char(&shown.text, byte).min(places.len().saturating_sub(1));
            places.get(index).copied().unwrap_or((0.0, 0))
        };
        let above = self.room_above(
            look,
            (places.last().map_or(0, |place| place.1) + 1) as f32 * line_height,
        );
        let top = |line: u32| above + line as f32 * line_height;
        // The start of a line, and its end where the line is aligned away from it. Lines go up along the places of a
        // text that runs from the left, which is the only one that asks for them.
        let left = |line: u32| {
            let first = places.partition_point(|place| place.1 < line);
            places.get(first).map_or(0.0, |place| place.0)
        };
        let right = |line: u32| match self.align {
            TextAlign::Center => width - left(line),
            TextAlign::Start | TextAlign::End => width,
        };
        let (caret, anchor) = (place(shown.caret), place(shown.anchor));
        let selected = |name: String, line: u32, (start, end): (f32, f32)| Mark {
            name,
            x: start,
            top: top(line),
            width: (end - start).max(0.0),
            lines: 1,
            caret: false,
        };
        let turning = shown.selected().and_then(|bytes| {
            let chars = byte_to_char(&shown.text, bytes.start)..byte_to_char(&shown.text, bytes.end);
            let wrapped = Some((width, self.align));
            self.cx
                .selected_spans(&shown.text, look.typography.as_str(), &chars, wrapped)
        });
        let mut marks = Vec::new();
        if let Some(spans) = turning {
            marks.extend(spans.into_iter().enumerate().map(|(part, (line, start, end))| {
                // A space at the end of a line hangs out of the area.
                selected(format!("selection-part-{part}"), line, (start, end.min(width)))
            }));
        } else if shown.caret != shown.anchor {
            let (from, to) = if (caret.1, caret.0) < (anchor.1, anchor.0) {
                (caret, anchor)
            } else {
                (anchor, caret)
            };
            let mut line = from.1;
            while line <= to.1 {
                let start = if line == from.1 { from.0 } else { left(line) };
                let end = if line == to.1 { to.0 } else { right(line) };
                let between = self.align == TextAlign::Start && from.1 < line && line < to.1;
                let lines = if between { to.1 - line } else { 1 };
                marks.push(Mark {
                    lines,
                    ..selected(format!("selection-{line}"), line, (start, end))
                });
                line += lines;
            }
        }
        marks.push(Mark {
            name: "caret".to_owned(),
            x: caret.0.min(width - CARET_WIDTH).max(0.0),
            top: top(caret.1),
            width: CARET_WIDTH,
            lines: 1,
            caret: true,
        });
        marks
    }
}

#[cfg(test)]
mod tests {
    use zelazo_ir::NodeKey;

    use super::*;

    #[test]
    fn an_area_is_a_wrapping_text_area_with_its_value() {
        let cx = ViewCx::default();
        let node = text_area(&cx, "note", "Note", "first\nsecond")
            .placeholder("Write")
            .build::<u8>()
            .build()
            .node;
        assert_eq!(node.role, Role::TextArea);
        assert_eq!(node.state.value, Some(Value::Text("first\nsecond".into())));
        let text = node.find(&NodeKey::new("note-text")).expect("the text");
        let placement = text.style.effects.text.expect("a placement");
        assert_eq!(placement.overflow, TextOverflow::BreakWords);
        assert_eq!(placement.vertical, TextAlign::Start);
        let empty = text_area(&cx, "note", "Note", "")
            .placeholder("Write")
            .build::<u8>()
            .build()
            .node;
        assert_eq!(
            empty.find(&NodeKey::new("note-text")).map(|text| &text.kind),
            Some(&zelazo_ir::Primitive::Text(zelazo_ir::TextContent::Literal(
                "Write".into()
            )))
        );
    }
}
