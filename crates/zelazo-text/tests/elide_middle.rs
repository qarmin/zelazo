use zelazo_ir::{Token, WritingDirection};
use zelazo_text::TextEngine;
use zelazo_theme::{Theme, Typography};

const ELLIPSIS: char = '\u{2026}';

fn body() -> Typography {
    Theme::dark().typography(&Token::from("type.body")).expect("type.body")
}

#[test]
fn a_long_name_keeps_its_start_and_its_extension_around_an_ellipsis() {
    let mut engine = TextEngine::new();
    let name = "holiday photos from the mountains in winter 2024 number 0042.jpeg";
    let whole = engine.shape(name, &body(), None).width;
    for width in [60.0, 120.0, 200.0, whole - 1.0] {
        let shown = engine.elide_middle(name, &body(), width, WritingDirection::Ltr);
        let (start, end) = shown
            .split_once(ELLIPSIS)
            .unwrap_or_else(|| panic!("no ellipsis in {shown}"));
        assert!(name.starts_with(start), "{shown}");
        assert!(name.ends_with(end), "{shown}");
        assert!(end.ends_with(".jpeg") || width < 100.0, "{shown} at {width}");
        assert!(
            engine.shape(&shown, &body(), None).width <= width + 1.0,
            "{shown} wider than {width}"
        );
        let balance = engine.shape(start, &body(), None).width - engine.shape(end, &body(), None).width;
        assert!(
            balance.abs() < width / 2.0,
            "{shown}: start and end unbalanced by {balance}"
        );
    }
    assert_eq!(
        &*engine.elide_middle(name, &body(), whole + 1.0, WritingDirection::Ltr),
        name
    );
    assert_eq!(&*engine.elide_middle("", &body(), 10.0, WritingDirection::Ltr), "");
}

#[test]
fn a_box_narrower_than_the_ellipsis_shows_only_the_ellipsis() {
    let mut engine = TextEngine::new();
    assert_eq!(
        engine
            .elide_middle("abcdefghijklmnop", &body(), 1.0, WritingDirection::Ltr)
            .chars()
            .collect::<Vec<_>>(),
        [ELLIPSIS]
    );
}

#[test]
fn only_the_first_line_is_shown() {
    let mut engine = TextEngine::new();
    let shown = engine.elide_middle("first line\nsecond", &body(), 1000.0, WritingDirection::Ltr);
    assert!(!shown.contains('\n'), "{shown}");
    assert!(shown.starts_with("first line"), "{shown}");
}
