//! Lines set with glyph advances on whole pixels (`TextAdvances::Pixel`). parley keeps the advances it shaped, so the
//! glyphs of its lines are placed again here, and wrapped text is broken here and the breaks handed to parley.
use std::ops::Range;

use parley::{BreakReason, Cluster, Layout, Line, PositionedLayoutItem, Run};
use skrifa::{
    FontRef, GlyphId,
    instance::{LocationRef, NormalizedCoord, Size},
    metrics::GlyphMetrics,
};
use zelazo_theme::Typography;

use crate::{
    carets::Step,
    engine::Words,
    shaped::{ContentWidths, FontFace, GlyphRun, PositionedGlyph, ShapedLine, ShapedText},
};

/// `FreeType` keeps an advance in 26.6 fixed point and rounds it half up to whole pixels.
pub(crate) fn pixel(advance: f32) -> f32 {
    ((advance * 64.0).round() / 64.0 + 0.5).floor()
}

/// What the advances of a text set on whole pixels are made of.
#[derive(Clone, Copy)]
pub(crate) struct Spacing {
    letters: f32,
    /// The pixel advances are rounded to; more than one of the display when the text is drawn larger than laid out.
    step: f32,
}

impl Spacing {
    /// `None` for a text set with the advances it is shaped with.
    pub(crate) fn of(typography: &Typography) -> Option<Self> {
        typography.advances.step().map(|step| Self {
            letters: typography.letter_spacing,
            step,
        })
    }

    fn whole(self, advance: f32) -> f32 {
        pixel(advance / self.step) * self.step
    }
}

/// One line with its glyphs placed on whole-pixel advances.
pub(crate) struct PixelLine {
    /// The grapheme clusters in visual order.
    pub steps: Vec<Step>,
    pub runs: Vec<GlyphRun>,
    /// Without the whitespace that hangs at its end, and without kerning between its last glyph and the next one.
    pub width: f32,
    /// Every cluster, the last glyph kerned with whatever follows: what the line adds when more text goes after it.
    pub full: f32,
}

struct Atom {
    clusters: Vec<Range<usize>>,
    glyphs: Vec<(u32, f32, f32)>,
    advance: f32,
    hangs: bool,
    ends_line: bool,
    last_kerning: f32,
}

pub(crate) fn pixel_line(line: &Line<'_, ()>, line_index: usize, text: &str, spacing: Spacing) -> PixelLine {
    placed_line(line, line_index, text, spacing, line.metrics().hanging_advance > 0.0)
}

/// `pixel_line`, its end whitespace also hanging when the whole line is wider than `width`, as parley lets it hang
/// with fractional advances.
fn pixel_line_in(
    line: &Line<'_, ()>,
    line_index: usize,
    text: &str,
    spacing: Spacing,
    width: Option<f32>,
) -> PixelLine {
    let placed = pixel_line(line, line_index, text, spacing);
    match width {
        Some(width) if placed.full > width + SUM_SLACK => placed_line(line, line_index, text, spacing, true),
        _ => placed,
    }
}

fn placed_line(line: &Line<'_, ()>, line_index: usize, text: &str, spacing: Spacing, wrapped: bool) -> PixelLine {
    let baselines: Vec<(usize, f32)> = line
        .items()
        .filter_map(|item| match item {
            PositionedLayoutItem::GlyphRun(run) => Some((run.run().index(), run.baseline())),
            PositionedLayoutItem::InlineBox(_) => None,
        })
        .collect();
    // Whitespace hangs where parley lets it hang with fractional advances: the last line of a text that fits keeps
    // the spaces it ends in, so a text followed by another in a row keeps the space between them.
    let last_ink = line
        .runs()
        .flat_map(|run| run.clusters().map(|cluster| cluster.text_range()))
        .filter(|range| !wrapped || !hangs(text, range))
        .map(|range| range.start)
        .max();
    let mut line_out = PixelLine {
        steps: Vec::new(),
        runs: Vec::new(),
        width: 0.0,
        full: 0.0,
    };
    let mut x = line.metrics().offset;
    let mut end_kerning = 0.0;
    for run in line.runs() {
        let baseline = baselines
            .iter()
            .find(|(index, _)| *index == run.index())
            .map_or(line.metrics().baseline, |(_, baseline)| *baseline);
        let (mut atoms, kerning) = atoms(&run, text, spacing, last_ink);
        end_kerning += kerning;
        if run.is_rtl() {
            atoms.reverse();
        }
        let mut glyphs = Vec::new();
        for atom in &atoms {
            for &(id, along, y) in &atom.glyphs {
                glyphs.push(PositionedGlyph {
                    id,
                    // Without subpixel positioning a glyph is drawn at the whole pixel nearest to its pen position.
                    x: (x + along).round(),
                    y: y + baseline,
                    text: byte(atom.clusters.first().map_or(0, |range| range.start)),
                });
            }
            let share = atom.advance / atom.clusters.len().max(1) as f32;
            let mut clusters = atom.clusters.clone();
            if run.is_rtl() {
                clusters.reverse();
            }
            for range in clusters {
                line_out.steps.push(Step {
                    text: range,
                    advance: share,
                    rtl: run.is_rtl(),
                });
            }
            x += atom.advance;
            line_out.full += atom.advance;
            if !atom.hangs {
                line_out.width += atom.advance;
            }
        }
        if !glyphs.is_empty() {
            line_out.runs.push(GlyphRun {
                face: FontFace::of_run(&run),
                font_size: run.font_size(),
                line: line_index,
                glyphs,
            });
        }
    }
    line_out.full += end_kerning;
    line_out
}

/// The atoms of `run` in logical order (a ligature is one atom over several clusters) and the kerning the last inked
/// glyph of the line, when it is in this run, leaves out.
fn atoms(run: &Run<'_, ()>, text: &str, spacing: Spacing, last_ink: Option<usize>) -> (Vec<Atom>, f32) {
    let font = run.font();
    let font_ref = FontRef::from_index(font.data.as_ref(), font.index).ok();
    let coords: Vec<NormalizedCoord> = run
        .normalized_coords()
        .iter()
        .map(|coord| NormalizedCoord::from_bits(coord.to_bits()))
        .collect();
    let metrics = font_ref
        .as_ref()
        .map(|font| GlyphMetrics::new(font, Size::new(run.font_size()), LocationRef::new(&coords)));
    let trailing = |range: &Range<usize>| hangs(text, range) && last_ink.is_none_or(|ink| range.start > ink);
    let mut atoms: Vec<Atom> = Vec::new();
    let mut end_kerning = 0.0;
    for cluster in run.clusters() {
        let range = cluster.text_range();
        let ends_line = last_ink == Some(range.start);
        if cluster.is_ligature_continuation()
            && let Some(atom) = atoms.last_mut()
        {
            atom.hangs &= trailing(&range);
            atom.ends_line |= ends_line;
            atom.clusters.push(range);
            continue;
        }
        let (glyphs, advance, last_kerning) = place_glyphs(&cluster, metrics.as_ref(), spacing);
        atoms.push(Atom {
            hangs: trailing(&range),
            ends_line,
            last_kerning,
            clusters: vec![range],
            glyphs,
            advance,
        });
    }
    for atom in atoms.iter_mut().filter(|atom| atom.ends_line) {
        atom.advance -= atom.last_kerning;
        end_kerning += atom.last_kerning;
    }
    (atoms, end_kerning)
}

/// The glyphs of an atom across from its start, its advance, and the kerning of its last glyph in that advance.
fn place_glyphs(
    cluster: &Cluster<'_, ()>,
    metrics: Option<&GlyphMetrics<'_>>,
    spacing: Spacing,
) -> (Vec<(u32, f32, f32)>, f32, f32) {
    let shaped: Vec<_> = cluster.glyphs().collect();
    let mut placed = Vec::with_capacity(shaped.len());
    let mut along = 0.0;
    let mut last_kerning = 0.0;
    for (index, glyph) in shaped.iter().enumerate() {
        // parley adds the letter spacing to the last glyph of an atom; it is added back unrounded.
        let kerned = if index + 1 == shaped.len() {
            glyph.advance - spacing.letters
        } else {
            glyph.advance
        };
        // A glyph set without an advance (an invisible mark is the glyph of a space) has none that kerning took away.
        let own = metrics
            .filter(|_| kerned != 0.0)
            .and_then(|metrics| metrics.advance_width(GlyphId::new(glyph.id)))
            .unwrap_or(kerned);
        placed.push((glyph.id, along + glyph.x, glyph.y));
        last_kerning = spacing.whole(kerned - own);
        along += spacing.whole(own) + last_kerning;
    }
    if !shaped.is_empty() {
        along += spacing.letters;
    }
    (placed, along, last_kerning)
}

/// Whitespace that hangs past the end of a line (parley's `whitespace_hangs` for collapsing white space).
fn hangs(text: &str, range: &Range<usize>) -> bool {
    text.get(range.clone()).is_some_and(|part| {
        part.chars().all(|c| {
            matches!(
                c,
                ' ' | '\t' | '\u{3000}' | '\n' | '\r' | '\u{0b}' | '\u{0c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
            )
        })
    })
}

fn byte(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

/// `layout`, already broken into lines, as `collect` gives it with every glyph placed on whole-pixel advances.
pub(crate) fn collect_pixel(layout: &Layout<()>, text: &str, spacing: Spacing, max_width: Option<f32>) -> ShapedText {
    let mut lines = Vec::new();
    let mut runs = Vec::new();
    let mut width: f32 = 0.0;
    for (index, line) in layout.lines().enumerate() {
        let placed = pixel_line_in(&line, index, text, spacing, max_width);
        let metrics = line.metrics();
        width = width.max(placed.width);
        lines.push(ShapedLine {
            x: metrics.offset,
            baseline: metrics.baseline,
            line_height: metrics.line_height,
            width: placed.width,
            text: line.text_range(),
        });
        runs.extend(placed.runs);
    }
    ShapedText {
        width,
        height: layout.height(),
        lines,
        runs,
        hidden: 0..0,
        glyph_ink: crate::shaped::GlyphInk::default(),
    }
}

/// A piece of text between two break opportunities, with the whitespace after it.
struct Segment {
    chars: u32,
    width: f32,
    full: f32,
    hard: bool,
}

fn chars_in(text: &str, range: Range<usize>) -> u32 {
    let chars = text.get(range).map_or(0, |part| part.chars().count());
    u32::try_from(chars).unwrap_or(u32::MAX)
}

/// The pieces of `layout` that never break, as parley breaks it at every opportunity; one wider than `limit` comes in
/// parts that are not.
fn segments(layout: &mut Layout<()>, text: &str, spacing: Spacing, limit: Option<f32>) -> Vec<Segment> {
    layout.break_all_lines(Some(0.0));
    let mut segments = Vec::new();
    for (index, line) in layout.lines().enumerate() {
        let placed = pixel_line(&line, index, text, spacing);
        let mut segment = Segment {
            chars: chars_in(text, line.text_range()),
            width: placed.width,
            full: placed.full,
            hard: line.break_reason() == BreakReason::Explicit,
        };
        if let Some(limit) = limit.filter(|limit| placed.width > limit + SUM_SLACK) {
            segments.extend(first_parts(placed.steps, text, limit, &mut segment));
        }
        segments.push(segment);
    }
    segments
}

/// The parts of a word that fill lines `limit` wide, at least a cluster each; `word` keeps what is left of it.
fn first_parts(mut steps: Vec<Step>, text: &str, limit: f32, word: &mut Segment) -> Vec<Segment> {
    steps.sort_by_key(|step| step.text.start);
    let mut parts = Vec::new();
    let (mut chars, mut x) = (0, 0.0);
    for step in steps {
        if chars > 0 && x + step.advance > limit + SUM_SLACK && !hangs(text, &step.text) {
            word.chars = word.chars.saturating_sub(chars);
            word.width -= x;
            word.full -= x;
            parts.push(Segment {
                chars,
                width: x,
                full: x,
                hard: false,
            });
            (chars, x) = (0, 0.0);
        }
        chars += chars_in(text, step.text);
        x += step.advance;
    }
    parts
}

/// The narrowest and widest the text can be set; leaves `layout` broken at every hard line break.
pub(crate) fn content_widths(layout: &mut Layout<()>, text: &str, spacing: Spacing) -> ContentWidths {
    let min = segments(layout, text, spacing, None)
        .iter()
        .map(|segment| segment.width)
        .fold(0.0, f32::max);
    layout.break_all_lines(None);
    let max = collect_pixel(layout, text, spacing, None).width;
    ContentWidths { min, max }
}

const SUM_SLACK: f32 = 1.0 / 1024.0;

enum Planned {
    /// Ends after this many chars, where the text may wrap.
    Wrapped(u32),
    /// Runs to the next hard line break or the end of the text.
    Hard,
}

/// Breaks `layout` greedily so no line is wider than `width` once its advances are rounded, unless a single piece
/// that never breaks is wider by itself; with `Words::Broken` such a piece is broken too.
pub(crate) fn break_lines(layout: &mut Layout<()>, text: &str, spacing: Spacing, width: Option<f32>, words: Words) {
    let Some(width) = width else {
        layout.break_all_lines(None);
        return;
    };
    let mut plan = Vec::new();
    let (mut chars, mut x, mut empty) = (0, 0.0, true);
    let limit = (words == Words::Broken).then_some(width);
    for segment in segments(layout, text, spacing, limit) {
        // The sums here and in `collect_pixel` add the same advances in another order.
        if !empty && x + segment.width > width + SUM_SLACK {
            plan.push(Planned::Wrapped(chars));
            (chars, x) = (0, 0.0);
        }
        chars += segment.chars;
        x += segment.full;
        empty = false;
        if segment.hard {
            plan.push(Planned::Hard);
            (chars, x, empty) = (0, 0.0, true);
        }
    }
    let mut breaker = layout.break_lines();
    breaker.state_mut().set_layout_max_advance(f32::MAX);
    breaker.state_mut().set_line_max_advance(f32::MAX);
    for line in plan {
        match line {
            Planned::Wrapped(chars) => drop(breaker.break_next_with_length(chars)),
            Planned::Hard => drop(breaker.break_next()),
        }
    }
    // The rest after the last hard break, and the empty line a final line break leaves.
    while breaker.break_next().is_some() {}
    breaker.finish();
}
