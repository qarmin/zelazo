//! Glyphs a font has in color.

use skrifa::{GlyphId, MetadataProvider, bitmap::BitmapData, instance::Size};
use zelazo_ir::{Code, NodeKey, TextDecoration, TextPlacement};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, Frame, glyph_image, missing_glyphs, picture_origin};
use zelazo_scene::{Command, DisplayList, NoAssets, Op, Part};
use zelazo_text::{FontFace, SharedText};
use zelazo_theme::{Color, TextRaster, Theme, Typography};

const EMOJI: &[u8] = include_bytes!("../../zelazo-text/tests/fonts/NotoColorEmoji-Partial.ttf");
const EMOJI_FAMILY: &str = "Noto Color Emoji";
const LAYERS: &[u8] = include_bytes!("../../zelazo-text/tests/fonts/TestGlyphs-Colr1.ttf");
const LAYERS_FAMILY: &str = "COLRv1 Static Test Glyphs";
/// Layers of `LAYERS` with parts in the color of the text and parts in colors of the font.
const TARGET_WITH_A_ZERO: &str = "\u{f1000}";
const BACKGROUND: Color = Color::rgb(20, 22, 26);
const SIZE: (u32, u32) = (200, 80);
const RECT: Rect = Rect {
    x: 10.3,
    y: 8.0,
    width: 180.0,
    height: 60.0,
};

fn style(family: &str, size: f32) -> Typography {
    Typography {
        family: family.to_owned().into(),
        size,
        line_height: RECT.height,
        ..Theme::dark().typography.get("body").cloned().expect("body style")
    }
}

fn list(text: &str, typography: Typography, color: Color, raster: TextRaster) -> DisplayList {
    let op = Op::Text {
        ink: None,
        wrap: None,
        raster,
        placement: TextPlacement::default(),
        rect: RECT,
        text: text.to_owned(),
        typography,
        color,
        spans: Vec::new(),
        decoration: TextDecoration::NONE,
    };
    DisplayList::from_iter([Command::new(NodeKey::new("n"), Part::Content, None, op)])
}

fn engine(font: &[u8]) -> SharedText {
    let text = SharedText::new();
    text.with(|engine| engine.add_font(font.to_vec())).expect("a font");
    text
}

fn render(text: &SharedText, list: &DisplayList) -> Frame {
    let rendered = CpuRenderer::new(text.clone())
        .render(list, SIZE.0, SIZE.1, BACKGROUND, &NoAssets)
        .expect("valid size");
    assert!(rendered.diagnostics.is_empty(), "{:?}", rendered.diagnostics);
    assert!(missing_glyphs(list, text).is_empty());
    rendered.frame
}

#[cfg(test)]
mod made {
    use super::*;

    /// The glyphs of `content` put on the background one by one, each picture on whole pixels.
    pub fn expected(text: &SharedText, content: &str, typography: &Typography, color: Color) -> Frame {
        let shaped = text.with(|engine| {
            engine.shape_placed(
                content,
                typography,
                (RECT.width, RECT.height, None),
                TextPlacement::default(),
            )
        });
        let mut data = [BACKGROUND.r, BACKGROUND.g, BACKGROUND.b, 255].repeat((SIZE.0 * SIZE.1) as usize);
        for run in &shaped.runs {
            for glyph in &run.glyphs {
                let image =
                    glyph_image(&run.face, glyph.id, run.font_size, [color.r, color.g, color.b]).expect("a picture");
                let quarter = ((RECT.x + glyph.x) * 4.0).round() / 4.0;
                let left = picture_origin(quarter) as i32 + image.left;
                let top = (RECT.y + glyph.y).round() as i32 + image.top;
                let pixels = image.pixels.as_chunks::<4>().0.iter().enumerate();
                for (at, source) in pixels.filter(|(_, source)| source[3] > 0) {
                    let (x, y) = (
                        left + at as i32 % image.width as i32,
                        top + at as i32 / image.width as i32,
                    );
                    let at = (y as usize * SIZE.0 as usize + x as usize) * 4;
                    for (into, from) in data[at..at + 4].iter_mut().zip(source) {
                        let part = |value: u8, by: u8| u32::from(value) * u32::from(by);
                        *into = ((part(*from, color.a) + 127) / 255
                            + part(*into, 255 - ((part(source[3], color.a) + 127) / 255) as u8) / 255)
                            as u8;
                    }
                }
            }
        }
        Frame::from_rgba(SIZE.0, SIZE.1, data).expect("a frame")
    }

    /// The emoji font with the largest bitmap of `glyph` moved from `CBDT` to an `sbix` table, as Apple's font has them: from
    /// the bottom left corner, `lift` pixels of the bitmap above the baseline.
    pub fn as_sbix(glyph: u16, lift: i16) -> (Vec<u8>, u32) {
        const RECORDS: usize = 12;
        const RECORD: usize = 16;
        let face = FontFace::from_bytes_for_tests(EMOJI.to_vec());
        let font = face.font().expect("the font");
        let bitmap = font
            .bitmap_strikes()
            .glyph_for_size(Size::unscaled(), GlyphId::new(u32::from(glyph)))
            .expect("a bitmap");
        let BitmapData::Png(png) = bitmap.data else {
            panic!("Noto keeps its bitmaps as PNG");
        };
        let glyphs = font
            .glyph_metrics(Size::unscaled(), skrifa::instance::LocationRef::default())
            .glyph_count();
        let record = 8 + png.len() as u32;
        let first = 4 + 4 * (glyphs + 1);
        let mut table = [
            &[0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 0, 12][..],
            &(bitmap.ppem_y as u16).to_be_bytes(),
            &[0, 72],
        ]
        .concat();
        for id in 0..=glyphs {
            let offset = if id > u32::from(glyph) { first + record } else { first };
            table.extend(offset.to_be_bytes());
        }
        table.extend([0, 0]);
        table.extend(lift.to_be_bytes());
        table.extend(*b"png ");
        table.extend(png);

        let mut font = EMOJI.to_vec();
        let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
        let mut records: Vec<[u8; RECORD]> = font[RECORDS..RECORDS + count * RECORD].as_chunks::<RECORD>().0.to_vec();
        let mut added = *b"sbix\0\0\0\0\0\0\0\0\0\0\0\0";
        added[8..12].copy_from_slice(&(font.len() as u32).to_be_bytes());
        added[12..].copy_from_slice(&(table.len() as u32).to_be_bytes());
        let spare = records
            .iter()
            .position(|record| record.starts_with(b"CBDT"))
            .expect("CBDT");
        records[spare] = added;
        records.sort_unstable();
        font[RECORDS..RECORDS + count * RECORD].copy_from_slice(&records.concat());
        font.extend(table);
        (font, bitmap.height)
    }
}
use made::{as_sbix, expected};

fn assert_close(found: &Frame, expected: &Frame, what: &str) {
    let off = found
        .data()
        .iter()
        .zip(expected.data())
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(off <= Some(2), "{what}: {off:?} levels off");
}

#[test]
fn pictures_are_drawn_whole_in_their_own_colors() {
    let red = Color::rgb(255, 0, 0);
    let half = Color::rgba(255, 0, 0, 128);
    for (font, family, content) in [
        (EMOJI, EMOJI_FAMILY, "1\u{a9}"),
        (LAYERS, LAYERS_FAMILY, TARGET_WITH_A_ZERO),
    ] {
        let text = engine(font);
        for size in [13.0, 40.0] {
            for color in [red, half] {
                for raster in [TextRaster::PLAIN, TextRaster::default()] {
                    let typography = style(family, size);
                    let frame = render(&text, &list(content, typography.clone(), color, raster));
                    let what = format!("{family} at {size} in {color:?}");
                    assert_ne!(
                        frame,
                        Frame::from_rgba(SIZE.0, SIZE.1, [20, 22, 26, 255].repeat(16_000)).unwrap()
                    );
                    assert_close(&frame, &expected(&text, content, &typography, color), &what);
                }
            }
        }
    }
}

#[test]
fn only_the_parts_a_font_leaves_to_the_text_have_its_color() {
    let face = FontFace::from_bytes_for_tests(LAYERS.to_vec());
    let glyphs = face.font().expect("the font").charmap();
    let image = |character: u32, ink| {
        let glyph = glyphs.map(character).expect("a glyph").to_u32();
        glyph_image(&face, glyph, 40.0, ink).expect("a picture")
    };
    let has_orange = |pixels: &[u8]| {
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|&[r, g, b, _]| r > 240 && g > 150 && b < 20)
    };
    let [red, blue] = [[255, 0, 0], [0, 0, 255]].map(|ink| image(0xf0b00, ink));
    assert!(red.inked && blue.inked);
    assert_ne!(red.pixels, blue.pixels);
    assert!(
        has_orange(&red.pixels) && has_orange(&blue.pixels),
        "the font's own color stays"
    );
    let [red, blue] = [[255, 0, 0], [0, 0, 255]].map(|ink| image(0xf0100, ink));
    assert!(!red.inked);
    assert!(red == blue, "a gradient of the font's own colors");
}

#[test]
fn a_bitmap_of_an_sbix_table_stands_on_the_baseline() {
    const COPYRIGHT: u16 = 16;
    let (font, height) = as_sbix(COPYRIGHT, 0);
    let (lifted, _) = as_sbix(COPYRIGHT, 50);
    let picture = |font: &[u8]| {
        let face = FontFace::from_bytes_for_tests(font.to_vec());
        glyph_image(&face, u32::from(COPYRIGHT), 109.0, [0; 3]).expect("a picture")
    };
    let (of_noto, standing, lifted) = (picture(EMOJI), picture(&font), picture(&lifted));
    assert_eq!(standing.top, -(height as i32) - 1, "a clear row above it");
    assert_eq!(lifted.top, standing.top - 50);
    assert_eq!(
        standing.pixels, of_noto.pixels,
        "109 pixels per em are the bitmap itself"
    );
}

#[test]
fn a_picture_too_large_to_draw_is_told_of() {
    let text = engine(EMOJI);
    let huge = list("1", style(EMOJI_FAMILY, 3000.0), Color::white(), TextRaster::PLAIN);
    let found = missing_glyphs(&huge, &text);
    assert!(found.has(Code::GlyphUnavailable), "{found:?}");
    let large = list("1", style(EMOJI_FAMILY, 700.0), Color::white(), TextRaster::PLAIN);
    assert!(missing_glyphs(&large, &text).is_empty());
}

#[test]
fn the_space_of_a_font_of_pictures_only_is_blank_and_no_fault() {
    let spaced = |content| list(content, style(EMOJI_FAMILY, 20.0), Color::white(), TextRaster::PLAIN);
    let text = engine(EMOJI);
    assert_ne!(render(&text, &spaced("1 2")), render(&text, &spaced("12")));
}

#[test]
fn a_broken_font_draws_what_it_can_and_never_panics() {
    for font in [EMOJI, LAYERS] {
        for at in (300..font.len()).step_by(97) {
            let mut broken = font.to_vec();
            broken[at] ^= 0xFF;
            let face = FontFace::from_bytes_for_tests(broken);
            for glyph in [4, 16, 60, 130, 175, 200] {
                let _ = glyph_image(&face, glyph, 20.0, [255; 3]);
            }
        }
    }
}
