//! Text a user cannot read whole, and texts drawn over each other, measured from the ink of the glyphs.

use zelazo_ir::{NodeKey, Primitive, Role, TextContent, TextOverflow};
use zelazo_layout::Rect;
use zelazo_scene::{Command, DisplayList, Op, Part};
use zelazo_text::{ShapedText, SharedText};

use super::{
    FAINT,
    lint::DesignLint,
    reach::{SLACK, Survey},
};

/// Two texts overlap when they share at least this share of the smaller one's ink, and this much in both directions.
const OVERLAP_SHARE: f32 = 0.1;
const OVERLAP_SIDE: f32 = 3.0;

/// A text as it is drawn, in units of layout.
struct Drawn<'a> {
    index: usize,
    /// Where it is in the display list.
    place: usize,
    key: &'a NodeKey,
    text: &'a str,
    ink: Rect,
    /// What of the ink the clips leave.
    seen: Option<Rect>,
}

fn literal(content: &TextContent) -> &str {
    match content {
        TextContent::Literal(text) | TextContent::Message(text) => text,
        _ => "",
    }
}

fn divided(rect: Rect, scale: f32) -> Rect {
    Rect::new(rect.x / scale, rect.y / scale, rect.width / scale, rect.height / scale)
}

fn shaped_of(command: &Command, text: &SharedText) -> Option<(std::sync::Arc<ShapedText>, Option<Rect>)> {
    let Op::Text {
        rect,
        wrap,
        text: content,
        typography,
        placement,
        raster,
        decoration,
        ..
    } = &command.op
    else {
        return None;
    };
    let room = (rect.width, rect.height, *wrap);
    Some(text.with(|engine| {
        let shaped = engine.shape_placed(content, typography, room, *placement);
        let ink = engine.ink(content, typography, room, (*placement, *decoration, *raster));
        let ink =
            ink.map(|[left, top, right, bottom]| Rect::new(rect.x + left, rect.y + top, right - left, bottom - top));
        (shaped, ink)
    }))
}

/// Whether the node or one it is in says the whole of `text` in its tooltip.
fn told_whole(survey: &Survey<'_>, index: usize, text: &str) -> bool {
    survey.upwards(index).any(|at| {
        survey
            .nodes
            .get(at)
            .and_then(|node| node.description.as_deref())
            .is_some_and(|said| literal(said).contains(text))
    })
}

fn in_table(survey: &Survey<'_>, index: usize) -> bool {
    survey.upwards(index).any(|at| {
        survey
            .nodes
            .get(at)
            .is_some_and(|node| matches!(node.role, Role::Row | Role::Cell | Role::ColumnHeader))
    })
}

fn own_box_cut(command: &Command, ink: Rect, scale: f32) -> (f32, f32) {
    match &command.op {
        Op::Text { rect, placement, .. } if placement.overflow == TextOverflow::Clip => {
            let own = divided(*rect, scale);
            let past = |by: f32| if by > SLACK { by } else { 0.0 };
            (
                past(own.x - ink.x) + past(ink.right() - own.right()),
                past(own.y - ink.y) + past(ink.bottom() - own.bottom()),
            )
        }
        _ => (0.0, 0.0),
    }
}

pub(super) fn lints(survey: &Survey<'_>, list: &DisplayList, text: &SharedText, scale: f32) -> Vec<DesignLint> {
    let by_key: std::collections::HashMap<&NodeKey, usize> = survey
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (&node.key, index))
        .collect();
    let mut found = Vec::new();
    let mut drawn = Vec::new();
    for (place, command) in list.commands.iter().enumerate() {
        let (
            Op::Text {
                text: content,
                color,
                placement,
                ..
            },
            Part::Content,
        ) = (&command.op, command.part)
        else {
            continue;
        };
        let Some(&index) = by_key.get(&command.key) else {
            continue;
        };
        if color.a < FAINT
            || survey.is_moved(index)
            || !matches!(survey.nodes.get(index).map(|node| &node.kind), Some(Primitive::Text(_)))
        {
            continue;
        }
        let Some((shaped, Some(ink))) = shaped_of(command, text) else {
            continue;
        };
        let ink = divided(ink, scale);
        found.extend(cut(survey, command, (index, content, ink, scale)));
        found.extend(shortened(survey, command, (index, content, &shaped)));
        if !placement.overflow.wraps() {
            found.extend(lines_left_out(command, content));
        }
        let seen = command
            .clip
            .map_or(Some(ink), |clip| ink.intersect(divided(clip, scale)));
        drawn.push(Drawn {
            index,
            place,
            key: &command.key,
            text: content,
            ink,
            seen: seen.and_then(|seen| seen.intersect(survey.window)),
        });
    }
    found.extend(overlapping(survey, list, drawn, scale));
    found
}

fn cut(
    survey: &Survey<'_>,
    command: &Command,
    (index, content, ink, scale): (usize, &str, Rect, f32),
) -> Option<DesignLint> {
    let lost = survey.lost(index, ink);
    let (across, down) = own_box_cut(command, ink, scale);
    let by_itself = across.max(down) > lost.across().max(lost.down());
    let (across, down) = (across.max(lost.across()), down.max(lost.down()));
    if lost.folded || across.max(down) <= SLACK {
        return None;
    }
    Some(DesignLint::CutText {
        key: command.key.to_string(),
        text: excerpt(content),
        size: (ink.width, ink.height),
        across: across.min(ink.width),
        down: down.min(ink.height),
        by: if by_itself {
            Some(command.key.to_string())
        } else {
            lost.by.map(|key| key.to_string())
        },
        in_table: in_table(survey, index),
    })
}

fn shortened(
    survey: &Survey<'_>,
    command: &Command,
    (index, content, shaped): (usize, &str, &ShapedText),
) -> Option<DesignLint> {
    let hidden = shaped.hidden.start as usize..shaped.hidden.end as usize;
    let left_out = content.get(hidden)?.trim().chars().count();
    if left_out == 0 || told_whole(survey, index, content) {
        return None;
    }
    let whole = content.chars().count();
    Some(DesignLint::ShortenedText {
        key: command.key.to_string(),
        text: excerpt(content),
        shown: whole.saturating_sub(left_out),
        whole,
        in_table: in_table(survey, index),
    })
}

/// A text on one line shows its first line only, and an ellipsis tells nothing of the others.
fn lines_left_out(command: &Command, content: &str) -> Option<DesignLint> {
    let more = content
        .trim_end()
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .count();
    let clips = matches!(&command.op, Op::Text { placement, .. } if matches!(placement.overflow, TextOverflow::Clip | TextOverflow::Visible));
    (clips && more > 0).then(|| DesignLint::LinesLeftOut {
        key: command.key.to_string(),
        text: excerpt(content),
        lines: more,
    })
}

/// Pairs of texts whose ink meets with nothing opaque painted between them.
fn overlapping(survey: &Survey<'_>, list: &DisplayList, mut drawn: Vec<Drawn<'_>>, scale: f32) -> Vec<DesignLint> {
    drawn.retain(|text| text.seen.is_some());
    drawn.sort_by(|a, b| a.ink.y.total_cmp(&b.ink.y));
    let mut found = Vec::new();
    for (at, upper) in drawn.iter().enumerate() {
        for lower in drawn
            .iter()
            .skip(at + 1)
            .take_while(|lower| lower.ink.y < upper.ink.bottom())
        {
            let (Some(a), Some(b)) = (upper.seen, lower.seen) else {
                continue;
            };
            let Some(shared) = a.intersect(b) else { continue };
            let smaller = (a.width * a.height).min(b.width * b.height);
            // The same words twice, a little apart, are a shadow or an outline.
            if shared.width < OVERLAP_SIDE
                || shared.height < OVERLAP_SIDE
                || shared.width * shared.height < smaller * OVERLAP_SHARE
                || upper.text == lower.text
                || painted_between(list, (upper.place, lower.place), shared, scale)
                || floats_apart(survey, upper.index, lower.index)
            {
                continue;
            }
            let (under, over) = if upper.place < lower.place {
                (upper, lower)
            } else {
                (lower, upper)
            };
            found.push(DesignLint::OverlappingText {
                key: over.key.to_string(),
                text: excerpt(over.text),
                under: under.key.to_string(),
                under_text: excerpt(under.text),
                shared: (shared.width, shared.height),
            });
        }
    }
    found
}

/// A popup that moves with the pointer lies over whatever it comes to.
fn floats_apart(survey: &Survey<'_>, one: usize, other: usize) -> bool {
    let layer = |index: usize| survey.layout.at(index).map(|node| (node.layer, node.lift));
    layer(one) != layer(other) || survey.movable_around(one) != survey.movable_around(other)
}

fn painted_between(list: &DisplayList, (one, other): (usize, usize), shared: Rect, scale: f32) -> bool {
    let between = list
        .commands
        .get(one.min(other) + 1..one.max(other))
        .unwrap_or_default();
    between.iter().any(|command| {
        let opaque = match &command.op {
            Op::Fill { color, .. } => color.a == u8::MAX,
            Op::Image { .. } | Op::Video { .. } | Op::Canvas { .. } | Op::Gradient { .. } | Op::Backdrop { .. } => true,
            _ => false,
        };
        let covers = command
            .clip
            .map_or(Some(command.op.rect()), |clip| command.op.rect().intersect(clip));
        opaque
            && covers
                .map(|rect| divided(rect, scale))
                .and_then(|rect| rect.intersect(shared))
                .is_some_and(|part| part.width >= shared.width - SLACK && part.height >= shared.height - SLACK)
    })
}

const EXCERPT: usize = 40;

/// The start of a text, enough to tell which it is.
pub(super) fn excerpt(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    match line.char_indices().nth(EXCERPT) {
        Some((end, _)) => format!("{}...", line.get(..end).unwrap_or(line)),
        None => line.to_owned(),
    }
}
