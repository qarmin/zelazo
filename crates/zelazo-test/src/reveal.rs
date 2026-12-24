//! A scrolling node with `Element::reveals_focus` scrolls to a node in it that just got the keyboard focus while
//! hidden: a page above an on-screen keyboard brings the field out from under the keyboard. The nearest such node does
//! the same for a node the view asks to show (`ViewCx::reveal_on_show`).
use zelazo_app::{FarStart, ScrollOffset, StartAxis, UiStore};
use zelazo_ir::{Node, NodeKey, REVEAL_ROOM, RevealFocus};
use zelazo_layout::{Layout, NodeLayout};

/// How many times one frame is laid out again for a reveal: one per revealing node around the focused one.
pub(crate) const REVEAL_ROUNDS: usize = 4;

/// How many times one frame is laid out again for the nodes a view keeps at their end (`ViewCx::keep_at_end`): a view
/// that shows more or less at the end than away from it could go on forever.
pub(crate) const END_ROUNDS: usize = 3;

/// How many times one frame is laid out again for the nodes that start at their right or bottom end: once for what grew, once more
/// for a view that then builds other content.
pub(crate) const START_ROUNDS: usize = 2;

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
        .find_map(|(placed, reveal)| {
            let reveal = match reveal {
                RevealFocus::NearestWithRoom if !ui.focus_visible => RevealFocus::Nearest,
                reveal => reveal,
            };
            step_towards(target, placed, reveal, ui)
        })
        .map_or(Reveal::Done(ui.focus_moves), |(key, offset)| {
            Reveal::Scroll(key, offset)
        })
}

/// Where the nodes around those the view asked to show (`UiStore::reveals`) scroll to; one that is not laid out, or
/// shows already, asks for nothing.
pub(crate) fn asked_steps(root: &Node, layout: &Layout, ui: &UiStore) -> Vec<(NodeKey, ScrollOffset)> {
    ui.reveals
        .iter()
        .filter_map(|key| {
            let target = layout.get(key)?;
            let (placed, reveal) = revealing_around(root, layout, target).next()?;
            step_towards(target, placed, reveal, ui)
        })
        .collect()
}

/// How far the nodes a view keeps at their end scroll in this layout.
pub(crate) fn kept_ends(layout: &Layout, ui: &UiStore) -> Vec<(NodeKey, f64)> {
    let ends = ui.kept_at_end();
    ends.filter_map(|key| Some((key.clone(), f64::from(layout.get(key)?.scroll_range().height))))
        .collect()
}

/// How far the nodes that start at their right or bottom end scroll in this layout: those a view asked to
/// (`ViewCx::scrolls_with_text`) and those laid from there (a reversed row or column).
pub(crate) fn far_starts(layout: &Layout, ui: &UiStore) -> Vec<FarStart> {
    let start = |placed: &NodeLayout, axis: StartAxis| {
        let range = placed.scroll_range();
        FarStart {
            key: placed.key.clone(),
            axis,
            range: f64::from(match axis {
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

/// The nodes around `target` that reveal what is in them, the nearest first.
fn revealing_around<'a>(
    root: &'a Node,
    layout: &'a Layout,
    target: &NodeLayout,
) -> impl Iterator<Item = (&'a NodeLayout, RevealFocus)> {
    let parent_of = |placed: &NodeLayout| placed.parent.and_then(|index| layout.nodes().get(index));
    std::iter::successors(parent_of(target), move |placed| parent_of(placed)).filter_map(|placed| {
        let reveal = root.at_idx(placed.path.idx())?.reveal_focus;
        (reveal != RevealFocus::Off).then_some((placed, reveal))
    })
}

/// The offset at which `placed` shows `target`, when that is not the one it is at.
fn step_towards(
    target: &NodeLayout,
    placed: &NodeLayout,
    reveal: RevealFocus,
    ui: &UiStore,
) -> Option<(NodeKey, ScrollOffset)> {
    let range = placed.scroll_range();
    let current = ui.scroll.get(&placed.key).copied().unwrap_or_default();
    let (port, seen) = (placed.rect, target.rect);
    let x = shown_at(
        reveal,
        current.x,
        range.width,
        (port.x, port.width),
        (seen.x, seen.width),
    );
    let y = shown_at(
        reveal,
        current.y,
        range.height,
        (port.y, port.height),
        (seen.y, seen.height),
    );
    let moves = (x - current.x).abs() > 0.5 || (y - current.y).abs() > 0.5;
    moves.then(|| (placed.key.clone(), ScrollOffset { x, y }))
}

/// The offset along one axis at which a span `(start, length)` of the content, now at `offset`, shows inside the
/// visible span `port`; the offset stays between 0 and `max`.
fn shown_at(reveal: RevealFocus, offset: f64, max: f32, port: (f32, f32), span: (f32, f32)) -> f64 {
    let max = f64::from(max);
    if max <= 0.0 {
        return offset;
    }
    let room = match reveal {
        RevealFocus::NearestWithRoom => f64::from(REVEAL_ROOM.min(port.1 * MOST_ROOM)),
        _ => 0.0,
    };
    let (low, high) = (f64::from(port.0) + room, f64::from(port.0 + port.1) - room);
    let (start, end) = (f64::from(span.0), f64::from(span.0 + span.1));
    let wanted = if end > high {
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
