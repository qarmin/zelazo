use zelazo_ir::{Node, Size, TextOverflow, TextPlacement, Token};
use zelazo_layout::{Available, Measure};
use zelazo_text::{SharedText, TextMeasure};
use zelazo_theme::Theme;

const TEXTS: &[&str] = &[
    "",
    " ",
    "a",
    "open",
    "w 5 f20",
    "w 12 f1234",
    "a  b",
    " leading and trailing ",
    "two\nlines of text",
    "ends in a break\n",
    "tab\tseparated\twords",
    "a-hyphenated-word and more",
    "Zażółć gęślą jaźń",
    "supercalifragilisticexpialidocious",
    "i i i i i i i i i i",
    "1 000 000,50 zł",
    "path/to/some/file.rs:120",
    "日本語のテキスト",
    "mixed 日本語 text",
    "e\u{301}cole and a\u{308}",
    "a short description of the card",
    "The quick brown fox jumps over the lazy dog. Pack my box with five dozen liquor jugs.",
];

fn node(text: &str, typography: &str, overflow: TextOverflow) -> Node {
    let mut node = Node::text("t", text);
    node.style.typography = Some(Token::from(typography));
    node.style.effects.text = Some(TextPlacement {
        overflow,
        ..TextPlacement::default()
    });
    node
}

#[test]
fn the_width_asked_alone_is_the_width_of_the_whole_measurement() {
    let unknown = Size {
        width: None,
        height: None,
    };
    let spaces = [
        Available::MinContent,
        Available::MaxContent,
        Available::Definite(0.0),
        Available::Definite(17.5),
        Available::Definite(48.0),
        Available::Definite(300.0),
    ];
    let mut compared = 0;
    let pixel = zelazo_theme::load("format = 1\nname = \"p\"\nextends = \"dark\"\ntext_advances = \"pixel\"\n")
        .expect("a valid theme")
        .theme;
    for (theme, typography) in [Theme::dark(), pixel]
        .into_iter()
        .flat_map(|theme| ["type.body", "type.mono", "type.title"].map(|typography| (theme.clone(), typography)))
    {
        for overflow in [TextOverflow::Wrap, TextOverflow::Clip, TextOverflow::Ellipsis] {
            for text in TEXTS {
                let node = node(text, typography, overflow);
                for space in spaces {
                    let available = Size {
                        width: space,
                        height: Available::MaxContent,
                    };
                    // Each from an engine that has shaped nothing, so neither answer comes from the other's cache.
                    let whole = TextMeasure::new(SharedText::new(), theme.clone()).measure(&node, unknown, available);
                    let alone =
                        TextMeasure::new(SharedText::new(), theme.clone()).measure_width(&node, unknown, available);
                    assert_eq!(
                        alone.to_bits(),
                        whole.width.to_bits(),
                        "{text:?} as {typography} {overflow:?} in {space:?}"
                    );
                    compared += 1;
                }
            }
        }
    }
    assert_eq!(compared, 2 * 3 * 3 * TEXTS.len() * spaces.len());
}

#[test]
fn a_known_width_is_the_width_whatever_the_text() {
    let measure = TextMeasure::new(SharedText::new(), Theme::dark());
    let known = Size {
        width: Some(33.0),
        height: None,
    };
    let available = Size {
        width: Available::MinContent,
        height: Available::MinContent,
    };
    let node = node("some words here", "type.body", TextOverflow::Wrap);
    assert_eq!(measure.measure_width(&node, known, available), 33.0);
    assert_eq!(measure.measure(&node, known, available).width, 33.0);
}

#[test]
fn the_narrowest_width_of_a_wrapping_text_is_found_without_breaking_its_lines() {
    let text = SharedText::new();
    let measure = TextMeasure::new(text.clone(), Theme::dark());
    let node = node("three short words", "type.body", TextOverflow::Wrap);
    let unknown = Size {
        width: None,
        height: None,
    };
    let available = Size {
        width: Available::MinContent,
        height: Available::MaxContent,
    };
    assert!(measure.measure_width(&node, unknown, available) > 0.0);
    // Only the text on one line, which every text is shaped into when it is first seen.
    assert_eq!(text.with(|engine| engine.cached_shapes()), 1);
    measure.measure(&node, unknown, available);
    assert_eq!(text.with(|engine| engine.cached_shapes()), 2);
}
