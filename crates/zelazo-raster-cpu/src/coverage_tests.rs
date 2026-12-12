use tiny_skia::{Paint, PathBuilder, Rect};
use zelazo_theme::TextHinting;

use super::*;

fn background(width: u32, height: u32) -> Pixmap {
    let mut pixmap = Pixmap::new(width, height).unwrap();
    for (index, pixel) in pixmap.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let alpha = (index * 37 % 256) as u8;
        pixel.copy_from_slice(&[alpha / 3, alpha / 2, alpha, alpha]);
    }
    pixmap
}

fn glyph_like() -> Path {
    let mut builder = PathBuilder::new();
    builder.move_to(0.3, -9.7);
    builder.quad_to(6.1, -12.2, 8.9, -4.4);
    builder.cubic_to(9.7, 1.3, 4.2, 3.9, 1.1, 2.6);
    builder.line_to(3.4, -1.15);
    builder.quad_to(6.6, -3.3, 2.2, -6.8);
    builder.close();
    builder.push_circle(4.0, -3.0, 1.7);
    builder.finish().unwrap()
}

#[test]
fn cached_coverage_blends_bit_for_bit_like_fill_path() {
    let (width, height) = (96, 64);
    let small = glyph_like();
    let large = small.clone().transform(Transform::from_scale(2.7, 2.3)).unwrap();
    let mut clip = Mask::new(width, height).unwrap();
    let clip_path = PathBuilder::from_rect(Rect::from_xywh(5.5, 7.25, 60.6, 40.3).unwrap());
    clip.fill_path(&clip_path, FillRule::Winding, true, Transform::identity());
    let colors = [
        Color::from_rgba8(20, 200, 90, 255),
        Color::from_rgba8(255, 255, 255, 255),
        Color::from_rgba8(240, 30, 120, 140),
        Color::from_rgba8(7, 99, 201, 13),
    ];
    let mut cache = CoverageCache::<GlyphKey>::default();
    let mut seed = 0x2545_f491_u32;
    let mut next = move |limit: f32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1 << 24) as f32 * limit - 4.0
    };
    for index in 0..300 {
        let (x, y) = (next(width as f32 + 8.0), next(height as f32 + 8.0) + 6.0);
        let path = if index % 2 == 0 { &small } else { &large };
        for color in colors {
            for mask in [None, Some(&clip)] {
                let mut paint = Paint::default();
                paint.set_color(color);
                paint.anti_alias = true;
                paint.force_hq_pipeline = true;
                let mut expected = background(width, height);
                expected.fill_path(path, &paint, FillRule::Winding, Transform::from_translate(x, y), mask);
                let mut actual = background(width, height);
                let key = (0, 0, index, 0, x.to_bits(), y.to_bits(), TextRaster::PLAIN, None);
                cache.fill(&mut actual, key, path, (x, y), (color, TextCoverage::Linear), mask);
                assert!(actual.data() == expected.data(), "{x} {y} {color:?} {}", mask.is_some());
            }
        }
    }
}

fn moved_glyphs_match_fill_path(fraction: impl Fn(u32) -> f32) {
    use zelazo_ir::Diagnostics;
    use zelazo_text::TextEngine;
    use zelazo_theme::{FontFamily, TextAdvances, Typography};

    let (width, height) = (48, 1200);
    let mut engine = TextEngine::new();
    let mut outlines = crate::outlines::Outlines::default();
    let mut found = Diagnostics::default();
    let mut cache = CoverageCache::<GlyphKey>::default();
    let color = Color::from_rgba8(220, 220, 210, 255);
    for (family, size) in [
        (FontFamily::Mono, 13.0),
        (FontFamily::Sans, 14.0),
        (FontFamily::Sans, 21.0),
    ] {
        let typography = Typography {
            family,
            size,
            weight: 400,
            line_height: size * 1.4,
            letter_spacing: 0.0,
            italic: false,
            advances: TextAdvances::Fractional,
        };
        let shaped = engine.shape("fn main() { let q = &W[7]; }", &typography, None);
        for run in &shaped.runs {
            for glyph in &run.glyphs {
                let Some(path) = outlines.get(&run.face, (glyph.id, run.font_size, TextHinting::Off), &mut found)
                else {
                    continue;
                };
                for line in 0..22 {
                    let x = 8.0 + fraction(line) + glyph.x % 16.0;
                    let y = (line * 53) as f32 + fraction(line + 1) + glyph.y;
                    let mut paint = tiny_skia::Paint::default();
                    paint.set_color(color);
                    paint.anti_alias = true;
                    paint.force_hq_pipeline = true;
                    let mut expected = background(width, height);
                    expected.fill_path(
                        &path.path,
                        &paint,
                        FillRule::Winding,
                        Transform::from_translate(x, y),
                        None,
                    );
                    let mut actual = background(width, height);
                    let fraction = ((x - x.floor()).to_bits(), (y - y.floor()).to_bits());
                    let key = (
                        0,
                        0,
                        glyph.id,
                        run.font_size.to_bits(),
                        fraction.0,
                        fraction.1,
                        TextRaster::PLAIN,
                        None,
                    );
                    cache.fill_moved(
                        &mut actual,
                        key,
                        &path.path,
                        (x, y),
                        (color, TextCoverage::Linear),
                        None,
                    );
                    assert!(actual.data() == expected.data(), "{size} {} {x} {y}", glyph.id);
                }
            }
        }
    }
}

#[test]
fn glyphs_moved_by_whole_pixels_blend_bit_for_bit_like_fill_path() {
    moved_glyphs_match_fill_path(|line| [0.0, 0.5, 0.25, 0.75, 0.125][line as usize % 5]);
    moved_glyphs_match_fill_path(|line| (line as f32 * 0.618_034).fract());
}

mod moves {
    use zelazo_ir::Diagnostics;
    use zelazo_text::TextEngine;
    use zelazo_theme::{FontFamily, TextAdvances, Typography};

    use super::*;

    const SIDE: u32 = 4200;

    struct Sweep {
        big: Mask,
        cache: CoverageCache<GlyphKey>,
        movable: u32,
        differ: u32,
    }

    impl Sweep {
        fn check(&mut self, path: &crate::outlines::Outline, (x, y): (f32, f32)) {
            self.big
                .fill_path(&path.path, FillRule::Winding, true, Transform::from_translate(x, y));
            let coverage = self
                .cache
                .measure_alone(&path.path, (x - x.floor(), y - y.floor()))
                .unwrap();
            let width = coverage.width as i32;
            let height = coverage.alpha.len() as i32 / width;
            let (left, top) = (coverage.left + x.floor() as i32, coverage.top + y.floor() as i32);
            let mut same = true;
            let data = self.big.data_mut();
            for row in (top - 2)..(top + height + 2) {
                for column in (left - 2)..(left + width + 2) {
                    let index = (row * SIDE as i32 + column) as usize;
                    let (line, offset) = (row - top, column - left);
                    let inside = (0..height).contains(&line) && (0..width).contains(&offset);
                    let moved = if inside {
                        coverage.alpha[(line * width + offset) as usize]
                    } else {
                        0
                    };
                    same &= data[index] == moved;
                    data[index] = 0;
                }
            }
            if moves_exactly(path.grain, path.path.bounds(), (x, y)) {
                self.movable += 1;
                assert!(same, "{x} {y}");
            } else if !same {
                self.differ += 1;
            }
        }
    }

    #[test]
    fn whole_pixel_moves_of_every_bundled_glyph_match_where_moves_exactly_allows_them() {
        let mut engine = TextEngine::new();
        let mut outlines = crate::outlines::Outlines::default();
        let mut found = Diagnostics::default();
        let mut sweep = Sweep {
            big: Mask::new(SIDE, SIDE).unwrap(),
            cache: CoverageCache::default(),
            movable: 0,
            differ: 0,
        };
        let mut seed = 0x9e37_79b9_u32;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let text: String = (0x21_u8..0x7f)
            .map(char::from)
            .chain("ąćęłńóśźżĄĆĘŁŃÓŚŹŻ€…".chars())
            .collect();
        for family in [FontFamily::Sans, FontFamily::Mono] {
            for size in [11.0, 13.0, 14.0, 16.0, 19.5, 21.0, 32.0] {
                let typography = Typography {
                    family: family.clone(),
                    size,
                    weight: 400,
                    line_height: size * 1.4,
                    letter_spacing: 0.0,
                    italic: false,
                    advances: TextAdvances::Fractional,
                };
                let shaped = engine.shape(&text, &typography, None);
                for glyph in shaped
                    .runs
                    .iter()
                    .flat_map(|run| run.glyphs.iter().map(move |glyph| (run, glyph)))
                {
                    let (run, glyph) = glyph;
                    let Some(path) =
                        outlines.get(&run.face, (glyph.id, run.font_size, TextHinting::Smooth), &mut found)
                    else {
                        continue;
                    };
                    for case in 0..24 {
                        let mut position = || {
                            let fraction = match next() % 3 {
                                0 => (next() >> 8) as f32 / (1 << 24) as f32,
                                1 => (next() % 64) as f32 / 64.0,
                                _ => 1.0 - (next() % 256) as f32 * 1.0e-6,
                            };
                            let power = [128.0, 512.0, 1024.0, 2048.0, 4096.0][(next() % 5) as usize];
                            let whole = if case % 2 == 0 {
                                power - 30.0 + (next() % 40) as f32
                            } else {
                                80.0 + (next() % 4000) as f32
                            };
                            (whole + fraction).min(4140.0)
                        };
                        let (x, y) = (position(), position());
                        sweep.check(&path, (x, y));
                    }
                }
            }
        }
        assert!(
            sweep.movable > 30_000 && sweep.differ > 0,
            "{} {}",
            sweep.movable,
            sweep.differ
        );
    }
}

#[test]
fn round_ties_even_matches_the_standard_one_on_the_stored_range() {
    let halves = (0..256).flat_map(|whole| {
        let half = whole as f32 + 0.5;
        (-40..=40).map(move |step| f32::from_bits(half.to_bits().wrapping_add_signed(step)))
    });
    let spread = (0..=255.0_f32.to_bits()).step_by(997).map(f32::from_bits);
    for value in halves
        .chain(spread)
        .filter(|&value| value <= 255.0)
        .chain([-0.0, f32::NAN])
    {
        assert_eq!(round_ties_even(value) as u8, value.round_ties_even() as u8, "{value}");
    }
}

#[test]
fn remembered_blends_over_one_background_match_fill_path() {
    let (width, height) = (80, 60);
    let shape = glyph_like().transform(Transform::from_scale(1.7, 1.4)).unwrap();
    let mut expected = Pixmap::new(width, height).unwrap();
    expected.fill(Color::from_rgba8(30, 31, 38, 255));
    let mut actual = expected.clone();
    let colors = [
        Color::from_rgba8(220, 220, 210, 255),
        Color::from_rgba8(120, 200, 255, 255),
        Color::from_rgba8(250, 90, 40, 150),
    ];
    let mut cache = CoverageCache::<GlyphKey>::default();
    for index in 0..240_u32 {
        let (x, y) = (
            (index * 7 % 67) as f32 + 0.25 * (index % 4) as f32,
            (index * 11 % 47) as f32 + 15.5,
        );
        let color = colors[(index / 5) as usize % colors.len()];
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        paint.force_hq_pipeline = true;
        expected.fill_path(&shape, &paint, FillRule::Winding, Transform::from_translate(x, y), None);
        let key = (0, 0, index % 8, 0, x.to_bits(), y.to_bits(), TextRaster::PLAIN, None);
        cache.fill(&mut actual, key, &shape, (x, y), (color, TextCoverage::Linear), None);
        assert!(actual.data() == expected.data(), "{index}");
    }
}
