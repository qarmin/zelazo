//! `rich_text`: runs of several looks in one text, and its links.
use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Size};
use zelazo_layout::Rect;
use zelazo_test::{DesignLint, DesignRules, Harness};
use zelazo_widgets::{Span, rich_text};

const ADDRESS: &str = "https://example.org/a/very/long/address/without/any/place/to/break/because/it/is/one/word?and=nothing&breaks=1234567890123456789012345678901234567890";

#[derive(Clone, Debug, PartialEq)]
struct Followed(&'static str);

const NARROWER: Followed = Followed("narrower");

struct Page {
    spans: Vec<Span<Followed>>,
    width: f32,
    followed: Vec<Followed>,
}

impl App for Page {
    type Msg = Followed;

    fn update(&mut self, link: Followed) -> Task<Followed> {
        if link == NARROWER {
            self.width = 120.0;
        }
        self.followed.push(link);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Followed> {
        let root = LayoutStyle {
            direction: FlexDirection::Column,
            ..LayoutStyle::default()
        };
        Element::container("root").layout(root).child(
            Element::container("column")
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(self.width),
                        height: Dimension::Auto,
                    },
                    ..LayoutStyle::default()
                })
                .child(rich_text(cx, "said", &self.spans)),
        )
    }
}

fn page(width: f32, spans: Vec<Span<Followed>>) -> Harness<Page> {
    let followed = Vec::new();
    let mut ui = Harness::new(Page { spans, width, followed }).size(400, 300);
    ui.assert_clean();
    assert_eq!(
        ui.design_lints(&DesignRules::desktop()).expect("the harness takes it"),
        []
    );
    ui
}

fn two_links(width: f32) -> Harness<Page> {
    page(
        width,
        vec![
            Span::plain("Read the "),
            Span::link("manual of the whole thing", Followed("manual")),
            Span::plain(", or "),
            Span::link("ask", Followed("ask")).bold(),
            Span::plain("."),
        ],
    )
}

fn link(ui: &mut Harness<Page>, key: &str) -> Rect {
    ui.rect(key).unwrap_or_else(|error| panic!("{key}: {error}"))
}

fn press(ui: &mut Harness<Page>, x: f32, y: f32) {
    ui.click((x, y)).expect("the harness takes it");
}

#[test]
fn a_word_longer_than_the_line_breaks_inside_it() {
    let spans = vec![
        Span::plain("see "),
        Span::link(ADDRESS, Followed("address")),
        Span::plain(", or ask"),
    ];
    let mut ui = page(200.0, spans);
    let text = link(&mut ui, "said-text");
    let mut lowest = 0.0;
    for piece in ["said-link-0", "said-link-0-1", "said-link-0-2"] {
        let on_line = link(&mut ui, piece);
        assert!(on_line.x >= 0.0 && on_line.right() <= 200.0, "{piece}: {on_line:?}");
        assert_eq!(on_line.y, lowest, "{piece}: line by line");
        lowest = on_line.bottom();
    }
    assert!(text.width <= 200.0 && text.height >= lowest, "{text:?}");
}

#[test]
fn a_link_is_pressed_on_every_line_it_goes_through_and_nowhere_else() {
    let mut ui = two_links(120.0);
    let pieces = [link(&mut ui, "said-link-0"), link(&mut ui, "said-link-0-1")];
    assert!(pieces[1].y > pieces[0].y && pieces[1].x < pieces[0].x, "{pieces:?}");
    for piece in pieces {
        press(&mut ui, piece.x + piece.width / 2.0, piece.y + piece.height / 2.0);
    }
    press(&mut ui, pieces[0].x - 10.0, pieces[0].y + 5.0);
    assert_eq!(ui.app().followed, [Followed("manual"), Followed("manual")]);
}

#[test]
fn tab_stops_once_at_every_link_and_enter_follows_it() {
    let mut ui = two_links(120.0);
    for _ in 0..2 {
        ui.press_key(Key::Tab, Modifiers::NONE).unwrap();
        ui.press_key(Key::Enter, Modifiers::NONE).unwrap();
    }
    assert_eq!(ui.app().followed, [Followed("manual"), Followed("ask")]);
}

#[test]
fn the_links_follow_the_text_to_another_width() {
    let mut ui = two_links(390.0);
    let wide = link(&mut ui, "said-link-1");
    assert!(ui.rect("said-link-0-1").is_err(), "one line");
    ui.send(NARROWER);
    let narrow = link(&mut ui, "said-link-1");
    assert!(narrow.y > wide.y, "{wide:?} {narrow:?}");
}

#[test]
fn a_part_too_close_in_color_to_what_is_under_it_is_told_with_its_words() {
    let spans = vec![
        Span::plain("Read "),
        Span::plain("this").color("#22252b"),
        Span::plain(" and "),
        Span::plain("that").fill("#eeeeee"),
        Span::plain(", not "),
        Span::plain("these").fill("#eeeeee").color("#202020"),
    ];
    let followed = Vec::new();
    let mut ui = Harness::new(Page {
        spans,
        width: 380.0,
        followed,
    })
    .size(400, 300);
    let lints = ui.design_lints(&DesignRules::desktop()).unwrap();
    let parts: Vec<_> = lints
        .iter()
        .map(|lint| match lint {
            DesignLint::LowContrast { part, .. } => part.as_deref(),
            other => panic!("{other}"),
        })
        .collect();
    assert_eq!(parts, [Some("this"), Some("that")]);
    assert!(
        lints[0]
            .to_string()
            .starts_with("\"this\" in the text of said-text is #22252b"),
        "{}",
        lints[0]
    );
}

fn same_pixels(ui: &mut Harness<Page>, other: &mut Harness<Page>, tolerance: u8) -> bool {
    let (one, two) = (ui.frame().expect("a frame").clone(), other.frame().expect("a frame"));
    zelazo_raster_cpu::compare(&one, two, tolerance)
        .expect("one size")
        .differing
        == 0
}

#[test]
fn a_line_cut_into_parts_of_other_colors_keeps_every_letter_where_it_was() {
    // Kerned pairs and a ligature, each cut in two.
    for text in ["AVATAR To Te. office 11.17", "Wy. fi LT fjord, ffi"] {
        let whole = |text: &str| vec![Span::plain(text).color("#fefefe")];
        let letters: Vec<String> = text.chars().map(String::from).collect();
        let colors = ["#fefefe", "#fdfefe"];
        let parts = letters.iter().zip(colors.into_iter().cycle());
        let parts = parts.map(|(letter, color)| Span::plain(letter.as_str()).color(color));
        let (mut one, mut many) = (page(300.0, whole(text)), page(300.0, parts.collect()));
        assert!(same_pixels(&mut one, &mut many, 2), "{text}");
    }
}

#[test]
fn a_word_of_code_does_not_make_its_line_higher() {
    let text = |code: bool| {
        let word = if code {
            Span::code("cargo")
        } else {
            Span::plain("cargo")
        };
        vec![
            Span::plain("Run "),
            word,
            Span::plain(" in the folder of the project, then look"),
        ]
    };
    let height = |code: bool| link(&mut page(160.0, text(code)), "said-text").height;
    assert_eq!(height(true), height(false));
}

#[test]
fn an_underline_ends_with_the_last_letter_of_a_wrapped_line() {
    let words = |underlined: bool| {
        let span = Span::plain("mmmm mmmmmm").color("#ffffff");
        vec![if underlined { span.underlined() } else { span }]
    };
    let (mut plain, mut lined) = (page(90.0, words(false)), page(90.0, words(true)));
    let text = link(&mut plain, "said-text");
    assert_eq!(text.height, 40.0, "two lines");
    let right_end = |ui: &mut Harness<Page>, top: u32| {
        let frame = ui.frame().expect("a frame");
        let bright = |x: u32, y: u32| frame.pixel(x, y).is_some_and(|[r, ..]| r > 100);
        (0..120).rev().find(|x| (top..top + 20).any(|y| bright(*x, y)))
    };
    for top in [0, 20] {
        let (letters, line) = (right_end(&mut plain, top), right_end(&mut lined, top));
        let (letters, line) = (letters.expect("letters"), line.expect("a line"));
        assert!(line.abs_diff(letters) <= 2, "{line} under letters up to {letters}");
    }
}
