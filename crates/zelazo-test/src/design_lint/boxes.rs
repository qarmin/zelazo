//! Controls that cannot be used, and boxes that do not scroll as they should or hold far more than they show.

use zelazo_ir::{Dimension, Display, EventKind, FlexDirection, Layer, NodeKey, Overflow, Role};
use zelazo_layout::{Axis, Layout, NodeLayout, Point, Rect};

use super::{
    cause::{cut_together, squeezed_scroll},
    lint::DesignLint,
    reach::{SLACK, Survey, along},
};

/// A control with less of it in reach is told of.
const USABLE_SHARE: f32 = 0.5;
/// A list with this many children of which so few are in sight builds rows for nothing.
const MANY_CHILDREN: usize = 300;
const SEEN_ONE_IN: usize = 10;
/// Where in a control a press is tried, in shares of its box.
const TRIED: [f32; 3] = [0.15, 0.5, 0.85];

/// The scroll boxes without a limit, and what is out of sight only because they push it there.
#[derive(Default)]
struct Unbounded {
    boxes: Vec<usize>,
    /// What cuts them, `None` for the window, with where the box is in the findings.
    cut_by: Vec<(Option<String>, usize)>,
}

impl Unbounded {
    fn holds(&self, survey: &Survey<'_>, index: usize) -> bool {
        survey.upwards(index).any(|at| self.boxes.contains(&at))
    }

    /// The finding that explains why the node is cut off by `by`.
    fn explains(&self, survey: &Survey<'_>, index: usize, by: Option<&str>) -> Option<usize> {
        let same = |(cutter, _): &&(Option<String>, usize)| cutter.as_deref() == by;
        let told = self.cut_by.iter().find(same).or_else(|| {
            let held = self.holds(survey, index);
            self.cut_by.first().filter(|_| held)
        });
        told.map(|(_, place)| *place)
    }
}

/// The findings about boxes, and those of `texts` that they do not explain.
pub(super) fn lints(survey: &Survey<'_>, texts: Vec<(usize, DesignLint)>) -> Vec<DesignLint> {
    let mut found = Vec::new();
    let mut unbounded = Unbounded::default();
    for (index, placed) in survey.layout.nodes().iter().enumerate() {
        if !placed.visible || survey.is_moved(index) {
            continue;
        }
        for axis in [Axis::Horizontal, Axis::Vertical] {
            if let Some(lint) = unbounded_scroll(survey, index, placed, axis) {
                unbounded.boxes.push(index);
                if let DesignLint::UnboundedScroll { by, .. } = &lint {
                    unbounded.cut_by.push((by.clone(), found.len()));
                }
                found.push(lint);
            }
            found.extend(nested_scroll(survey, index, axis));
        }
        found.extend(squeezed_scroll(survey, index, placed));
        found.extend(larger_than_window(survey, index, placed));
        // A list in a box without a limit builds all of its rows because of that.
        if !unbounded.holds(survey, index) {
            found.extend(unseen_children(survey, index, placed));
        }
    }
    let controls = survey
        .layout
        .nodes()
        .iter()
        .enumerate()
        .filter(|(index, placed)| placed.visible && !survey.is_moved(*index))
        .filter_map(|(index, placed)| {
            let lint = if is_control(survey, index) {
                control(survey, index, placed)
            } else {
                shown_as_nothing(survey, index, placed)
            };
            Some((index, lint?))
        });
    let mut rest = Vec::new();
    for (index, lint) in texts.into_iter().chain(controls) {
        let because = match &lint {
            DesignLint::CutText { by, .. } | DesignLint::OutOfReach { by, .. } => {
                unbounded.explains(survey, index, by.as_deref())
            }
            _ => None,
        };
        match because.and_then(|place| found.get_mut(place)) {
            Some(DesignLint::UnboundedScroll { pushed_out, .. }) => {
                *pushed_out += usize::from(!unbounded.holds(survey, index));
            }
            _ => rest.push((index, lint)),
        }
    }
    let covered: Vec<String> = (rest.iter())
        .filter(|(_, lint)| matches!(lint, DesignLint::CoveredControl { .. }))
        .map(|(_, lint)| lint.key().to_owned())
        .collect();
    let label_of_covered = |index: usize| {
        let mut around = survey.upwards(index).filter_map(|at| survey.nodes.get(at));
        around.any(|node| covered.iter().any(|key| key == node.key.as_str()))
    };
    rest.retain(|(index, lint)| !matches!(lint, DesignLint::CoveredText { .. }) || !label_of_covered(*index));
    found.extend(cut_together(survey, rest));
    found
}

/// The boxes between the one that cuts and the scroll box at `index` that have to be as long as their content, since
/// their parents stack them along `axis` and they ask for no other least size.
fn grown_around(survey: &Survey<'_>, index: usize, by: Option<&NodeKey>, axis: Axis) -> Vec<String> {
    let mut grown: Vec<String> = Vec::new();
    for at in survey.upwards(index).skip(1) {
        let Some((node, holder)) = survey
            .nodes
            .get(at)
            .zip(survey.parent(at).and_then(|at| survey.nodes.get(at)))
        else {
            break;
        };
        if Some(&node.key) == by {
            break;
        }
        let layout = &node.layout;
        let down = matches!(
            holder.layout.direction,
            FlexDirection::Column | FlexDirection::ColumnReverse
        );
        let overflow = match axis {
            Axis::Horizontal => layout.overflow_x,
            Axis::Vertical => layout.overflow_y,
        };
        if holder.layout.display == Display::Flex
            && down == (axis == Axis::Vertical)
            && overflow == Overflow::Visible
            && along(axis, layout.size) == Dimension::Auto
            && along(axis, layout.min_size) == Dimension::Auto
        {
            grown.push(node.key.to_string());
        }
    }
    grown.reverse();
    grown
}

/// A node a press does something on.
fn is_control(survey: &Survey<'_>, index: usize) -> bool {
    survey.nodes.get(index).is_some_and(|node| {
        [EventKind::Press, EventKind::PointerDown, EventKind::Change]
            .iter()
            .any(|kind| node.listens.contains(*kind))
    })
}

fn no_size(survey: &Survey<'_>, index: usize, placed: &NodeLayout) -> Option<DesignLint> {
    let (width, height) = (placed.rect.width, placed.rect.height);
    (width < SLACK || height < SLACK).then(|| DesignLint::NoSize {
        key: placed.key.to_string(),
        role: survey.nodes.get(index).map_or(Role::Group, |node| node.role),
        control: is_control(survey, index),
        width,
        height,
    })
}

/// What says something only by being seen; a picture without a size is a diagnostic (`Code::ZeroSizedMedia`).
fn shown_as_nothing(survey: &Survey<'_>, index: usize, placed: &NodeLayout) -> Option<DesignLint> {
    let role = survey.nodes.get(index)?.role;
    if !matches!(role, Role::ProgressBar | Role::Separator) {
        return None;
    }
    no_size(survey, index, placed).filter(|_| !survey.lost(index, placed.rect).folded)
}

fn control(survey: &Survey<'_>, index: usize, placed: &NodeLayout) -> Option<DesignLint> {
    let (key, rect) = (placed.key.to_string(), placed.rect);
    let lost = survey.lost(index, rect);
    if lost.folded {
        return None;
    }
    if let Some(lint) = no_size(survey, index, placed) {
        return Some(lint);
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
            range.width.max(range.height) > f64::from(SLACK) && !over.path.idx().starts_with(holder.path.idx())
        })
    });
    // A window in the window can be moved off what it covers, and out from under what covers it.
    let moves_apart = survey.movable_around(index) != survey.movable_around(over.index);
    // A dialog over a dialog: the lower one waits for the answer to the upper one.
    let modal = over.layer == Layer::Modal && over.rect.intersect(survey.window) == Some(survey.window);
    let same_level = (over.layer, over.lift) == (placed.layer, placed.lift);
    (same_level && !modal && !scrolls_from_under && !moves_apart).then(|| over.key.clone())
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

fn unbounded_scroll(survey: &Survey<'_>, index: usize, placed: &NodeLayout, axis: Axis) -> Option<DesignLint> {
    let scrolls = along(axis, placed.scrolls) && along(axis, placed.max_scroll) <= f64::from(SLACK);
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
        grown: grown_around(survey, index, lost.by.as_ref(), axis),
        pushed_out: 0,
        by: lost.by.map(|key| key.to_string()),
    })
}

fn nested_scroll(survey: &Survey<'_>, index: usize, axis: Axis) -> Option<DesignLint> {
    let ranges = |at: usize| {
        survey
            .layout
            .at(at)
            .is_some_and(|node| along(axis, node.scroll_range()) > f64::from(SLACK))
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
