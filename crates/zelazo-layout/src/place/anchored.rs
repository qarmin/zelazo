//! Where a box goes that is kept in the window or floats against an anchor.

use zelazo_ir::{Anchor, AnchorAlign, AnchorSide, Size};

use crate::geometry::Rect;

/// How far a span of `size` from `start` moves to lie in `low..low + length`; one longer than that keeps its start in.
pub(super) fn into_window(start: f64, size: f32, low: f32, length: f32) -> f64 {
    let (size, low, high) = (f64::from(size), f64::from(low), f64::from(low + length));
    if start + size > high {
        (high - size).max(low) - start
    } else if start < low {
        low - start
    } else {
        0.0
    }
}

/// Where a box of `size` floating against `around` starts in the window: on the anchor's side, or the opposite one
/// when the window cuts it there and leaves more room on the other, slid along the side into the window; one that
/// fits on neither side is slid into the window over the anchor, or cut to the larger room with `Anchor::fit`; the
/// size it takes.
pub(super) fn anchored(anchor: Anchor, around: Rect, size: Size<f32>, window: Rect) -> ((f64, f64), Size<f32>) {
    let margin = anchor.margin.max(0.0);
    let area = Rect::new(
        window.x + margin,
        window.y + margin,
        (window.width - 2.0 * margin).max(0.0),
        (window.height - 2.0 * margin).max(0.0),
    );
    let vertical = anchor.side.is_vertical();
    let pick = |rect: Rect| {
        if vertical {
            (rect.y, rect.height, rect.x, rect.width)
        } else {
            (rect.x, rect.width, rect.y, rect.height)
        }
    };
    let (start, length, cross, cross_length) = pick(around);
    let (area_start, area_length, area_cross, area_cross_length) = pick(area);
    let (along, across) = if vertical {
        (size.height, size.width)
    } else {
        (size.width, size.height)
    };
    let (start, length, along) = (f64::from(start), f64::from(length), f64::from(along));
    let (area_start, area_end, gap) = (
        f64::from(area_start),
        f64::from(area_start + area_length),
        f64::from(anchor.gap),
    );
    let after = area_end - (start + length + gap);
    let before = start - gap - area_start;
    let after_side = matches!(anchor.side, AnchorSide::Bottom | AnchorSide::Right);
    let (room, other_room) = if after_side { (after, before) } else { (before, after) };
    let (along, across) = if anchor.fit {
        (along.min(room.max(other_room).max(0.0)), across.min(area_cross_length))
    } else {
        (along, across)
    };
    let flips = along > room && other_room > room;
    let main = if after_side == flips {
        start - gap - along
    } else {
        start + length + gap
    };
    let main = if along > room.max(other_room) {
        main + into_window(main, along as f32, area_start as f32, area_length)
    } else {
        main
    };
    let free = f64::from(cross_length) - f64::from(across);
    let cross = f64::from(cross)
        + match anchor.align {
            AnchorAlign::Start => 0.0,
            AnchorAlign::Center => free / 2.0,
            AnchorAlign::End => free,
        };
    let cross = cross + into_window(cross, across, area_cross, area_cross_length);
    let along = along as f32;
    if vertical {
        (
            (cross, main),
            Size {
                width: across,
                height: along,
            },
        )
    } else {
        (
            (main, cross),
            Size {
                width: along,
                height: across,
            },
        )
    }
}

/// The strip between a box and its anchor across the box's side facing it, when they lie apart on the anchor's axis.
pub(super) fn between(rect: Rect, anchor: Rect, vertical: bool) -> Option<Rect> {
    let strip = if vertical {
        if rect.y >= anchor.bottom() {
            Rect::new(rect.x, anchor.bottom(), rect.width, rect.y - anchor.bottom())
        } else {
            Rect::new(rect.x, rect.bottom(), rect.width, anchor.y - rect.bottom())
        }
    } else if rect.x >= anchor.right() {
        Rect::new(anchor.right(), rect.y, rect.x - anchor.right(), rect.height)
    } else {
        Rect::new(rect.right(), rect.y, anchor.x - rect.right(), rect.height)
    };
    (strip.width > 0.0 && strip.height > 0.0).then_some(strip)
}
