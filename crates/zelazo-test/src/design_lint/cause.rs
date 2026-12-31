//! The box to blame for what is seen elsewhere: the one that does not grow around a squeezed scroll box, and the one
//! that reaches past the window with many texts in it.

use std::collections::{BTreeMap, HashSet};

use zelazo_ir::{Dimension, Display, FlexDirection, Layer, Overflow, Position};
use zelazo_layout::NodeLayout;

use super::{
    lint::DesignLint,
    reach::{SLACK, Survey},
};

/// Less room left empty, or less out of sight, is a margin.
const WORTH_TELLING: f32 = 24.0;
/// So many kinds of findings in one box that is cut are the fault of the box.
const KINDS_OF_A_BOX: usize = 3;

/// A box that scrolls down though a column around it has room left. One whose height is said anywhere on the way
/// (a size, a `max_size`) is short on purpose.
pub(super) fn squeezed_scroll(survey: &Survey<'_>, index: usize, placed: &NodeLayout) -> Option<DesignLint> {
    let hidden = placed.scroll_range().height as f32;
    if hidden < WORTH_TELLING {
        return None;
    }
    for at in survey.upwards(index) {
        let node = survey.nodes.get(at)?;
        let layout = &node.layout;
        let free_height = layout.size.height == Dimension::Auto && layout.max_size.height == Dimension::Auto;
        if !free_height || node.layer != Layer::Base || layout.position == Position::Absolute {
            return None;
        }
        let parent = survey.parent(at)?;
        let holder = survey.nodes.get(parent)?;
        if holder.layout.display != Display::Flex
            || matches!(holder.layout.overflow_y, Overflow::Scroll | Overflow::ScrollHidden)
        {
            return None;
        }
        let stacks = matches!(
            holder.layout.direction,
            FlexDirection::Column | FlexDirection::ColumnReverse
        );
        let empty = if stacks { empty_below(survey, parent)? } else { 0.0 };
        if empty >= WORTH_TELLING && layout.grow <= 0.0 {
            return Some(DesignLint::SqueezedScroll {
                key: placed.key.to_string(),
                room: placed.rect.height,
                content: placed.rect.height + hidden,
                inside: holder.key.to_string(),
                empty,
                still: node.key.to_string(),
            });
        }
    }
    None
}

/// The height a column has left beside its children.
fn empty_below(survey: &Survey<'_>, column: usize) -> Option<f32> {
    let (node, placed) = (survey.nodes.get(column)?, survey.layout.at(column)?);
    let (top, bottom) = node
        .children
        .iter()
        .filter(|child| child.layout.position != Position::Absolute)
        .filter_map(|child| survey.layout.get(&child.key))
        .fold((f32::MAX, f32::MIN), |(top, bottom), child| {
            (top.min(child.rect.y), bottom.max(child.rect.bottom()))
        });
    let padding = node.layout.padding;
    Some(placed.rect.height - padding.top - padding.bottom - (bottom - top))
}

/// The findings of `rest`, those that are cut off with one box around them told as one.
pub(super) fn cut_together(survey: &Survey<'_>, rest: Vec<(usize, DesignLint)>) -> Vec<DesignLint> {
    let boxes: Vec<Option<usize>> = rest.iter().map(|(index, lint)| cut_box(survey, *index, lint)).collect();
    let mut kinds: BTreeMap<usize, HashSet<_>> = BTreeMap::new();
    for (holder, (_, lint)) in boxes.iter().zip(&rest) {
        if let Some(holder) = holder {
            kinds.entry(*holder).or_default().insert(lint.shape());
        }
    }
    kinds.retain(|_, kinds| kinds.len() >= KINDS_OF_A_BOX);
    let mut told: BTreeMap<usize, usize> = BTreeMap::new();
    let mut found: Vec<DesignLint> = Vec::new();
    for (holder, (_, lint)) in boxes.into_iter().zip(rest) {
        let Some(holder) = holder.filter(|holder| kinds.contains_key(holder)) else {
            found.push(lint);
            continue;
        };
        if let Some(place) = told.get(&holder) {
            if let Some(DesignLint::CutBox { cut, .. }) = found.get_mut(*place) {
                *cut += 1;
            }
            continue;
        }
        let Some(placed) = survey.layout.at(holder) else {
            continue;
        };
        let lost = survey.lost(holder, placed.rect);
        told.insert(holder, found.len());
        found.push(DesignLint::CutBox {
            key: placed.key.to_string(),
            lost: lost.across().max(lost.down()),
            by: lost.by.map(|key| key.to_string()),
            cut: 1,
            first: lint.key().to_owned(),
        });
    }
    found
}

/// The outermost box around the node that the same thing cuts.
fn cut_box(survey: &Survey<'_>, index: usize, lint: &DesignLint) -> Option<usize> {
    let (DesignLint::CutText { by, .. } | DesignLint::OutOfReach { by, .. }) = lint else {
        return None;
    };
    survey
        .upwards(index)
        .skip(1)
        .take_while(|&at| {
            survey
                .nodes
                .get(at)
                .is_some_and(|node| Some(node.key.as_str()) != by.as_deref())
        })
        .filter(|&at| {
            survey.layout.at(at).is_some_and(|placed| {
                let lost = survey.lost(at, placed.rect);
                lost.across().max(lost.down()) > SLACK
                    && lost.by.as_ref().map(zelazo_ir::NodeKey::as_str) == by.as_deref()
            })
        })
        .last()
}
