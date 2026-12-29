//! The application's own fonts: characters the bundled fonts lack stop showing as boxes, in this harness only.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::Code;
use zelazo_test::Harness;
use zelazo_text::JETBRAINS_MONO_REGULAR;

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
fn a_character_a_font_has_only_as_a_color_picture_is_told_of() {
    let mut whole = Harness::new(Arrows).font(JETBRAINS_MONO_REGULAR.to_vec()).size(200, 60);
    let drawn = whole.png().unwrap();
    let typography = zelazo_theme::Theme::dark()
        .typography(&zelazo_ir::Token::from("type.body"))
        .unwrap();
    let shaped = whole
        .text_engine()
        .with(|engine| engine.shape("\u{2191}", &typography, None));
    let arrow = u16::try_from(shaped.runs[0].glyphs[0].id).unwrap();

    let font = picture_font::with_a_picture_for(arrow, JETBRAINS_MONO_REGULAR);
    let mut h = Harness::new(Arrows).font(font).size(200, 60);
    let found = h.diagnostics().expect("diagnostics");
    assert!(!found.has(Code::MissingGlyph), "the font has the character: {found:?}");
    let told: Vec<_> = found
        .iter()
        .filter(|found| found.code == Code::GlyphUnavailable)
        .collect();
    let [told] = told.as_slice() else {
        panic!("one text: {found:?}");
    };
    assert!(told.message.starts_with("\"label\" leaves 1 gaps"), "{}", told.message);
    assert_ne!(
        h.allow(Code::GlyphUnavailable).png().unwrap(),
        drawn,
        "the arrow is not drawn"
    );
}
