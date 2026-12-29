//! Controls that cannot be used, and boxes that do not scroll as they should or hold far more than they show.

use zelazo_ir::{EventKind, Layer, NodeKey};
use zelazo_layout::{Axis, Layout, NodeLayout, Point, Rect};

use super::{
    lint::DesignLint,
    reach::{SLACK, Survey},
};

/// A control with less of it in reach is told of.
const USABLE_SHARE: f32 = 0.5;
/// A list with this many children of which so few are in sight builds rows for nothing.
const MANY_CHILDREN: usize = 300;
const SEEN_ONE_IN: usize = 10;
/// Where in a control a press is tried, in shares of its box.
const TRIED: [f32; 3] = [0.15, 0.5, 0.85];

pub(super) fn lints(survey: &Survey<'_>) -> Vec<DesignLint> {
    let mut found = Vec::new();
    let mut unbounded = Vec::new();
    for (index, placed) in survey.layout.nodes().iter().enumerate() {
        if !placed.visible || survey.is_moved(index) {
            continue;
        }
        for axis in [Axis::Horizontal, Axis::Vertical] {
            if let Some(lint) = unbounded_scroll(survey, index, placed, axis) {
                unbounded.push(index);
                found.push(lint);
            }
            found.extend(nested_scroll(survey, index, axis));
        }
        found.extend(larger_than_window(survey, index, placed));
        found.extend(unseen_children(survey, index, placed));
    }
    let told = |index: usize| survey.upwards(index).any(|at| unbounded.contains(&at));
    for (index, placed) in survey.layout.nodes().iter().enumerate() {
        if placed.visible && is_control(survey, index) && !survey.is_moved(index) && !told(index) {
            found.extend(control(survey, index, placed));
        }
    }
    found
}

/// A node a press does something on.
fn is_control(survey: &Survey<'_>, index: usize) -> bool {
    survey.nodes.get(index).is_some_and(|node| {
        [EventKind::Press, EventKind::PointerDown, EventKind::Change]
            .iter()
            .any(|kind| node.listens.contains(*kind))
    })
}

fn control(survey: &Survey<'_>, index: usize, placed: &NodeLayout) -> Option<DesignLint> {
    let (key, rect) = (placed.key.to_string(), placed.rect);
    let lost = survey.lost(index, rect);
    if lost.folded {
        return None;
    }
    if rect.width < SLACK || rect.height < SLACK {
        let (width, height) = (rect.width, rect.height);
        return Some(DesignLint::EmptyControl { key, width, height });
    }
    if lost.any() {
        let seen = lost.share_left(rect);
        // What is left of a popup that does not fit is told of once, at the popup.
        let own_layer = survey.nodes.get(index).is_some_and(|node| node.layer != Layer::Base);
        return (seen < USABLE_SHARE && !own_layer).then(|| DesignLint::OutOfReach {
            key,
            seen,
            by: lost.by.map(|key| key.to_string()),
        });
    }
    if survey.is_disabled(index) {
        return None;
    }
    covered(survey, index, placed).map(|by| DesignLint::CoveredControl {
        key,
        by: by.to_string(),
    })
}

/// What a press lands on everywhere in the control, when that is never the control, is in the same layer and does not
/// scroll away from it.
fn covered(survey: &Survey<'_>, index: usize, placed: &NodeLayout) -> Option<NodeKey> {
    let seen = placed.visible_rect().and_then(|seen| seen.intersect(survey.window))?;
    let mut by = None;
    for down in TRIED {
        for across in TRIED {
            let point = Point {
                x: seen.x + seen.width * across,
                y: seen.y + seen.height * down,
            };
            let over = pressed_instead(survey, index, survey.layout, point)?;
            by.get_or_insert(over);
        }
    }
    let over = survey.layout.at(by?)?;
    let scrolls_from_under = survey.upwards(index).any(|at| {
        survey.layout.at(at).is_some_and(|holder| {
            let range = holder.scroll_range();
            range.width.max(range.height) > SLACK && !over.path.idx().starts_with(holder.path.idx())
        })
    });
    // A window in the window can be moved off what it covers, and out from under what covers it.
    let moves_apart = survey.movable_around(index) != survey.movable_around(over.index);
    ((over.layer, over.lift) == (placed.layer, placed.lift) && !scrolls_from_under && !moves_apart)
        .then(|| over.key.clone())
}

/// The node that hears a press at `point`, when it is neither the control, nor in it, nor what the control is in.
fn pressed_instead(survey: &Survey<'_>, index: usize, layout: &Layout, point: Point) -> Option<usize> {
    let control = layout.at(index)?.path.idx();
    let chain = layout.hit_chain(point);
    let hears = |hit: &&&NodeLayout| survey.nodes.get(hit.index).is_some_and(|node| node.hears_pointer());
    let landed = chain.iter().find(hears).or(chain.first())?;
    let path = landed.path.idx();
    (!path.starts_with(control) && !control.starts_with(path)).then_some(landed.index)
}

fn along<T>(axis: Axis, size: zelazo_ir::Size<T>) -> T {
    match axis {
        Axis::Horizontal => size.width,
        Axis::Vertical => size.height,
    }
}

fn unbounded_scroll(survey: &Survey<'_>, index: usize, placed: &NodeLayout, axis: Axis) -> Option<DesignLint> {
    let scrolls = along(axis, placed.scrolls) && along(axis, placed.max_scroll) <= SLACK;
    if !scrolls || survey.nodes.get(index)?.children.is_empty() {
        return None;
    }
    let lost = survey.lost(index, placed.rect);
    let (out, length) = match axis {
        Axis::Horizontal => (lost.right, placed.rect.width),
        Axis::Vertical => (lost.bottom, placed.rect.height),
    };
    // Its own content has to be what is cut, not the room it leaves empty.
    let content_end = survey
        .nodes
        .get(index)?
        .children
        .iter()
        .filter_map(|child| survey.layout.get(&child.key))
        .map(|child| match axis {
            Axis::Horizontal => child.rect.right(),
            Axis::Vertical => child.rect.bottom(),
        })
        .fold(f32::MIN, f32::max);
    let end = match axis {
        Axis::Horizontal => placed.rect.right(),
        Axis::Vertical => placed.rect.bottom(),
    };
    (out > SLACK && content_end > end - out + SLACK && !lost.folded).then(|| DesignLint::UnboundedScroll {
        key: placed.key.to_string(),
        length,
        lost: out,
        by: lost.by.map(|key| key.to_string()),
    })
}

fn nested_scroll(survey: &Survey<'_>, index: usize, axis: Axis) -> Option<DesignLint> {
    let ranges = |at: usize| {
        survey
            .layout
            .at(at)
            .is_some_and(|node| along(axis, node.scroll_range()) > SLACK)
    };
    if !ranges(index) {
        return None;
    }
    let layer = |at: usize| survey.layout.at(at).map(|node| (node.layer, node.lift));
    let holder = survey.upwards(index).skip(1).find(|&at| ranges(at))?;
    (layer(holder) == layer(index)).then(|| DesignLint::NestedScroll {
        key: survey
            .nodes
            .get(index)
            .map_or_else(String::new, |node| node.key.to_string()),
        inside: survey
            .nodes
            .get(holder)
            .map_or_else(String::new, |node| node.key.to_string()),
    })
}

fn larger_than_window(survey: &Survey<'_>, index: usize, placed: &NodeLayout) -> Option<DesignLint> {
    let source = survey.nodes.get(index)?;
    let (rect, window) = (placed.rect, survey.window);
    let too_large = rect.width > window.width + SLACK || rect.height > window.height + SLACK;
    (source.layer != Layer::Base && too_large && !source.children.is_empty()).then(|| DesignLint::LargerThanWindow {
        key: placed.key.to_string(),
        size: (rect.width, rect.height),
        window: (window.width, window.height),
    })
}

fn unseen_children(survey: &Survey<'_>, index: usize, placed: &NodeLayout) -> Option<DesignLint> {
    let children = &survey.nodes.get(index)?.children;
    if children.len() < MANY_CHILDREN {
        return None;
    }
    let sight = |rect: Rect| rect.intersect(survey.window).is_some();
    let in_sight = children
        .iter()
        .filter_map(|child| survey.layout.get(&child.key))
        .filter(|child| child.visible_rect().is_some_and(sight))
        .count();
    (in_sight * SEEN_ONE_IN < children.len()).then(|| DesignLint::UnseenChildren {
        key: placed.key.to_string(),
        children: children.len(),
        in_sight,
    })
}
