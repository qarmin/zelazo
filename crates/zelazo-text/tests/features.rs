//! OpenType features of a typography: the bundled Noto Sans has ligatures of letters, `JetBrains` Mono those of code.

use zelazo_ir::{TextSpan, Token};
use zelazo_text::{ShapedText, TextEngine};
use zelazo_theme::{FontFeature, Theme, Typography};

fn set_in(token: &str, features: &[&str]) -> Typography {
    let mut typography = Theme::dark().typography.get(token).cloned().expect("a built-in style");
    typography.features = features
        .iter()
        .map(|feature| feature.parse().expect("a feature"))
        .collect();
    typography
}

fn glyphs(shaped: &ShapedText) -> Vec<u32> {
    shaped
        .runs
        .iter()
        .flat_map(|run| &run.glyphs)
        .map(|glyph| glyph.id)
        .collect()
}

#[test]
fn a_feature_switched_off_leaves_the_letters_apart() {
    let mut engine = TextEngine::new();
    let mut shape = |text, token, features: &[&str]| glyphs(&engine.shape(text, &set_in(token, features), None));
    let joined = shape("offline", "body", &[]);
    assert!(joined.len() < "offline".len(), "one glyph for the two letters");
    assert_eq!(shape("offline", "body", &["-liga"]).len(), "offline".len());
    assert_eq!(shape("offline", "body", &[]), joined, "the styles are kept apart");
    assert_eq!(
        shape("offline", "body", &["liga", "smcp"]),
        joined,
        "the font has no small capitals"
    );

    let arrow = shape("->", "mono", &[]);
    let apart = shape("->", "mono", &["-calt"]);
    assert_ne!(arrow, apart);
    assert_eq!(apart, [shape("-", "mono", &[]), shape(">", "mono", &[])].concat());
}

#[test]
fn a_part_of_a_text_has_the_features_of_its_own_style() {
    let mut theme = Theme::dark();
    theme.typography.insert("apart".to_owned(), set_in("body", &["-liga"]));
    let span = TextSpan::new(8..15).typography(Token::new("type.apart"));
    let mut typography = set_in("body", &[]);
    theme.set_parts(&mut typography, &[span], |problem| panic!("{problem:?}"));
    assert_eq!(typography.parts[0].features, ["-liga".parse::<FontFeature>().unwrap()]);

    let mut engine = TextEngine::new();
    let both = glyphs(&engine.shape("offline offline", &typography, None));
    let word = glyphs(&engine.shape("offline", &set_in("body", &[]), None));
    assert_eq!(both.len(), word.len() + 1 + "offline".len());
}
