//! A plain label broken into lines the way parley's line breaker breaks a text of one run in one style: atoms (here
//! harfrust's clusters) are added while the line stays within the width, a cluster that does not fit takes the last
//! break opportunity of the line, or overflows when there is none, and the space before a break hangs.

use std::ops::Range;

use super::{Class, Face, Glyph, Opportunities};
use crate::shaped::{GlyphRun, PositionedGlyph, ShapedLine, ShapedText};

struct Cluster {
    glyphs: Range<usize>,
    text: usize,
    advance: f32,
    class: Class,
    breaks_before: bool,
}

struct Line {
    clusters: Range<usize>,
    advance: f32,
    hanging: f32,
}

pub(super) fn wrap(face: &Face, found: &[Glyph], text: &str, max_width: f32) -> Option<ShapedText> {
    let clusters = clusters(face, found, text)?;
    let lines = break_lines(&clusters, max_width);
    let mut shaped = ShapedText {
        width: 0.0,
        height: 0.0,
        lines: Vec::with_capacity(lines.len()),
        runs: Vec::with_capacity(lines.len()),
        hidden: 0..0,
        glyph_ink: crate::shaped::GlyphInk::default(),
    };
    // parley sums the line heights in f64 and puts each line's top at the rounded sum.
    let mut top = 0.0_f64;
    for (index, line) in lines.iter().enumerate() {
        let baseline = top.round() as f32 + face.baseline;
        let (first, last) = (clusters.get(line.clusters.start)?, clusters.get(line.clusters.end - 1)?);
        let end = clusters.get(line.clusters.end).map_or(text.len(), |next| next.text);
        let width = line.advance - line.hanging;
        shaped.width = shaped.width.max(width);
        shaped.lines.push(ShapedLine {
            x: 0.0,
            baseline,
            line_height: face.line_height,
            width,
            text: first.text..end,
        });
        let glyphs = first.glyphs.start..last.glyphs.end;
        let mut offset = 0.0_f32;
        let placed = found.get(glyphs)?.iter().map(|glyph| {
            let placed = PositionedGlyph {
                id: glyph.id,
                x: glyph.x_offset as f32 * face.scale + offset,
                y: -(glyph.y_offset as f32) * face.scale + baseline,
                text: glyph.cluster,
            };
            offset += glyph.x_advance as f32 * face.scale;
            placed
        });
        shaped.runs.push(GlyphRun {
            face: face.face.clone(),
            font_size: face.size,
            line: index,
            glyphs: placed.collect(),
        });
        top += f64::from(face.line_height);
    }
    shaped.height = top as f32;
    Some(shaped)
}

/// The clusters of the shaped text in logical order, each with its advance summed glyph by glyph as parley sums it.
fn clusters(face: &Face, shaped: &[Glyph], text: &str) -> Option<Vec<Cluster>> {
    let mut clusters: Vec<Cluster> = Vec::with_capacity(shaped.len());
    let mut breaks = Opportunities::of(text);
    for (index, glyph) in shaped.iter().enumerate() {
        let advance = glyph.x_advance as f32 * face.scale;
        let start = glyph.cluster as usize;
        match clusters.last_mut() {
            Some(last) if last.text == start => {
                last.glyphs.end = index + 1;
                last.advance += advance;
            }
            _ => {
                let class = text.get(start..)?.chars().next().and_then(Class::of)?;
                clusters.push(Cluster {
                    glyphs: index..index + 1,
                    text: start,
                    advance: 0.0 + advance,
                    class,
                    breaks_before: breaks.before(glyph.cluster, class),
                });
            }
        }
    }
    Some(clusters)
}

/// The lines as parley's `BreakLines::break_next` finds them for clusters of one style with no spacing between them.
fn break_lines(clusters: &[Cluster], max_width: f32) -> Vec<Line> {
    let mut lines = Vec::new();
    let (mut start, mut at, mut x) = (0, 0, 0.0_f32);
    let mut boundary: Option<(usize, f32)> = None;
    while let Some(cluster) = clusters.get(at) {
        if cluster.breaks_before && x != 0.0 {
            boundary = Some((at, x));
        }
        let next = x + cluster.advance;
        if next <= max_width || cluster.class == Class::Space {
            (x, at) = (next, at + 1);
        } else if let Some((end, advance)) = boundary.take() {
            let hanging = match clusters.get(end - 1) {
                Some(before) if before.class == Class::Space => 0.0 + before.advance,
                _ => 0.0,
            };
            lines.push(Line {
                clusters: start..end,
                advance,
                hanging,
            });
            (start, at, x) = (end, end, 0.0);
        } else {
            (x, at) = (next, at + 1);
        }
    }
    lines.push(Line {
        clusters: start..clusters.len(),
        advance: x,
        hanging: 0.0,
    });
    lines
}
