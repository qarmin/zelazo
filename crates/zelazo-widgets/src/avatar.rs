//! A person, a team or an account as a circle: a picture, or the initials of the name on a color of its own.

use unicode_segmentation::UnicodeSegmentation;
use zelazo_app::{Element, ViewCx};
use zelazo_ir::{
    Align, Dimension, Justify, LayoutStyle, MediaFit, NodeKey, Overflow, Role, Size, Style, Token,
    tokens::{radius, typography},
};

use crate::style::{px, token};

const INK: &str = "#ffffff";
/// Each at least 4.5 to 1 against [`INK`], and apart from its neighbours.
const GROUNDS: [&str; 10] = [
    "#1c6fb8", "#a8482a", "#2a7a45", "#7a4fc0", "#99600a", "#b8336a", "#0f7478", "#5a6b1e", "#4a5fc4", "#6b5a4c",
];
/// The initials take at most this share of the circle's height.
const TEXT_SHARE: f32 = 0.45;

/// Who something is from, in a circle `side` units wide (more with the larger text of the user): `picture` (a source of the window's assets, cut to the circle)
/// or, without one, the first letters of the first and the last word of `name`. The color comes from the name alone, so
/// a person has the same one in every list and every run. A screen reader hears the name; beside a label that says it
/// already use `Element::named` with an empty one.
pub fn avatar<Msg>(cx: &ViewCx, key: &str, name: impl Into<String>, side: f32, picture: Option<&str>) -> Element<Msg> {
    let name = name.into();
    let side = cx.beside_text(side);
    let inside = match picture {
        Some(source) => Some(cut_picture(key, source)),
        None => initials(&name).map(|letters| {
            Element::text(NodeKey::joined(key, "-initials"), letters).style(Style {
                foreground: Some(Token::new(INK)),
                typography: Some(token(text_size(cx, side))),
                ..Style::default()
            })
        }),
    };
    Element::new(key, Role::Image)
        .named(name.clone())
        .layout(LayoutStyle {
            size: px(side, side),
            justify: Justify::Center,
            align_items: Align::Center,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(ground(&name))),
            radius: Some(token(radius::FULL)),
            ..Style::default()
        })
        .with_children(inside)
}

fn cut_picture<Msg>(key: &str, source: &str) -> Element<Msg> {
    Element::image(NodeKey::joined(key, "-picture"), source)
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Percent(100.0),
            },
            ..LayoutStyle::default()
        })
        .map_node(|mut node| {
            node.style.effects.fit = Some(MediaFit::Cover);
            node
        })
}

/// The first letter of the first word and, in a script with capital letters, of the last one: two letters of Arabic
/// would join into a word, and one sign of a Chinese name says enough.
fn initials(name: &str) -> Option<String> {
    let mut words = name.split_whitespace().filter_map(first_letter);
    let first = words.next()?;
    let has_case = first
        .chars()
        .next()
        .is_some_and(|c| c.is_uppercase() || c.is_lowercase());
    let last = words.next_back().filter(|_| has_case);
    Some(capital(first) + &last.map_or_default(capital))
}

/// With its accents, past an opening quote or bracket.
fn first_letter(word: &str) -> Option<&str> {
    word.graphemes(true)
        .find(|letter| letter.chars().next().is_some_and(char::is_alphanumeric))
}

/// `letter` as a capital, unless that takes more than one letter (`ß`).
fn capital(letter: &str) -> String {
    let upper = letter.to_uppercase();
    if upper.chars().count() == letter.chars().count() {
        upper
    } else {
        letter.to_owned()
    }
}

/// The same for a name in every run and on every system, which the hasher of `std` does not promise (FNV-1a).
fn ground(name: &str) -> &'static str {
    let hash = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    GROUNDS
        .get(hash as usize % GROUNDS.len())
        .copied()
        .unwrap_or(GROUNDS[0])
}

/// The largest text of the theme that leaves room round two letters.
fn text_size(cx: &ViewCx, side: f32) -> &'static str {
    [typography::TITLE, typography::HEADING, typography::BODY]
        .into_iter()
        .filter_map(|name| Some((name, cx.theme().typography(&token(name)).ok()?.size)))
        .filter(|(_, size)| *size <= side * TEXT_SHARE)
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map_or(typography::CAPTION, |(name, _)| name)
}

#[cfg(test)]
mod tests {
    use zelazo_theme::{Color, TextScale};

    use super::*;

    #[test]
    fn initials_are_the_first_letters_of_the_first_and_the_last_word() {
        let cases = [
            ("Ada Lovelace", Some("AL")),
            ("  grace  brewster murray hopper ", Some("GH")),
            ("Plato", Some("P")),
            ("e\u{301}mile zola", Some("E\u{301}Z")),
            ("\"Łukasz\" (żak)", Some("ŁŻ")),
            ("山田 太郎", Some("山")),
            ("محمد علي", Some("م")),
            ("ßeta", Some("ß")),
            ("7 of 9", Some("7")),
            ("", None),
            ("?! -", None),
        ];
        for (name, expected) in cases {
            assert_eq!(initials(name).as_deref(), expected, "{name:?}");
        }
    }

    #[test]
    fn white_letters_can_be_read_on_every_color() {
        let ink = Color::parse(INK).unwrap();
        for ground in GROUNDS {
            let ratio = Color::parse(ground).unwrap().contrast(ink);
            assert!(ratio >= 4.5, "{ground}: {ratio:.2}");
        }
    }

    #[test]
    fn the_color_is_pinned_to_the_name() {
        assert_eq!(ground("Ada Lovelace"), ground("Ada Lovelace"));
        assert_ne!(ground("Ada Lovelace"), ground("Alan Turing"));
    }

    #[test]
    fn letters_grow_with_the_circle_and_a_picture_takes_their_place() {
        let cx = ViewCx::default();
        assert_eq!(text_size(&cx, 20.0), typography::CAPTION);
        assert_eq!(text_size(&cx, 200.0), typography::HEADING);
        let node = avatar::<()>(&cx, "a", "Ada", 32.0, Some("ada.png")).build().node;
        assert!(node.find(&NodeKey::new("a-picture")).is_some());
        assert!(node.find(&NodeKey::new("a-initials")).is_none());
        assert_eq!(node.name, Some("Ada".into()));
    }

    #[test]
    fn a_circle_grows_with_the_larger_text_of_the_user_as_its_letters_do() {
        let larger = ViewCx::new(
            ViewCx::default()
                .theme()
                .clone()
                .with_text_scale(TextScale::new(1.5).unwrap()),
        );
        for side in [22.0, 40.0, 200.0] {
            let node = avatar::<()>(&larger, "a", "Grace Hopper", side, None).build().node;
            assert_eq!(
                node.layout.size,
                px(side * 1.5 + side * 1.5 % 2.0, side * 1.5 + side * 1.5 % 2.0)
            );
            assert_eq!(
                text_size(&larger, side * 1.5),
                text_size(&ViewCx::default(), side),
                "{side}"
            );
        }
    }
}
