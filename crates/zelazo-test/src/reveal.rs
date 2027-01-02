//! A scrolling node scrolls to a node in it that just got the keyboard focus while hidden, as
//! `Element::reveals_focus` says: a page above an on-screen keyboard brings the field out from under the keyboard. The nearest such node does
//! the same for a node the view asks to show (`ViewCx::reveal_on_show`).
use zelazo_app::{FarStart, ScrollOffset, StartAxis, UiStore};
use zelazo_ir::{Node, NodeKey, Overflow, Pan, REVEAL_ROOM, RevealFocus};
use zelazo_layout::{Layout, NodeLayout, Rect};

/// How many times one frame is laid out again for a reveal: one per revealing node around the focused one.
pub(crate) const REVEAL_ROUNDS: usize = 4;

/// How many times one frame is laid out again for the nodes a view keeps at their end (`ViewCx::keep_at_end`): a view
/// that shows more or less at the end than away from it could go on forever.
pub(crate) const END_ROUNDS: usize = 3;

/// How many times one frame is laid out again for the nodes that go to the place of what they show
/// (`ViewCx::scroll_place`): once for the place, once more for a view that then builds other content.
pub(crate) const PLACE_ROUNDS: usize = 2;

/// How many times one frame is laid out again for the nodes that start at their right or bottom end: once for what grew, once more
/// for a view that then builds other content.
pub(crate) const START_ROUNDS: usize = 2;

/// How many times one frame is laid out again for a view that reads an offset its node cannot scroll to any more: once
/// for the end it has now, once more for a view that then builds shorter content.
pub(crate) const CLAMP_ROUNDS: usize = 2;

/// The part of a small box that the room of `RevealFocus::NearestWithRoom` takes at most.
const MOST_ROOM: f32 = 1.0 / 3.0;

pub(crate) enum Reveal {
    /// The focus is where it was revealed last, or nowhere: nothing to do until it moves again (`focus_moves`).
    Done(u64),
    /// The focused node is not laid out yet.
    Wait,
    /// This node scrolls to there, and the frame is laid out again to look once more.
    Scroll(NodeKey, ScrollOffset),
}

/// The next step of revealing the focused node of `layout`, `revealed` being the move of the focus
/// (`UiStore::focus_moves`) the last reveal was for.
pub(crate) fn next_step(root: &Node, layout: &Layout, ui: &UiStore, revealed: u64) -> Reveal {
    let Some(focus) = ui.focus.as_ref().filter(|_| ui.focus_moves != revealed) else {
        return Reveal::Done(ui.focus_moves);
    };
    let Some(target) = layout.get(focus) else {
        return Reveal::Wait;
    };
    revealing_around(root, layout, target)
        .filter(|around| around.reveal != RevealFocus::Off)
        .find_map(|mut around| {
            match around.reveal {
                RevealFocus::ByKeyboard if !ui.focus_visible => return None,
                RevealFocus::NearestWithRoom if !ui.focus_visible => around.reveal = RevealFocus::Nearest,
                _ => {}
            }
            step_towards(target.rect, &around, ui)
        })
        .map_or(Reveal::Done(ui.focus_moves), |(key, offset)| {
            Reveal::Scroll(key, offset)
        })
}

/// The offsets beyond what their nodes can scroll now, and the ends they go back to. Layout clamps when it draws, but an
/// offset left beyond the end (a "scroll to the end" request) would jump forward as soon as the content grows.
pub(crate) fn past_the_end(layout: &Layout, ui: &UiStore) -> Vec<(NodeKey, ScrollOffset)> {
    (ui.scroll.iter())
        .filter_map(|(key, offset)| {
            let max = layout.get(key)?.scroll_range();
            let fitted = offset.within(ScrollOffset {
                x: max.width,
                y: max.height,
            });
            (fitted != *offset).then(|| (key.clone(), fitted))
        })
        .collect()
}

/// Where the nodes around those the view asked to show (`UiStore::reveals`) scroll to; one that is not laid out, or
/// shows already, asks for nothing.
pub(crate) fn asked_steps(root: &Node, layout: &Layout, ui: &UiStore) -> Vec<(NodeKey, ScrollOffset)> {
    ui.reveals
        .iter()
        .filter_map(|key| {
            let target = layout.get(key)?;
            let mut around = revealing_around(root, layout, target);
            step_towards(
                target.rect,
                &around.find(|around| around.reveal != RevealFocus::Off)?,
                ui,
            )
        })
        .collect()
}

/// The next step of bringing `key` into sight through every node that scrolls around it, also one that does not follow
/// the focus; `None` once it shows.
pub(crate) fn step_into_view(
    root: &Node,
    layout: &Layout,
    ui: &UiStore,
    key: &NodeKey,
) -> Option<(NodeKey, ScrollOffset)> {
    let target = layout.get(key)?;
    revealing_around(root, layout, target).find_map(|mut around| {
        around.reveal = RevealFocus::Nearest;
        step_towards(target.rect, &around, ui)
    })
}

/// The next step of bringing the `caret` of `field` into sight through the boxes around the field that follow the focus.
/// A caret the field itself has scrolled away moves nothing.
pub(crate) fn caret_step(
    root: &Node,
    layout: &Layout,
    ui: &UiStore,
    field: &NodeKey,
    caret: Rect,
) -> Option<(NodeKey, ScrollOffset)> {
    let field = layout.get(field)?;
    if caret.bottom() <= field.rect.y || caret.y >= field.rect.bottom() {
        return None;
    }
    revealing_around(root, layout, field)
        .filter(|around| !matches!(around.reveal, RevealFocus::Off | RevealFocus::End))
        .find_map(|mut around| {
            if around.reveal == RevealFocus::ByKeyboard {
                around.reveal = RevealFocus::Nearest;
            }
            step_towards(caret, &around, ui)
        })
}

/// How far the nodes a view keeps at their end scroll in this layout.
pub(crate) fn kept_ends(layout: &Layout, ui: &UiStore) -> Vec<(NodeKey, f64)> {
    let ends = ui.kept_at_end();
    ends.filter_map(|key| Some((key.clone(), layout.get(key)?.scroll_range().height)))
        .collect()
}

/// How far the nodes that wait for their place (`ViewCx::scroll_place`) scroll in this layout.
pub(crate) fn waiting_ranges(layout: &Layout, ui: &UiStore) -> Vec<(NodeKey, ScrollOffset)> {
    let range = |key: &NodeKey| {
        let range = layout.get(key)?.scroll_range();
        let range = ScrollOffset {
            x: range.width,
            y: range.height,
        };
        Some((key.clone(), range))
    };
    ui.waiting_places().filter_map(range).collect()
}

/// How far the nodes that start at their right or bottom end scroll in this layout: those a view asked to
/// (`ViewCx::scrolls_with_text`) and those laid from there (a reversed row or column).
pub(crate) fn far_starts(layout: &Layout, ui: &UiStore) -> Vec<FarStart> {
    let start = |placed: &NodeLayout, axis: StartAxis| {
        let range = placed.scroll_range();
        FarStart {
            key: placed.key.clone(),
            axis,
            range: (match axis {
                StartAxis::Across => range.width,
                StartAxis::Down => range.height,
            }),
        }
    };
    let asked = ui
        .scrolled_from_right()
        .filter_map(|key| Some(start(layout.get(key)?, StartAxis::Across)));
    let laid = layout.scrolling().flat_map(|placed| {
        let across = placed.lead.width > 0.0 && !ui.scrolled_from_right().any(|key| *key == placed.key);
        let down = placed.lead.height > 0.0;
        let axes = [across.then_some(StartAxis::Across), down.then_some(StartAxis::Down)];
        axes.into_iter().flatten().map(move |axis| start(placed, axis))
    });
    asked.chain(laid).collect()
}

/// A scrolling node that shows what is in it.
struct Revealing<'a> {
    placed: &'a NodeLayout,
    reveal: RevealFocus,
    /// It turns by pages of this many units (`Pan::ScrollPages`).
    page: Option<f32>,
    /// What is looked at goes sideways with `placed` and stands in this box (`Element::scrolls_with`).
    beside: Option<Rect>,
    /// How much of its top something lies over once what is looked at is there (`Node::covered_above`).
    covered: f32,
}

/// The scrolling nodes around `target`, the nearest first. The page under a popup or a dialog
/// stays where it is.
fn revealing_around<'a>(
    root: &'a Node,
    layout: &'a Layout,
    target: &NodeLayout,
) -> impl Iterator<Item = Revealing<'a>> {
    let parent_of = |placed: &NodeLayout| placed.parent.and_then(|index| layout.nodes().get(index));
    let covered_by = |placed: &NodeLayout| root.at_idx(placed.path.idx()).map_or(0, |node| node.covered_above);
    let mut covered = covered_by(target);
    std::iter::successors(parent_of(target), move |placed| parent_of(placed))
        .take_while(|placed| placed.layer == target.layer)
        .filter_map(move |placed| {
            let node = root.at_idx(placed.path.idx())?;
            let covered = if matches!(node.layout.overflow_y, Overflow::Scroll | Overflow::ScrollHidden) {
                std::mem::replace(&mut covered, node.covered_above)
            } else {
                covered = covered.max(node.covered_above);
                covered
            };
            let scroller = node.scrolls_with().and_then(|key| layout.get(key));
            let beside = scroller.is_some().then_some(placed.rect);
            let placed = scroller.unwrap_or(placed);
            let range = placed.scroll_range();
            if range.width <= 0.0 && (range.height <= 0.0 || beside.is_some()) {
                return None;
            }
            let node = if beside.is_some() {
                root.at_idx(placed.path.idx())?
            } else {
                node
            };
            let page = match node.pan {
                Pan::ScrollPages(page) if page > 0.0 => Some(page),
                _ => None,
            };
            Some(Revealing {
                placed,
                reveal: node.reveal_focus,
                page,
                beside,
                covered: f32::from(covered),
            })
        })
}

/// The offset at which the node around the box `seen` shows it, when that is not the one it is at.
fn step_towards(seen: Rect, around: &Revealing, ui: &UiStore) -> Option<(NodeKey, ScrollOffset)> {
    let placed = around.placed;
    let (range, lead) = (placed.scroll_range(), placed.lead);
    let current = ui.scroll.get(&placed.key).copied().unwrap_or_default();
    let port = around.beside.unwrap_or(placed.rect);
    let axis = |offset: f64, max: f64, lead: f32, port: (f32, f32), span: (f32, f32)| {
        let shown = shown_at(around.reveal, offset, max, port, span);
        match around.page {
            Some(page) if (shown - offset).abs() > 0.5 => {
                let start = offset + f64::from(span.0 - port.0);
                page_of(start, f64::from(page), f64::from(lead)).clamp(0.0, max)
            }
            _ => shown,
        }
    };
    let x = axis(
        current.x,
        range.width,
        lead.width,
        (port.x, port.width),
        (seen.x, seen.width),
    );
    let y = if around.beside.is_some() {
        current.y
    } else {
        axis(
            current.y,
            range.height,
            lead.height,
            (port.y + around.covered, (port.height - around.covered).max(0.0)),
            (seen.y, seen.height),
        )
    };
    let moves = (x - current.x).abs() > 0.5 || (y - current.y).abs() > 0.5;
    moves.then(|| (placed.key.clone(), ScrollOffset { x, y }))
}

/// Where the page that has the place `at` begins, pages of `page` units being counted from `lead`.
fn page_of(at: f64, page: f64, lead: f64) -> f64 {
    ((at - lead) / page).floor() * page + lead
}

/// The offset along one axis at which a span `(start, length)` of the content, now at `offset`, shows inside the
/// visible span `port`; the offset stays between 0 and `max`.
fn shown_at(reveal: RevealFocus, offset: f64, max: f64, port: (f32, f32), span: (f32, f32)) -> f64 {
    if max <= 0.0 {
        return offset;
    }
    let room = match reveal {
        RevealFocus::NearestWithRoom => {
            let left = ((port.1 - span.1) / 2.0).max(0.0);
            f64::from(REVEAL_ROOM.min(port.1 * MOST_ROOM).min(left))
        }
        _ => 0.0,
    };
    let (low, high) = (f64::from(port.0) + room, f64::from(port.0 + port.1) - room);
    let (start, end) = (f64::from(span.0), f64::from(span.0 + span.1));
    let wanted = if start <= low && end >= high {
        // It fills what can be seen already: a zoomed picture, a page of text read from the middle.
        offset
    } else if end > high {
        match reveal {
            RevealFocus::End => max,
            _ => offset + (end - high).min(start - low),
        }
    } else if start < low {
        match reveal {
            RevealFocus::End => 0.0,
            _ => offset - (low - start),
        }
    } else {
        offset
    };
    wanted.clamp(0.0, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_past_the_end_comes_in_by_the_least_or_to_the_end() {
        let port = (0.0, 100.0);
        assert_eq!(shown_at(RevealFocus::Nearest, 0.0, 300.0, port, (120.0, 20.0)), 40.0);
        assert_eq!(shown_at(RevealFocus::End, 0.0, 300.0, port, (120.0, 20.0)), 300.0);
        assert_eq!(
            shown_at(RevealFocus::Nearest, 0.0, 300.0, port, (50.0, 200.0)),
            50.0,
            "its start shows"
        );
        assert_eq!(
            shown_at(RevealFocus::Nearest, 80.0, 300.0, port, (-50.0, 200.0)),
            80.0,
            "it fills the box"
        );
        assert_eq!(
            shown_at(RevealFocus::Nearest, 0.0, 30.0, port, (120.0, 20.0)),
            30.0,
            "no further than the end"
        );
    }

    #[test]
    fn a_span_with_room_stands_clear_of_an_edge_that_hides_more() {
        let (port, room) = ((0.0, 100.0), RevealFocus::NearestWithRoom);
        assert_eq!(shown_at(room, 0.0, 300.0, port, (120.0, 20.0)), 64.0);
        assert_eq!(
            shown_at(room, 50.0, 300.0, port, (75.0, 20.0)),
            69.0,
            "it showed, at the edge"
        );
        assert_eq!(shown_at(room, 50.0, 300.0, port, (5.0, 20.0)), 31.0);
        assert_eq!(
            shown_at(room, 10.0, 300.0, port, (5.0, 20.0)),
            0.0,
            "nothing more is hidden there"
        );
        assert_eq!(shown_at(room, 50.0, 300.0, port, (40.0, 20.0)), 50.0);
        assert_eq!(
            shown_at(room, 0.0, 300.0, (0.0, 30.0), (40.0, 10.0)),
            30.0,
            "a small box"
        );
        assert_eq!(
            shown_at(room, 0.0, 300.0, port, (120.0, 80.0)),
            110.0,
            "the room is what the span leaves"
        );
        assert_eq!(
            shown_at(room, 0.0, 300.0, port, (120.0, 130.0)),
            120.0,
            "its start shows"
        );
    }

    #[test]
    fn a_span_before_the_start_comes_in_by_the_least_or_to_the_start() {
        let port = (0.0, 100.0);
        assert_eq!(shown_at(RevealFocus::Nearest, 80.0, 300.0, port, (-30.0, 20.0)), 50.0);
        assert_eq!(shown_at(RevealFocus::End, 80.0, 300.0, port, (-30.0, 20.0)), 0.0);
        assert_eq!(
            shown_at(RevealFocus::End, 80.0, 300.0, port, (10.0, 20.0)),
            80.0,
            "a shown span stays"
        );
    }
}
