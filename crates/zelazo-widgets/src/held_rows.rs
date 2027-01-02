//! Tables and trees whose rows in view stay where they are while others come and go above them.

use std::{fmt::Display, ops::Range};

use zelazo_app::{HeldRows, ViewCx};
use zelazo_behavior::{clamp_offset, visible_rows};

use crate::held_parents::RowsInView;

/// Where a list of equally high rows, which `name` tells apart, is scrolled to so that the first row in view stays in its
/// place, when rows came or went above it or all of them got another height. `arranged` says by what the rows are in
/// order: in another one the list stays at its offset and does not follow the row. Ask in every build.
pub(crate) fn hold_named_rows<Id: Display>(
    cx: &ViewCx,
    key: &str,
    (view, overscan): (RowsInView, usize),
    arranged: u64,
    name: impl Fn(usize) -> Id,
) -> f64 {
    let offset = cx.scroll(key).y;
    let height = view.row as f32;
    let top = |row: usize| row as f64 * view.row;
    let moved = cx
        .held_rows(key)
        .filter(|held| held.arranged() == arranged)
        .map_or(0.0, |held| {
            match held
                .measure()
                .filter(|before| before.to_bits() != height.to_bits() && *before > 0.0)
            {
                Some(before) => (offset / f64::from(before) * view.row).round() - offset,
                None => held.shift(offset, view.count, &name, top),
            }
        });
    let to = if moved == 0.0 {
        offset
    } else {
        clamp_offset(offset + moved, view.count as f64 * view.row, view.viewport)
    };
    let built: Range<usize> = visible_rows(view.count, view.row, view.viewport, to, overscan);
    let rows = HeldRows::new(view.count, built, name, top)
        .measured_by(height)
        .arranged_by(arranged);
    cx.hold_rows(key, rows, to - offset);
    to
}
