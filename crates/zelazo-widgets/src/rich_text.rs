use zelazo_app::{Element, ViewCx};
use zelazo_ir::{
    Align, Cursor, Dimension, Edges, FlexDirection, LayoutStyle, NodeKey, Role, Size, Style, TextDecoration,
    TextOverflow,
    tokens::{color, typography},
};

use crate::style::token;

/// The width of the gap between two words, in ems of the body text.
const WORD_GAP_EM: f32 = 0.22;
const BODY_SIZE: f32 = 14.0;

/// One run of a [`rich_text`] paragraph: its words share a look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span<Msg> {
    text: String,
    strong: bool,
    emphasis: bool,
    code: bool,
    muted: bool,
    link: Option<Msg>,
}

impl<Msg> Span<Msg> {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            strong: false,
            emphasis: false,
            code: false,
            muted: false,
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

    /// Accent colored and underlined; pressing any word of it sends `msg`.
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
    pub fn muted(mut self) -> Self {
        self.muted = true;
        self
    }

    fn typography(&self) -> Option<&'static str> {
        match (self.code, self.strong, self.emphasis) {
            (true, ..) => Some(typography::MONO),
            (false, true, true) => Some(typography::STRONG_EMPHASIS),
            (false, true, false) => Some(typography::STRONG),
            (false, false, true) => Some(typography::EMPHASIS),
            (false, false, false) => None,
        }
    }
}

/// A word, or the part of one that a span ends in.
struct Piece<'a, Msg> {
    word: &'a str,
    span: &'a Span<Msg>,
}

/// Runs of different looks in one paragraph that wraps as a whole: the words of the spans flow in a wrapping row, and
/// pieces that touch (a link followed by a full stop) stay together. Every word is a node of its own, so a long link
/// is several `link` nodes with the same message, and there is no selection across words.
pub fn rich_text<Msg: Clone>(cx: &ViewCx, key: &str, spans: &[Span<Msg>]) -> Element<Msg> {
    let mut groups: Vec<Vec<Piece<Msg>>> = Vec::new();
    let mut joined = false;
    for span in spans {
        if span.text.starts_with(char::is_whitespace) {
            joined = false;
        }
        let mut words = span.text.split_whitespace().peekable();
        while let Some(word) = words.next() {
            match groups.last_mut() {
                Some(group) if joined => group.push(Piece { word, span }),
                _ => groups.push(vec![Piece { word, span }]),
            }
            joined = words.peek().is_none() && !span.text.ends_with(char::is_whitespace);
        }
    }
    let gap = WORD_GAP_EM * BODY_SIZE;
    let end = if cx.row_direction() == FlexDirection::RowReverse {
        Edges {
            left: gap,
            ..Edges::all(0.0)
        }
    } else {
        Edges {
            right: gap,
            ..Edges::all(0.0)
        }
    };
    let children = groups.into_iter().enumerate().map(|(index, group)| {
        let group_key = NodeKey::formatted(format_args!("{key}-{index}"));
        let longest = (0..group.len()).max_by_key(|&at| group.get(at).map_or(0, |piece| piece.word.len()));
        let words = group
            .iter()
            .enumerate()
            .map(|(at, piece)| word(&group_key, (at, longest == Some(at)), piece));
        Element::container(group_key.clone())
            .layout(LayoutStyle {
                direction: cx.row_direction(),
                align_items: Align::Baseline,
                padding: end,
                shrink: 0.0,
                // A word longer than the line breaks inside instead of reaching out of the paragraph.
                max_size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            })
            .with_children(words)
    });
    Element::container(key)
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            wrap: true,
            align_items: Align::Baseline,
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Auto,
            },
            ..LayoutStyle::default()
        })
        .with_children(children)
}

fn word<Msg: Clone>(group: &NodeKey, (index, gives_way): (usize, bool), piece: &Piece<'_, Msg>) -> Element<Msg> {
    let key = NodeKey::formatted(format_args!("{group}-{index}"));
    let span = piece.span;
    let mut style = Style {
        typography: span.typography().map(token),
        foreground: span.muted.then(|| token(color::ON_SURFACE_MUTED)),
        ..Style::default()
    }
    .text_overflow(TextOverflow::BreakWords);
    // The least width of a text is its longest piece without a place to break; a comma after it has no room to give.
    let layout = if gives_way {
        LayoutStyle {
            min_size: Size {
                width: Dimension::Px(0.0),
                height: Dimension::Auto,
            },
            ..LayoutStyle::default()
        }
    } else {
        LayoutStyle {
            shrink: 0.0,
            ..LayoutStyle::default()
        }
    };
    let Some(msg) = &span.link else {
        return Element::text(key, piece.word).layout(layout).style(style);
    };
    style.foreground = Some(token(color::ACCENT));
    Element::text(key, piece.word)
        .layout(layout)
        .role(Role::Link)
        .cursor(Cursor::Pointer)
        .style(style.text_decoration(TextDecoration::UNDERLINE))
        .on_press(msg.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(element: Element<u8>) -> Vec<Vec<String>> {
        element
            .build()
            .node
            .children
            .iter()
            .map(|group| {
                group
                    .children
                    .iter()
                    .map(|word| match &word.kind {
                        zelazo_ir::Primitive::Text(zelazo_ir::TextContent::Literal(text)) => text.clone(),
                        _ => String::new(),
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn words_flow_and_pieces_that_touch_stay_in_one_group() {
        let cx = ViewCx::default();
        let spans = [
            Span::plain("See the "),
            Span::link("manual", 1u8),
            Span::plain(", then "),
            Span::strong("act"),
            Span::plain("."),
        ];
        assert_eq!(
            texts(rich_text(&cx, "p", &spans)),
            vec![
                vec!["See"],
                vec!["the"],
                vec!["manual", ","],
                vec!["then"],
                vec!["act", "."]
            ]
        );
    }
}
