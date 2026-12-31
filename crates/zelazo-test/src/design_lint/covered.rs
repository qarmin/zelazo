//! Text hidden by something opaque drawn after it: a box beside it that is too wide, a bar over the end of a list.

use zelazo_ir::{Layer, NodeKey, Primitive};
use zelazo_layout::{Axis, NodeLayout, Rect};
use zelazo_scene::{Command, DisplayList, Op, Part};

use super::{
    lint::DesignLint,
    reach::{SLACK, Survey, along, length_of, start_of},
    text::{Drawn, divided, excerpt, floats_apart, literal},
};

/// Less of a text than this, as a share of its letters or in either direction, is a badge on a corner.
pub(super) const HIDDEN_SHARE: f32 = 0.1;
pub(super) const HIDDEN_SIDE: f32 = 3.0;
/// A text with more of it hidden is as good as not there, which a page laid over another does on purpose.
const WHOLE_SHARE: f32 = 0.95;
/// Of a text out of sight only the box is known, which may be wider than its letters: the cover has to take this much.
const BOX_SHARE: f32 = 0.5;

const AXES: [Axis; 2] = [Axis::Horizontal, Axis::Vertical];

struct Cover<'a> {
    index: usize,
    key: &'a NodeKey,
    rect: Rect,
}

/// A text hidden by a cover, and the box that cannot scroll it out from under it.
struct Hidden {
    share: f32,
    scrolls: Option<usize>,
}

const fn is_opaque(op: &Op) -> bool {
    match op {
        Op::Fill { color, .. } => color.a == u8::MAX,
        Op::Video { tint, .. } => tint.a == u8::MAX,
        _ => false,
    }
}

fn cover(command: &Command, index: usize, scale: f32) -> Option<Cover<'_>> {
    if !matches!(command.part, Part::Fill | Part::Content) || !is_opaque(&command.op) {
        return None;
    }
    let rect = command.op.rect();
    let rect = command.clip.map_or(Some(rect), |clip| rect.intersect(clip))?;
    Some(Cover {
        index,
        key: &command.key,
        rect: divided(rect, scale),
    })
}

/// The texts of the frame that something else hides, one finding for each cover with the number of the others.
pub(super) fn lints(
    survey: &Survey<'_>,
    list: &DisplayList,
    drawn: &[Drawn<'_>],
    index_of: impl Fn(&NodeKey) -> Option<usize>,
    scale: f32,
) -> Vec<(usize, DesignLint)> {
    let mut covers: Vec<Cover<'_>> = (list.commands.iter())
        .filter_map(|command| cover(command, index_of(&command.key)?, scale))
        .filter(|cover| !survey.is_moved(cover.index))
        .collect();
    // An open popup is drawn last wherever it stands in the tree.
    covers.sort_by_key(|cover| cover.index);
    let mut found: Vec<(usize, DesignLint)> = Vec::new();
    let mut tell = |index: usize, text: &str, cover: &Cover<'_>, hidden: Hidden| {
        let by_same = |(_, lint): &&mut (usize, DesignLint)| matches!(lint, DesignLint::CoveredText { by, .. } if by.as_str() == cover.key.as_str());
        let whole = hidden.share >= WHOLE_SHARE && hidden.scrolls.is_none();
        let key = |index: usize| {
            survey
                .nodes
                .get(index)
                .map_or_else(String::new, |node| node.key.to_string())
        };
        let mut lint = DesignLint::CoveredText {
            key: key(index),
            text: excerpt(text),
            by: cover.key.to_string(),
            hidden: hidden.share,
            whole,
            scrolls: hidden.scrolls.map(key),
            more: 0,
        };
        let Some((of, told)) = found.iter_mut().find(by_same) else {
            found.push((index, lint));
            return;
        };
        if let (
            DesignLint::CoveredText {
                more,
                whole: told_whole,
                ..
            },
            DesignLint::CoveredText { more: before, .. },
        ) = (&mut *told, &mut lint)
        {
            *more += 1;
            // A text in part under the cover says that it is not meant.
            if *told_whole && !whole {
                *before = *more;
                (*of, *told) = (index, lint);
            }
        }
    };
    let mut measured = vec![false; survey.nodes.len()];
    for text in drawn {
        if let Some(measured) = measured.get_mut(text.index) {
            *measured = true;
        }
        let over = covers.iter().rev().take_while(|cover| cover.index > text.index);
        let hidden = over
            .filter(|cover| !lies_apart(survey, text.index, cover.index))
            .find_map(|cover| Some((cover, hidden(survey, text, cover)?)));
        if let Some((cover, hidden)) = hidden {
            tell(text.index, text.text, cover, hidden);
        }
    }
    for (index, (node, placed)) in survey.nodes.iter().zip(survey.layout.nodes()).enumerate() {
        let Primitive::Text(content) = &node.kind else { continue };
        if measured.get(index) != Some(&false)
            || !placed.visible
            || placed.rect.is_empty()
            || survey.is_moved(index)
            || survey.is_faded(index)
        {
            continue;
        }
        let kept = (covers.iter().rev())
            .take_while(|cover| cover.index > index)
            .filter(|cover| !lies_apart(survey, index, cover.index))
            .find_map(|cover| {
                let scroller = scroller_past(survey, index, cover)?;
                kept_under(survey, scroller, placed.rect, cover).then_some((cover, scroller))
            });
        if let Some((cover, scroller)) = kept {
            let hidden = Hidden {
                share: 1.0,
                scrolls: Some(scroller),
            };
            tell(index, literal(content), cover, hidden);
        }
    }
    found
}

fn hidden(survey: &Survey<'_>, text: &Drawn<'_>, cover: &Cover<'_>) -> Option<Hidden> {
    if let Some(scroller) = scroller_past(survey, text.index, cover) {
        return kept_under(survey, scroller, text.ink, cover).then_some(Hidden {
            share: 1.0,
            scrolls: Some(scroller),
        });
    }
    let seen = text.seen?;
    let under = seen.intersect(cover.rect)?;
    let share = (under.width * under.height) / (seen.width * seen.height);
    let is_hidden = under.width >= HIDDEN_SIDE && under.height >= HIDDEN_SIDE && share >= HIDDEN_SHARE;
    (is_hidden && !scrolls_past(survey, text, cover)).then_some(Hidden { share, scrolls: None })
}

/// Whether the cover is in another popup or dialog than the text: one opened over another hides what it is over.
fn lies_apart(survey: &Survey<'_>, text: usize, cover: usize) -> bool {
    let popup = |index: usize| {
        let mut around = survey.upwards(index);
        around.find(|&at| survey.nodes.get(at).is_some_and(|node| node.layer != Layer::Base))
    };
    floats_apart(survey, text, cover) || popup(text) != popup(cover)
}

fn scrolls(holder: &NodeLayout, axis: Axis) -> bool {
    along(axis, holder.scroll_range()) >= f64::from(HIDDEN_SIDE)
}

/// The innermost box that scrolls the node but not the cover.
fn scroller_past(survey: &Survey<'_>, index: usize, cover: &Cover<'_>) -> Option<usize> {
    let around_cover: Vec<usize> = survey.upwards(cover.index).collect();
    let mut between = (survey.upwards(index).skip(1)).take_while(|at| !around_cover.contains(at));
    between.find(|&at| (survey.layout.at(at)).is_some_and(|holder| AXES.into_iter().any(|axis| scrolls(holder, axis))))
}

/// Whether the cover may be a gutter or a column that the view keeps at an edge of a box while the rest of it scrolls,
/// so that the text comes out from under it: only its place tells it from what scrolls along.
fn scrolls_past(survey: &Survey<'_>, text: &Drawn<'_>, cover: &Cover<'_>) -> bool {
    let end = |rect: Rect, axis: Axis| start_of(rect, axis) + length_of(rect, axis);
    survey.upwards(cover.index).skip(1).any(|at| {
        (survey.layout.at(at)).is_some_and(|holder| {
            AXES.into_iter().any(|axis| {
                let is_scrolled = along(axis, holder.scroll) > 0.0;
                scrolls(holder, axis)
                    && (is_scrolled || (end(holder.rect, axis) - end(cover.rect, axis)).abs() <= SLACK)
                    && comes_free(holder, text.ink, cover.rect, axis)
            })
        })
    })
}

/// Whether no scrolling of the box takes `rect` in it out from under the cover.
fn kept_under(survey: &Survey<'_>, scroller: usize, rect: Rect, cover: &Cover<'_>) -> bool {
    let Some(holder) = survey.layout.at(scroller) else {
        return false;
    };
    let Some(cover) = (holder.visible_rect()).and_then(|seen| cover.rect.intersect(seen)) else {
        return false;
    };
    AXES.into_iter().all(|axis| {
        if scrolls(holder, axis) {
            return !comes_free(holder, rect, cover, axis);
        }
        let (from, to) = shared(rect, cover, axis);
        to - from >= length_of(rect, axis) * BOX_SHARE
    })
}

fn shared(one: Rect, other: Rect, axis: Axis) -> (f32, f32) {
    let (a, b) = (start_of(one, axis), start_of(other, axis));
    (a.max(b), (a + length_of(one, axis)).min(b + length_of(other, axis)))
}

/// Whether some offset of the holder shows all of `rect` it has room for before or after the cover.
fn comes_free(holder: &NodeLayout, rect: Rect, cover: Rect, axis: Axis) -> bool {
    let offset = along(axis, holder.scroll);
    let start = f64::from(start_of(rect, axis));
    let (first, last) = (start - (along(axis, holder.scroll_range()) - offset), start + offset);
    let from = start_of(holder.rect, axis);
    let to = from + length_of(holder.rect, axis);
    let (cover_from, cover_to) = (start_of(cover, axis), start_of(cover, axis) + length_of(cover, axis));
    [(from, cover_from), (cover_to, to)].into_iter().any(|(from, to)| {
        let length = (length_of(rect, axis) - HIDDEN_SIDE).max(0.0).min(to - from);
        to - from >= HIDDEN_SIDE && first <= f64::from(to - length) && last >= f64::from(from)
    })
}
