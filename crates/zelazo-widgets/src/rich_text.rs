use std::ops::Range;

use zelazo_app::{Element, ViewCx};
use zelazo_ir::{
    Cursor, Dimension, Edges, FocusRing, LayoutStyle, NodeKey, Position, Role, Shown, Size, State, Style, TextOverflow,
    TextPlacement, TextSpan, Token, Value,
    tokens::{color, typography},
};

use crate::style::token;

const LINK_HOVER: &str = "color.accent_text-hover";
const LINK_PRESSED: &str = "color.accent_text-pressed";

/// One run of a [`rich_text`]: its letters share a look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span<Msg> {
    text: String,
    strong: bool,
    emphasis: bool,
    code: bool,
    look: TextSpan,
    link: Option<Msg>,
}

impl<Msg> Span<Msg> {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            strong: false,
            emphasis: false,
            code: false,
            look: TextSpan::default(),
            link: None,
        }
    }

    pub fn strong(text: impl Into<String>) -> Self {
        Self::plain(text).bold()
    }

    pub fn emphasis(text: impl Into<String>) -> Self {
        Self::plain(text).italic()
    }

    pub fn code(text: impl Into<String>) -> Self {
        Self {
            code: true,
            ..Self::plain(text)
        }
    }

    /// Accent colored and underlined; a press of it, or Enter while it has the focus, sends `msg`.
    pub fn link(text: impl Into<String>, msg: Msg) -> Self {
        Self {
            link: Some(msg),
            ..Self::plain(text)
        }
    }

    #[must_use]
    pub fn bold(mut self) -> Self {
        self.strong = true;
        self
    }

    #[must_use]
    pub fn italic(mut self) -> Self {
        self.emphasis = true;
        self
    }

    #[must_use]
    pub fn muted(self) -> Self {
        self.color(color::ON_SURFACE_MUTED)
    }

    #[must_use]
    pub fn color(mut self, color: impl Into<Token>) -> Self {
        self.look.color = Some(color.into());
        self
    }

    /// A box of this color behind the letters: a mark of a highlighter, a name in a chat, a piece of code.
    #[must_use]
    pub fn fill(mut self, fill: impl Into<Token>) -> Self {
        self.look.fill = Some(fill.into());
        self
    }

    #[must_use]
    pub fn underlined(mut self) -> Self {
        self.look.underline = true;
        self
    }

    #[must_use]
    pub fn struck_out(mut self) -> Self {
        self.look.line_through = true;
        self
    }

    /// Another typography than the one of the text; a larger one makes its lines higher. It goes before `bold`, `italic`
    /// and `code`.
    #[must_use]
    pub fn typography(mut self, typography: impl Into<Token>) -> Self {
        self.look.typography = Some(typography.into());
        self
    }

    fn look(&self, cx: &ViewCx, key: &NodeKey, range: Range<usize>) -> TextSpan {
        let mut look = TextSpan {
            typography: self
                .look
                .typography
                .clone()
                .or_else(|| self.own_typography().map(token)),
            ..self.look.clone()
        };
        if self.link.is_some() {
            let shown = if cx.is_pressed(key.as_str()) {
                LINK_PRESSED
            } else if cx.is_hovered(key.as_str()) {
                LINK_HOVER
            } else {
                color::ACCENT_TEXT
            };
            let known = |name: &&'static str| cx.theme().optional_color(&token(name)).is_some();
            let shown = Some(shown).filter(known).unwrap_or(color::ACCENT_TEXT);
            look.color.get_or_insert_with(|| token(shown));
            look.underline = true;
        }
        let TextSpan { start, end, .. } = TextSpan::new(range);
        TextSpan { start, end, ..look }
    }

    fn own_typography(&self) -> Option<&'static str> {
        match (self.code, self.strong, self.emphasis) {
            (true, ..) => Some(typography::MONO),
            (false, true, true) => Some(typography::STRONG_EMPHASIS),
            (false, true, false) => Some(typography::STRONG),
            (false, false, true) => Some(typography::EMPHASIS),
            (false, false, false) => None,
        }
    }
}

/// Runs of different looks in one text, which wraps in the width of its parent as any other; a run may hold line breaks.
/// The text is the node `{key}-text`, and the `n`th link, counted from 0, is a node of its own over its letters,
/// `{key}-link-{n}`, which Tab stops at; one that goes on in the next line has a further node there,
/// `{key}-link-{n}-{piece}`.
pub fn rich_text<Msg: Clone>(cx: &ViewCx, key: &str, spans: &[Span<Msg>]) -> Element<Msg> {
    rich_text_with_overflow(cx, key, spans, TextOverflow::BreakWords)
}

/// A [`rich_text`] that is cut: to one line in a row that stays one line high ([`TextOverflow::Ellipsis`]), which is then as
/// wide as its text and gives way to its neighbours, or after a few lines ([`TextOverflow::EllipsisAfter`]). The ellipsis
/// belongs to the link it cuts short; a link that is cut away whole is no node, so Tab goes past it. Outside lists and
/// tables, which tell a shortened text themselves, [`with_tooltip`](crate::with_tooltip()) around it can show the whole.
pub fn rich_text_with_overflow<Msg: Clone>(
    cx: &ViewCx,
    key: &str,
    spans: &[Span<Msg>],
    overflow: TextOverflow,
) -> Element<Msg> {
    let laid = Laid::of(cx, key, spans, overflow);
    let over = laid.links_over(cx, key);
    Element::container(key)
        .layout(laid.layout())
        .child(laid.shown(key))
        .with_children(over)
}

/// A [`rich_text`] whose letters a user selects as in a text field that is only read: by dragging over them, a double or
/// triple click, Shift with the arrows and Ctrl+A, and copies with Ctrl+C or the menu of [`with_text_menu`]. A press
/// gives it the focus, Tab passes it by, and every other key is left to the nodes around it. The selection is of one such
/// text, so paragraphs that are selected together are one text with line breaks.
///
/// [`with_text_menu`]: crate::with_text_menu()
pub fn selectable_text<Msg: Clone>(cx: &ViewCx, key: &str, spans: &[Span<Msg>]) -> Element<Msg> {
    let mut laid = Laid::of(cx, key, spans, TextOverflow::BreakWords);
    let selected = cx
        .caret(key)
        .map(|cursor| cursor.caret.min(cursor.anchor)..cursor.caret.max(cursor.anchor))
        .filter(|selected| !selected.is_empty());
    let boxes = selected.clone().map_or_default(|part| laid.boxes(cx, key, &[part]));
    let marks = boxes.into_iter().enumerate().map(|(at, (_, edges))| {
        Element::container(NodeKey::formatted(format_args!("{key}-selection-{at}")))
            .layout(placed(edges))
            .style(Style {
                fill: Some(token(color::SELECTION)),
                ..Style::default()
            })
    });
    let marks: Vec<_> = marks.collect();
    if let Some(selected) = selected.filter(|_| cx.theme().optional_color(&token(color::TEXT_SELECTED)).is_some()) {
        laid.looks.push(TextSpan::new(selected).color(color::TEXT_SELECTED));
    }
    let over = laid.links_over(cx, key);
    let shown = laid.shown(key);
    Element::new(key, Role::SelectableText)
        .state(State {
            read_only: true,
            value: Some(Value::Text(laid.text)),
            ..State::default()
        })
        .skipped_by_tab()
        .style(Style::default().focus_ring(FocusRing::Hidden))
        .layout(full_width())
        .with_children(marks)
        .child(shown)
        .with_children(over)
}

fn full_width() -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Percent(100.0),
            height: Dimension::Auto,
        },
        ..LayoutStyle::default()
    }
}

fn placed([left, top, right, bottom]: [f32; 4]) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(left),
            top: Some(top),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(right - left),
            height: Dimension::Px(bottom - top),
        },
        ..LayoutStyle::default()
    }
}

/// The runs put together: the text, the looks of its parts and its links.
struct Laid<'a, Msg> {
    text: String,
    looks: Vec<TextSpan>,
    links: Vec<(NodeKey, Range<usize>, &'a Msg)>,
    overflow: TextOverflow,
}

impl<'a, Msg: Clone> Laid<'a, Msg> {
    fn of(cx: &ViewCx, key: &str, spans: &'a [Span<Msg>], overflow: TextOverflow) -> Self {
        let text: String = spans.iter().map(|span| span.text.as_str()).collect();
        let mut looks = Vec::with_capacity(spans.len());
        let mut links = Vec::new();
        let mut start = 0;
        for span in spans {
            let range = start..start + span.text.len();
            start = range.end;
            let link_key = NodeKey::formatted(format_args!("{key}-link-{}", links.len()));
            let look = span.look(cx, &link_key, range.clone());
            if look != TextSpan::new(range.clone()) {
                looks.push(look);
            }
            if let Some(msg) = &span.link {
                links.push((link_key, range, msg));
            }
        }
        Self {
            text,
            looks,
            links,
            overflow,
        }
    }

    fn layout(&self) -> LayoutStyle {
        if self.overflow.wraps() {
            return full_width();
        }
        let mut layout = LayoutStyle::default();
        if self.overflow.is_one_line() {
            layout.min_size.width = Dimension::Px(0.0);
        }
        layout
    }

    fn shown(&self, key: &str) -> Element<Msg> {
        let mut style = Style::default().text_overflow(self.overflow);
        style.effects.text_spans.clone_from(&self.looks);
        Element::text(NodeKey::joined(key, "-text"), self.text.clone())
            .layout(self.layout())
            .style(style)
    }

    /// Where the parts stand; nothing before the text was laid out once.
    fn boxes(&self, cx: &ViewCx, key: &str, parts: &[Range<usize>]) -> Vec<(usize, [f32; 4])> {
        let Some(width) = cx.wrap_width(key) else {
            return Vec::new();
        };
        let set = (typography::BODY, self.looks.as_slice());
        let placement = TextPlacement {
            overflow: self.overflow,
            ..TextPlacement::default()
        };
        let mut boxes = cx
            .part_boxes(&self.text, set, parts, (width, placement))
            .unwrap_or_default();
        if self.overflow == TextOverflow::Clip {
            boxes.retain(|(_, [left, ..])| *left < width);
            for (_, [_, _, right, _]) in &mut boxes {
                *right = right.min(width);
            }
        }
        boxes
    }

    /// What hears the pointer and the keys over the letters of the links.
    fn links_over(&self, cx: &ViewCx, key: &str) -> Vec<Element<Msg>> {
        if self.links.is_empty() {
            return Vec::new();
        }
        let parts: Vec<Range<usize>> = self.links.iter().map(|(_, range, _)| range.clone()).collect();
        let boxes = self.boxes(cx, key, &parts);
        let mut before = None;
        let mut piece = 0;
        let mut over = Vec::with_capacity(boxes.len());
        for (part, edges) in boxes {
            piece = if before.replace(part) == Some(part) {
                piece + 1
            } else {
                0
            };
            let Some((main, range, msg)) = self.links.get(part) else {
                continue;
            };
            let key = if piece == 0 {
                main.clone()
            } else {
                NodeKey::formatted(format_args!("{main}-{piece}"))
            };
            let said = self.text.get(range.clone()).unwrap_or_default();
            let link = Element::new(key, Role::Link)
                .named(said.to_owned())
                .cursor(Cursor::Pointer)
                .layout(placed(edges))
                .on_press((*msg).clone());
            over.push(if piece == 0 {
                link
            } else {
                link.keeps_focus().map_node(|mut node| {
                    node.style.effects.shown = cx.shows_focus_on(main.as_str()).then_some(Shown::Focused);
                    node
                })
            });
        }
        over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runs_are_one_text_whose_parts_have_their_looks() {
        let cx = ViewCx::default();
        let spans = [
            Span::plain("See the "),
            Span::link("manual", 1u8),
            Span::plain(", then "),
            Span::strong("act").struck_out(),
            Span::plain("."),
        ];
        let node = rich_text(&cx, "p", &spans).build().node;
        let text = node.find(&NodeKey::new("p-text")).expect("the text");
        assert_eq!(
            text.kind,
            zelazo_ir::Primitive::Text(zelazo_ir::TextContent::Literal("See the manual, then act.".into()))
        );
        assert_eq!(
            text.style.effects.text_spans,
            [
                TextSpan::new(8..14).color(color::ACCENT_TEXT).underline(),
                TextSpan::new(21..24).typography(typography::STRONG).line_through(),
            ]
        );
    }
}
