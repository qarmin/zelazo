use zelazo_ir::{Node, Size, TextOverflow, TextPlacement, Token};
use zelazo_layout::{Available, Measure};
use zelazo_text::{SharedText, TextMeasure};
use zelazo_theme::Theme;

const TEXTS: &[&str] = &[
    "",
    " ",
    "a",
    "two\nlines of text",
    "\nan empty first line",
    "Zażółć gęślą jaźń",
    "mixed 日本語 text",
    "e\u{301}cole and a\u{308}",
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

fn beyond(answer: Size<f32>, room: Size<f32>) -> (f32, f32) {
    (
        (answer.width - room.width).max(0.0).round(),
        (answer.height - room.height).max(0.0).round(),
    )
}

#[test]
fn a_settled_box_overflows_as_far_as_the_measured_answer_says() {
    let pixel = zelazo_theme::load("format = 1\nname = \"p\"\nextends = \"dark\"\ntext_advances = \"pixel\"\n")
        .expect("a valid theme")
        .theme;
    let rooms = [(0.0, 0.0), (17.0, 10.0), (48.0, 20.0), (300.0, 24.0), (40.0, 100.0)];
    for theme in [Theme::dark(), pixel] {
        for typography in ["type.body", "type.mono", "type.title"] {
            for overflow in [TextOverflow::Wrap, TextOverflow::Clip, TextOverflow::Ellipsis] {
                for text in TEXTS {
                    let node = node(text, typography, overflow);
                    for (width, height) in rooms {
                        let room = Size { width, height };
                        let unknown = Size {
                            width: None,
                            height: None,
                        };
                        let available = Size {
                            width: Available::Definite(width),
                            height: Available::Definite(height),
                        };
                        let measured =
                            TextMeasure::new(SharedText::new(), theme.clone()).measure(&node, unknown, available);
                        let settled = TextMeasure::new(SharedText::new(), theme.clone()).measure_settled(&node, room);
                        assert_eq!(
                            beyond(settled, room),
                            beyond(measured, room),
                            "{text:?} as {typography} {overflow:?} in {room:?}"
                        );
                    }
                }
            }
        }
    }
}
