//! Plain texts shaped by harfrust directly, without parley's analysis, font selection and line layout: a page whose
//! every label changes each frame spends most of its text time there. Only Latin letters, digits and common
//! punctuation in one of the embedded families qualify, and a style takes this path only after its samples came out
//! of it exactly as parley sets them, so pictures and layout never depend on which path a text took.
use std::iter::Peekable;

use harfrust::{Direction, Script, ShapePlan};
use icu_segmenter::{
    LineSegmenter,
    iterators::LineBreakIterator,
    options::{LineBreakOptions, LineBreakStrictness, LineBreakWordOption},
    scaffold::Utf8,
};
use rustc_hash::FxHashMap;
use zelazo_theme::TextAdvances;

use crate::{
    shaped::{ContentWidths, FontFace, GlyphRun, PositionedGlyph, ShapedLine, ShapedText},
    style::{FamilyKey, StyleKey},
};

/// The longest text, in bytes: harfrust numbers clusters by their byte offset in a `u32`.
const LONGEST: usize = 1 << 24;

/// Letters, digits, single spaces between words and punctuation: such a text is set left to right in one font.
pub(crate) fn qualifies(text: &str, style: &StyleKey) -> bool {
    style.parts.is_none()
        && style.features.is_empty()
        && style.advances == TextAdvances::Fractional
        && f32::from_bits(style.letter_spacing) == 0.0
        && matches!(style.family, FamilyKey::Sans | FamilyKey::Mono)
        && !text.starts_with(' ')
        && !text.ends_with(' ')
        && !text.contains("  ")
        && !text.is_empty()
        && text.len() <= LONGEST
        && text.chars().all(|ch| Class::of(ch).is_some())
}

/// The line-breaking classes (UAX #14) of the characters this path takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// Latin letters without combining marks, `_` and `#`.
    Letter,
    Digit,
    Space,
    /// `.`, `,` and `:`.
    Stop,
    Hyphen,
    Slash,
    /// Other punctuation and symbols of Latin texts: where a line may break around them is left to ICU's line
    /// segmenter, as parley leaves it.
    Other,
}

impl Class {
    fn of(ch: char) -> Option<Self> {
        Some(match ch {
            'a'..='z' | 'A'..='Z' | '_' | '#' => Self::Letter,
            '\u{c0}'..='\u{17f}' if !matches!(ch, '\u{d7}' | '\u{f7}') => Self::Letter,
            '0'..='9' => Self::Digit,
            ' ' => Self::Space,
            '.' | ',' | ':' => Self::Stop,
            '-' => Self::Hyphen,
            '/' => Self::Slash,
            // Not the pictographs `©` and `®`, the micro sign of the Greek script, a soft hyphen or a no-break space.
            '!'..='~' | '\u{a1}'..='\u{ff}' if !matches!(ch, '\u{a9}' | '\u{ad}' | '\u{ae}' | '\u{b5}') => Self::Other,
            '\u{2013}' | '\u{2014}' | '\u{2018}' | '\u{2019}' | '\u{201c}' | '\u{201d}' | '\u{2022}' | '\u{2026}'
            | '\u{20ac}' => Self::Other,
            _ => return None,
        })
    }
}

/// Texts a style is checked on before it takes this path: every class of character `qualifies` lets through, pairs
/// that kern, a ligature, accents, a text of digits alone, which harfrust shapes as the common script, and punctuation
/// that ICU breaks around.
pub(crate) const SAMPLES: [&str; 6] = [
    "Hamburgefonstiv 0123456789",
    "AVATAR Wo To Ty 7.5, fi ffl: Qj xyz",
    "Kerning: LT Yo P. r, f.",
    "Za\u{17c}\u{f3}\u{142}\u{107} g\u{119}\u{15b}l\u{105} item-0012-ab a/b #_9 \u{c9}t\u{e9}",
    "00123 4,5:6 -7/8",
    "(50%) +1 [a]{b} \"Q\" 'x'?! a=b*c & @<> ~^| \\ $9; x-(y)",
];

/// What a style's samples came out of parley as: on one line, and broken at a few widths.
pub(crate) struct Expected {
    pub text: &'static str,
    pub shaped: ShapedText,
    pub widths: ContentWidths,
    pub wrapped: Vec<(f32, ShapedText)>,
}

/// The widths a sample is broken at while a style is learned: its narrowest, and two that break it less often.
pub(crate) fn sample_widths(widths: ContentWidths) -> [f32; 3] {
    [
        widths.min.ceil(),
        (widths.min + (widths.max - widths.min) / 3.0).ceil(),
        f32::midpoint(widths.min, widths.max).floor(),
    ]
}

struct Face {
    font: harfrust::Font,
    face: FontFace,
    size: f32,
    scale: f32,
    baseline: f32,
    line_height: f32,
    height: f32,
    latin: ShapePlan,
    common: ShapePlan,
    /// Its samples broke into the lines parley breaks them into.
    wraps: bool,
    /// Which characters no lookup of the font reaches: a text is shaped as the pieces they end.
    alone: Alone,
    words: Words,
}

#[derive(Default)]
pub(crate) struct Quick {
    /// `None` for a style whose samples parley sets otherwise.
    faces: FxHashMap<StyleKey, Option<Face>>,
    shaper: Shaper,
}

impl Quick {
    pub(crate) fn knows(&self, style: &StyleKey) -> bool {
        self.faces.contains_key(style)
    }

    /// Takes the style's font and line from its first sample, then keeps the style only if every sample comes out
    /// of this path exactly as `expected` holds it.
    pub(crate) fn learn(&mut self, style: &StyleKey, expected: &[Expected]) {
        let face = expected.first().and_then(|first| Face::of(&first.shaped));
        let shaper = &mut self.shaper;
        let checked = face.and_then(|mut face| {
            let shapes = expected.iter().all(|sample| {
                (shaper.glyphs(&mut face, None, sample.text))
                    .and_then(|glyphs| shape(&face, glyphs, sample.text))
                    .is_some_and(|(shaped, widths)| shaped == sample.shaped && widths == sample.widths)
            });
            shapes.then_some(face)
        });
        let checked = checked.map(|mut face| {
            face.wraps = expected.iter().all(|sample| {
                sample.wrapped.iter().all(|(width, lines)| {
                    let glyphs = shaper.glyphs(&mut face, None, sample.text);
                    glyphs
                        .and_then(|glyphs| wrap(&face, glyphs, sample.text, *width))
                        .as_ref()
                        == Some(lines)
                })
            });
            face
        });
        self.faces.insert(style.clone(), checked);
    }

    /// `text` broken into lines at `max_width`; `None` when its style does not take this path or does not wrap on it.
    pub(crate) fn wrap(&mut self, style: &StyleKey, text: &str, max_width: f32) -> Option<ShapedText> {
        let face = self.faces.get_mut(style)?.as_mut().filter(|face| face.wraps)?;
        let glyphs = self.shaper.glyphs(face, Some(style), text)?;
        wrap(face, glyphs, text, max_width)
    }

    /// `text` on one line and its content widths; `None` when its style does not take this path.
    pub(crate) fn shape(&mut self, style: &StyleKey, text: &str) -> Option<(ShapedText, ContentWidths)> {
        let face = self.faces.get_mut(style)?.as_mut()?;
        let glyphs = self.shaper.glyphs(face, Some(style), text)?;
        shape(face, glyphs, text)
    }
}

impl Face {
    fn of(sample: &ShapedText) -> Option<Self> {
        let ([line], [run]) = (sample.lines.as_slice(), sample.runs.as_slice()) else {
            return None;
        };
        if !run.face.coords().is_empty() || run.face.slant() != 0.0 || line.x != 0.0 {
            return None;
        }
        let (data, _) = run.face.blob().clone().into_raw_parts();
        let alone = skrifa::raw::FontRef::from_index((*data).as_ref(), run.face.index).map_or_default(|font| Alone {
            space: alone::shapes_alone(&font, ' '),
            digits: ('0'..='9').all(|digit| alone::shapes_alone(&font, digit)),
        });
        let font = harfrust::Font::new(data, run.face.index)?;
        let plan = |script: Script| ShapePlan::new(&font, Direction::LeftToRight, Some(script), None, &[]);
        let (latin, common) = (plan(Script::LATIN), plan(Script::COMMON));
        Some(Self {
            scale: run.font_size / f32::from(font.units_per_em()),
            font,
            face: run.face.clone(),
            size: run.font_size,
            baseline: line.baseline,
            line_height: line.line_height,
            height: sample.height,
            latin,
            common,
            wraps: false,
            alone,
            words: Words::default(),
        })
    }
}

/// The steps parley takes for a text of one run on one line: glyph origins from the running sum of the glyphs'
/// advances, the line's width and the content widths from the running sums of its clusters' advances, and the
/// space before a break hanging.
fn shape(face: &Face, shaped: &[Glyph], text: &str) -> Option<(ShapedText, ContentWidths)> {
    let mut glyphs = Vec::with_capacity(shaped.len());
    let mut offset = 0.0_f32;
    let mut clusters = Clusters::new(text);
    for glyph in shaped {
        let advance = glyph.x_advance as f32 * face.scale;
        glyphs.push(PositionedGlyph {
            id: glyph.id,
            x: glyph.x_offset as f32 * face.scale + offset,
            y: -(glyph.y_offset as f32) * face.scale + face.baseline,
            text: glyph.cluster,
        });
        offset += advance;
        let class = text.get(glyph.cluster as usize..)?.chars().next().and_then(Class::of)?;
        clusters.glyph(glyph.cluster, advance, class);
    }
    let widths = clusters.finish();
    let shaped = ShapedText {
        width: widths.max,
        height: face.height,
        lines: vec![ShapedLine {
            x: 0.0,
            baseline: face.baseline,
            line_height: face.line_height,
            width: widths.max,
            text: 0..text.len(),
        }],
        runs: vec![GlyphRun {
            face: face.face.clone(),
            font_size: face.size,
            line: 0,
            glyphs,
        }],
        hidden: 0..0,
        glyph_ink: crate::shaped::GlyphInk::default(),
    };
    Some((shaped, widths))
}

/// parley's content widths over the clusters of one run, fed glyph by glyph in logical order.
struct Clusters<'text> {
    /// The cluster being summed: where it starts, its advance so far and the class of its first character.
    current: Option<(u32, f32, Class)>,
    breaks: Opportunities<'text>,
    min: f32,
    running_min: f32,
    running_max: f32,
    hanging: f32,
}

impl<'text> Clusters<'text> {
    fn new(text: &'text str) -> Self {
        Self {
            current: None,
            breaks: Opportunities::of(text),
            min: 0.0,
            running_min: 0.0,
            running_max: 0.0,
            hanging: 0.0,
        }
    }

    fn glyph(&mut self, cluster: u32, advance: f32, class: Class) {
        match &mut self.current {
            Some((start, sum, _)) if *start == cluster => *sum += advance,
            _ => {
                self.close();
                self.current = Some((cluster, 0.0 + advance, class));
            }
        }
    }

    fn close(&mut self) {
        let Some((start, advance, class)) = self.current.take() else {
            return;
        };
        if self.breaks.before(start, class) {
            self.min = self.min.max(self.running_min - self.hanging);
            self.running_min = 0.0;
        }
        self.running_min += advance;
        self.running_max += advance;
        self.hanging = if class == Class::Space {
            self.hanging + advance
        } else {
            0.0
        };
    }

    fn finish(mut self) -> ContentWidths {
        self.close();
        let min = self.min.max(self.running_min - self.hanging);
        let max = (self.running_max - self.hanging).max(0.0).max(min);
        ContentWidths { min, max }
    }
}

/// Where the line breaker parley uses lets a line of these classes break, character by character: after spaces
/// (not before a stop or a slash), and after a hyphen or a slash before a letter.
#[derive(Default)]
struct Breaks {
    /// The last character that is not a space; `None` at the start.
    last: Option<Class>,
    spaced: bool,
}

impl Breaks {
    /// Whether a line may break before a character of `class`, then takes it in.
    fn before(&mut self, class: Class) -> bool {
        if class == Class::Space {
            self.spaced = true;
            return false;
        }
        let breaks = match self.last {
            Some(_) if self.spaced => !matches!(class, Class::Stop | Class::Slash),
            Some(Class::Hyphen | Class::Slash) => class == Class::Letter,
            _ => false,
        };
        self.last = Some(class);
        self.spaced = false;
        breaks
    }
}

/// Where a line may break before each cluster, asked cluster by cluster in logical order.
enum Opportunities<'text> {
    Classes(Breaks),
    /// The byte offsets ICU's line segmenter breaks at, set up as parley sets it up, for a text with a character
    /// `Breaks` does not know.
    Segmented(Peekable<LineBreakIterator<'static, 'text, Utf8>>),
}

impl<'text> Opportunities<'text> {
    fn of(text: &'text str) -> Self {
        if !text.chars().any(|ch| Class::of(ch) == Some(Class::Other)) {
            return Self::Classes(Breaks::default());
        }
        let mut options = LineBreakOptions::default();
        options.strictness = Some(LineBreakStrictness::Strict);
        options.word_option = Some(LineBreakWordOption::Normal);
        Self::Segmented(
            LineSegmenter::new_for_non_complex_scripts(options)
                .segment_str(text)
                .peekable(),
        )
    }

    /// Whether a line may break before the cluster starting at byte `start`, whose first character is of `class`.
    fn before(&mut self, start: u32, class: Class) -> bool {
        match self {
            Self::Classes(breaks) => breaks.before(class),
            Self::Segmented(found) => {
                let start = start as usize;
                while found.next_if(|&at| at < start).is_some() {}
                start != 0 && found.next_if_eq(&start).is_some()
            }
        }
    }
}

#[path = "quick_alone.rs"]
mod alone;
#[path = "quick_shaper.rs"]
mod shaper;
#[path = "quick_wrap.rs"]
mod wrapping;

use shaper::{Alone, Glyph, Shaper, Words};
use wrapping::wrap;

#[cfg(test)]
#[path = "quick_tests.rs"]
mod tests;
