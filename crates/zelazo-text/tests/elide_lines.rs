use std::num::NonZeroU8;

use zelazo_ir::{Dimension, LayoutStyle, Node, Size, TextOverflow, TextPlacement, Token, WritingDirection};
use zelazo_layout::layout_window;
use zelazo_text::{SharedText, TextEngine, TextMeasure};
use zelazo_theme::{Theme, Typography};

const PARAGRAPH: &str = "A long paragraph of words that wraps over many lines in a narrow box and goes on and on";

fn body() -> Typography {
    Theme::dark().typography(&Token::from("type.body")).expect("type.body")
}

fn lines(count: u8) -> NonZeroU8 {
    NonZeroU8::new(count).expect("at least one line")
}

#[test]
fn a_wrapped_text_ends_in_an_ellipsis_after_its_last_allowed_line() {
    let mut engine = TextEngine::new();
    let width = 120.0;
    let all = engine.shape(PARAGRAPH, &body(), Some(width)).lines.len();
    assert!(all > 3, "{all} lines");
    for count in 1..=3 {
        let shown = engine.elide_lines(PARAGRAPH, &body(), Some(width), lines(count), WritingDirection::Ltr);
        assert!(shown.ends_with('\u{2026}'), "{shown}");
        let shaped = engine.shape(&shown, &body(), Some(width));
        assert_eq!(shaped.lines.len(), usize::from(count), "{shown}");
        assert!(shaped.lines.iter().all(|line| line.width <= width), "{shown}");
        assert!(PARAGRAPH.starts_with(shown.trim_end_matches('\u{2026}')));
    }
    let short = "Two words";
    assert_eq!(
        &*engine.elide_lines(short, &body(), Some(width), lines(2), WritingDirection::Ltr),
        short
    );
    let exact = engine.elide_lines(
        PARAGRAPH,
        &body(),
        Some(width),
        lines(u8::try_from(all).unwrap()),
        WritingDirection::Ltr,
    );
    assert_eq!(&*exact, PARAGRAPH, "as many lines as allowed: nothing cut");
    assert_eq!(
        &*engine.elide_lines("one\ntwo\nthree", &body(), None, lines(2), WritingDirection::Ltr),
        "one\ntwo\u{2026}",
        "without a width the text's own lines count"
    );
}

#[test]
fn a_word_wider_than_the_box_is_cut_with_an_ellipsis_on_its_line() {
    let mut engine = TextEngine::new();
    let width = 120.0;
    let text = format!("very long name {}.txt", "x".repeat(150));
    let shown = engine.elide_lines(&text, &body(), Some(width), lines(2), WritingDirection::Ltr);
    assert!(shown.ends_with('\u{2026}'), "{shown}");
    let shaped = engine.shape(&shown, &body(), Some(width));
    assert_eq!(shaped.lines.len(), 2, "{shown}");
    assert!(shaped.lines.iter().all(|line| line.width <= width), "{shown}");
    let first = format!("{}.txt", "y".repeat(150));
    let shown = engine.elide_lines(&first, &body(), Some(width), lines(2), WritingDirection::Ltr);
    let shaped = engine.shape(&shown, &body(), Some(width));
    assert_eq!(
        shaped.lines.len(),
        2,
        "broken between characters onto the second line: {shown}"
    );
    assert!(shaped.lines.iter().all(|line| line.width <= width), "{shown}");
    assert!(shown.ends_with('\u{2026}'), "{shown}");
    let (head, tail) = shown.split_once('\n').expect("a forced break");
    assert!(head.len() > 1 && first.starts_with(head), "{shown}");
    assert!(
        first
            .get(head.len()..)
            .unwrap_or_default()
            .starts_with(tail.trim_end_matches('\u{2026}')),
        "{shown}"
    );
    let short = format!("{}.txt", "z".repeat(20));
    let shown = engine.elide_lines(&short, &body(), Some(width), lines(3), WritingDirection::Ltr);
    assert_eq!(
        shown.replace('\n', ""),
        short,
        "nothing cut when the pieces fit: {shown}"
    );
}

#[test]
fn a_text_node_with_an_ellipsis_after_two_lines_is_two_lines_tall() {
    let text = SharedText::new();
    let measure = TextMeasure::new(text, Theme::dark());
    let placement = TextPlacement {
        overflow: TextOverflow::EllipsisAfter(lines(2)),
        ..TextPlacement::default()
    };
    let mut style = zelazo_ir::Style::default();
    style.effects.text = Some(placement);
    let root = Node::container("root")
        .layout(LayoutStyle {
            align_items: zelazo_ir::Align::Start,
            ..LayoutStyle::default()
        })
        .with_children([Node::text("label", PARAGRAPH)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(120.0),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            })
            .style(style)]);
    let layout = layout_window(
        &root,
        Size {
            width: 400.0,
            height: 300.0,
        },
        &measure,
    );
    let label = layout
        .nodes()
        .iter()
        .find(|node| node.key.as_str() == "label")
        .expect("the label");
    assert_eq!(label.rect.height, 2.0 * body().line_height);
}
