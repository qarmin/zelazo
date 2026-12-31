//! Text that stays under a scroll bar: bars are drawn over the content, and scrolling along one does not move a text out
//! from under it.

use zelazo_layout::{Axis, NodeLayout, ScrollBarLook};

use super::{
    covered::{HIDDEN_SHARE, HIDDEN_SIDE},
    lint::DesignLint,
    reach::{Survey, along},
    text::{Drawn, excerpt},
};

const fn across(axis: Axis) -> Axis {
    match axis {
        Axis::Vertical => Axis::Horizontal,
        Axis::Horizontal => Axis::Vertical,
    }
}

pub(super) fn lints(survey: &Survey<'_>, drawn: &[Drawn<'_>], look: ScrollBarLook) -> Vec<(usize, DesignLint)> {
    (drawn.iter())
        .filter_map(|text| Some((text.index, under_bar(survey, text, look)?)))
        .collect()
}

fn under_bar(survey: &Survey<'_>, text: &Drawn<'_>, look: ScrollBarLook) -> Option<DesignLint> {
    let seen = text.seen?;
    let key = |index: usize| survey.nodes.get(index).map(|node| node.key.to_string());
    let layer = survey.layout.at(text.index)?.layer;
    let around = || survey.upwards(text.index);
    for index in around() {
        let scroller = survey.layout.at(index)?;
        if scroller.layer != layer {
            return None;
        }
        for bar in scroller.scroll_bars(look) {
            let Some(shared) = seen.intersect(bar.track) else {
                continue;
            };
            // A long line under the bar beside it comes out when the box is scrolled the other way.
            let comes_out = around()
                .take_while(|at| *at != index)
                .chain([index])
                .filter_map(|at| survey.layout.at(at))
                .any(|node: &NodeLayout| along(across(bar.axis), node.scroll_range()) > 0.0);
            // The last letter of a long line can be guessed, a number or a mark cannot.
            let share = shared.width * shared.height / (seen.width * seen.height);
            if !comes_out && share >= HIDDEN_SHARE && shared.width.min(shared.height) >= HIDDEN_SIDE {
                return Some(DesignLint::UnderScrollBar {
                    key: key(text.index)?,
                    text: excerpt(text.text),
                    scrolls: key(index)?,
                    shared: (shared.width, shared.height),
                });
            }
        }
    }
    None
}
