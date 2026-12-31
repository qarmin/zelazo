//! Text a user cannot read whole, and texts drawn over each other, measured from the ink of the glyphs.

use zelazo_ir::{NodeKey, Primitive, Role, TextContent, TextOverflow};
use zelazo_layout::{Rect, ScrollBarLook};
use zelazo_scene::{Command, DisplayList, Op, Part};
use zelazo_text::{ShapedText, SharedText};

use super::{
    FAINT, covered,
    lint::DesignLint,
    reach::{SLACK, Survey},
    under_bar,
};

/// Two texts overlap when they share at least this share of the smaller one's ink, and this much in both directions.
const OVERLAP_SHARE: f32 = 0.1;
const OVERLAP_SIDE: f32 = 3.0;

/// A longer run without a space is an address or an identifier, which has to break somewhere.
const LONG_WORD: usize = 24;
/// Hebrew: the alphabets written with spaces and whole words to a line, Latin, Greek, Cyrillic, come before it.
const FIRST_OTHER_SCRIPT: char = '\u{590}';

/// A text as it is drawn, in units of layout.
pub(super) struct Drawn<'a> {
    pub(super) index: usize,
    /// Where it is in the display list.
    place: usize,
    key: &'a NodeKey,
    pub(super) text: &'a str,
    pub(super) ink: Rect,
    /// What of the ink the clips leave.
    pub(super) seen: Option<Rect>,
}

pub(super) fn literal(content: &TextContent) -> &str {
    match content {
        TextContent::Literal(text) | TextContent::Message(text) => text,
        _ => "",
    }
}

pub(super) fn divided(rect: Rect, scale: f32) -> Rect {
    Rect::new(rect.x / scale, rect.y / scale, rect.width / scale, rect.height / scale)
}

pub(super) fn shaped_of(command: &Command, text: &SharedText) -> Option<(std::sync::Arc<ShapedText>, Option<Rect>)> {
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

/// The findings with the index of the node each is about.
pub(super) fn lints(
    survey: &Survey<'_>,
    list: &DisplayList,
    text: &SharedText,
    (scale, bars): (f32, ScrollBarLook),
) -> Vec<(usize, DesignLint)> {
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
        let mut tell = |lint: Option<DesignLint>| found.extend(lint.map(|lint| (index, lint)));
        tell(cut(survey, command, (index, content, ink, scale)));
        tell(shortened(survey, command, (index, content, &shaped)));
        let room = divided(command.op.rect(), scale).width;
        tell(broken_word(content, &shaped).map(|word| DesignLint::BrokenWord {
            key: command.key.to_string(),
            word: word.to_owned(),
            room,
        }));
        if placement.overflow.is_one_line() {
            tell(lines_left_out(command, content));
        }
        let own = (placement.overflow == TextOverflow::Clip).then(|| command.op.rect());
        let seen =
            (command.clip.into_iter().chain(own)).try_fold(ink, |seen, clip| seen.intersect(divided(clip, scale)));
        drawn.push(Drawn {
            index,
            place,
            key: &command.key,
            text: content,
            ink,
            seen: seen.and_then(|seen| seen.intersect(survey.window)),
        });
    }
    let index_of = |key: &NodeKey| by_key.get(key).copied();
    found.extend(covered::lints(survey, list, &drawn, index_of, scale));
    found.extend(under_bar::lints(survey, &drawn, bars));
    found.extend(overlapping(survey, list, drawn, scale));
    found.extend(never_drawn(survey, list));
    found
}

/// The texts wholly out of reach: what no clip leaves anything of is not in the display list.
fn never_drawn(survey: &Survey<'_>, list: &DisplayList) -> Vec<(usize, DesignLint)> {
    let drawn: std::collections::HashSet<&NodeKey> = list.commands.iter().map(|command| &command.key).collect();
    let nodes = survey.nodes.iter().zip(survey.layout.nodes()).enumerate();
    nodes
        .filter_map(|(index, (node, placed))| {
            let Primitive::Text(content) = &node.kind else {
                return None;
            };
            if !placed.visible
                || content.is_blank()
                || placed.rect.is_empty()
                || drawn.contains(&node.key)
                || survey.is_moved(index)
                || survey.is_faded(index)
            {
                return None;
            }
            let lost = survey.lost(index, placed.rect);
            if lost.folded || lost.share_left(placed.rect) > 0.0 {
                return None;
            }
            let lint = DesignLint::CutText {
                key: node.key.to_string(),
                text: excerpt(literal(content)),
                size: (placed.rect.width, placed.rect.height),
                across: lost.across().min(placed.rect.width),
                down: lost.down().min(placed.rect.height),
                by: lost.by.map(|key| key.to_string()),
                in_table: in_table(survey, index),
            };
            Some((index, lint))
        })
        .collect()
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
    let (shown, in_table) = (whole.saturating_sub(left_out), in_table(survey, index));
    // The list or tree around has the hint for all its texts and knows nothing of this one squeezed to nothing.
    if (shown > 0 || in_table) && survey.has_hint_of_shortened(index) {
        return None;
    }
    Some(DesignLint::ShortenedText {
        key: command.key.to_string(),
        text: excerpt(content),
        shown,
        whole,
        in_table,
    })
}

/// The first word a line ends inside of, letters of an alphabet on both sides of the break.
fn broken_word<'a>(content: &'a str, shaped: &ShapedText) -> Option<&'a str> {
    // Scripts further on break between any letters, or are joined.
    let of_word = |letter: char| letter.is_alphabetic() && letter < FIRST_OTHER_SCRIPT;
    let mut ends = shaped.lines.iter().map(|line| line.text.end);
    ends.next_back();
    ends.find_map(|end| {
        let (before, after) = (content.get(..end)?, content.get(end..)?);
        if !before.ends_with(of_word) || !after.starts_with(of_word) {
            return None;
        }
        let start = before.rfind(char::is_whitespace).map_or(0, |at| at + 1);
        let stop = after.find(char::is_whitespace).map_or(content.len(), |at| end + at);
        content
            .get(start..stop)
            .filter(|word| word.chars().count() <= LONG_WORD)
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
fn overlapping(
    survey: &Survey<'_>,
    list: &DisplayList,
    mut drawn: Vec<Drawn<'_>>,
    scale: f32,
) -> Vec<(usize, DesignLint)> {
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
            let lint = DesignLint::OverlappingText {
                key: over.key.to_string(),
                text: excerpt(over.text),
                under: under.key.to_string(),
                under_text: excerpt(under.text),
                shared: (shared.width, shared.height),
            };
            found.push((over.index, lint));
        }
    }
    found
}

/// A popup that moves with the pointer lies over whatever it comes to.
pub(super) fn floats_apart(survey: &Survey<'_>, one: usize, other: usize) -> bool {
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
