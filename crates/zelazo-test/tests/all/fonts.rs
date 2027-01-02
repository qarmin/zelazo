//! The application's own fonts: characters the bundled fonts lack stop showing as boxes, in this harness only.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::Code;
use zelazo_test::Harness;
use zelazo_text::JETBRAINS_MONO_REGULAR;
use zelazo_widgets::{ElementExt, column, text_input};

struct Arrows;

impl App for Arrows {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        Element::text("label", "Sorted \u{2191}")
    }
}

fn boxes(h: &mut Harness<Arrows>) -> bool {
    h.diagnostics().expect("diagnostics").has(Code::MissingGlyph)
}

#[test]
fn an_added_font_draws_what_the_bundled_ones_lack_in_its_own_harness_only() {
    let mut plain = Harness::new(Arrows).size(200, 60);
    assert!(boxes(&mut plain), "Noto Sans has no arrows");

    let mut with_font = Harness::new(Arrows).size(200, 60);
    let shared = with_font.text_engine();
    assert_eq!(
        with_font.add_font(JETBRAINS_MONO_REGULAR.to_vec()).unwrap(),
        ["JetBrains Mono"]
    );
    assert!(!with_font.text_engine().same_engine(&shared), "an engine of its own");
    assert!(!boxes(&mut with_font));
    with_font.assert_clean();

    assert!(
        boxes(&mut Harness::new(Arrows).size(200, 60)),
        "other harnesses keep the bundled fonts"
    );
    with_font.add_font(b"nonsense".to_vec()).unwrap_err();
    Harness::new(Arrows)
        .font(JETBRAINS_MONO_REGULAR.to_vec())
        .size(200, 60)
        .assert_clean();
}

struct Switching(bool);

impl App for Switching {
    type Msg = bool;

    fn update(&mut self, arrow: bool) -> Task<bool> {
        self.0 = arrow;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        Element::container("root").with_children([
            Element::text("plain", "Sorted"),
            Element::text("label", if self.0 { "Sorted \u{2191}" } else { "Sorted" }),
        ])
    }
}

#[test]
fn texts_checked_in_an_earlier_frame_are_reported_in_every_frame_that_shows_them() {
    let mut h = Harness::new(Switching(false)).size(200, 60);
    for arrow in [false, true, true, false, true] {
        h.send(arrow);
        assert_eq!(h.diagnostics().expect("diagnostics").has(Code::MissingGlyph), arrow);
    }
}

struct Appending(bool);

impl App for Appending {
    type Msg = bool;

    fn update(&mut self, arrow: bool) -> Task<bool> {
        self.0 = arrow;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        let arrow = self.0.then(|| Element::text("arrow", "\u{2191}"));
        Element::container("root").with_children([Element::text("plain", "Sorted")].into_iter().chain(arrow))
    }
}

#[test]
fn a_text_added_after_everything_checked_before_is_checked() {
    let mut h = Harness::new(Appending(false)).size(200, 60);
    for arrow in [false, true, false, true] {
        h.send(arrow);
        assert_eq!(h.diagnostics().expect("diagnostics").has(Code::MissingGlyph), arrow);
    }
}

#[cfg(test)]
mod picture_font {
    const TABLE_RECORDS: usize = 12;
    const RECORD: usize = 16;

    fn number(bytes: &[u8], at: usize, len: usize) -> usize {
        bytes[at..at + len]
            .iter()
            .fold(0, |value, byte| value << 8 | usize::from(*byte))
    }

    /// The font with `glyph` turned into a picture, as an emoji font has it: a layer of color (the shape of glyph 0) in a
    /// `COLR` table and no outline. The table takes the place of `GPOS`.
    pub fn with_a_picture_for(glyph: u16, font: &[u8]) -> Vec<u8> {
        let mut font = font.to_vec();
        let mut tables: Vec<[u8; RECORD]> = font[TABLE_RECORDS..]
            .as_chunks::<RECORD>()
            .0
            .iter()
            .take(number(&font, 4, 2))
            .copied()
            .collect();
        let start = |tag: &[u8; 4]| {
            let record = tables.iter().find(|record| record.starts_with(tag)).unwrap();
            number(record, 8, 4)
        };
        let entry = if number(&font, start(b"head") + 50, 2) == 0 {
            2
        } else {
            4
        };
        let place = start(b"loca") + usize::from(glyph) * entry;
        font.copy_within(place + entry..place + 2 * entry, place);

        let mut colr = vec![0, 0, 0, 1, 0, 0, 0, 14, 0, 0, 0, 20, 0, 1];
        colr.extend(glyph.to_be_bytes());
        colr.extend([0, 0, 0, 1, 0, 0, 0xFF, 0xFF]);
        let spare = tables.iter().position(|record| record.starts_with(b"GPOS")).unwrap();
        let mut record = *b"COLR\0\0\0\0\0\0\0\0\0\0\0\0";
        record[8..12].copy_from_slice(&u32::try_from(font.len()).unwrap().to_be_bytes());
        record[12..].copy_from_slice(&u32::try_from(colr.len()).unwrap().to_be_bytes());
        tables[spare] = record;
        tables.sort_unstable();
        font[TABLE_RECORDS..TABLE_RECORDS + tables.len() * RECORD].copy_from_slice(&tables.concat());
        font.extend(colr);
        font
    }
}

#[test]
fn a_character_a_font_has_only_in_color_is_drawn_and_nothing_is_told() {
    let mut whole = Harness::new(Arrows).font(JETBRAINS_MONO_REGULAR.to_vec()).size(200, 60);
    let outlined = whole.png().unwrap();
    let typography = zelazo_theme::Theme::dark()
        .typography(&zelazo_ir::Token::from("type.body"))
        .unwrap();
    let shaped = whole
        .text_engine()
        .with(|engine| engine.shape("\u{2191}", &typography, None));
    let arrow = u16::try_from(shaped.runs[0].glyphs[0].id).unwrap();

    let font = picture_font::with_a_picture_for(arrow, JETBRAINS_MONO_REGULAR);
    let mut h = Harness::new(Arrows).font(font).size(200, 60);
    h.assert_clean();
    let pictured = h.png().unwrap();
    assert!(pictured != outlined, "the layer has the shape of another glyph");
    let mut without = Harness::new(Switching(false)).size(200, 60);
    assert!(pictured != without.png().unwrap());
}

struct Emoji(f32);

impl App for Emoji {
    type Msg = f32;

    fn update(&mut self, size: f32) -> Task<f32> {
        self.0 = size;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<f32> {
        let rows = (0..40).map(|row| Element::text(format!("row-{row}"), format!("Row {row} \u{f1000}\u{f0b02} done")));
        Element::container("root").with_children([
            Element::text("size", format!("{}", self.0)),
            Element::container("list")
                .layout(zelazo_ir::LayoutStyle {
                    direction: zelazo_ir::FlexDirection::Column,
                    overflow_y: zelazo_ir::Overflow::Scroll,
                    ..zelazo_ir::LayoutStyle::default()
                })
                .height(120.0)
                .with_children(rows),
        ])
    }
}

/// Every frame of a harness is compared with one drawn from scratch, so what a scroll or a theme leaves of a picture
/// would be found.
#[test]
fn pictures_in_a_scrolled_list_are_repainted_whole() {
    const LAYERS: &[u8] = include_bytes!("../../../zelazo-text/tests/fonts/TestGlyphs-Colr1.ttf");
    let mut h = Harness::new(Emoji(1.0)).font(LAYERS.to_vec()).size(260, 160);
    h.assert_clean();
    for by in [3.0, 17.5, 200.25, -40.0] {
        h.scroll("list", 0.0, by).unwrap();
    }
    h.send(2.0);
    h.set_theme(zelazo_theme::Theme::light());
    h.assert_clean();
}

struct Field;

impl App for Field {
    type Msg = String;

    fn update(&mut self, _: String) -> Task<String> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        let wide = cx.text_width("\u{2191}\u{2191}", "type.body").unwrap_or_default();
        column(
            cx,
            "root",
            Space::Md,
            [
                text_input(cx, "name", "Name", "\u{2191}\u{2191}\u{2191}")
                    .build()
                    .on_input(|text| text),
                Element::text("wide", format!("{wide:.2}")),
                Element::text("draws", format!("{:?}", cx.can_draw("\u{2191}"))),
            ],
        )
    }
}

/// The view asks the fonts where the caret stands, so it is built again when they change.
#[test]
fn a_font_added_later_moves_the_caret_of_the_open_field() {
    let caret = |h: &mut Harness<Field>| {
        h.focus("name").unwrap();
        h.press_key(Key::End, Modifiers::NONE).unwrap();
        h.frame().unwrap();
    };
    let harness = || Harness::new(Field).size(300, 200).allow(Code::MissingGlyph);
    let mut early = harness().font(JETBRAINS_MONO_REGULAR.to_vec());
    caret(&mut early);
    let mut late = harness();
    caret(&mut late);
    assert_eq!(late.text("draws").as_deref(), Some("Some(false)"));
    assert!(late.png().unwrap() != early.png().unwrap());
    late.add_font(JETBRAINS_MONO_REGULAR.to_vec()).unwrap();
    assert_eq!(late.text("draws").as_deref(), Some("Some(true)"));
    assert_eq!(late.text("wide"), early.text("wide"));
    assert!(late.png().unwrap() == early.png().unwrap());
}
