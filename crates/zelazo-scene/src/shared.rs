//! Finding where two lists of commands stop holding the same commands, many places at a time: a frame after a
//! small change shares almost all of its list with the frame before.

use std::sync::Arc;

use crate::op::Command;

const LANES: usize = 16;

/// The first index from `start` at which `before` and `after` do not hold the same command (the same pointer), or
/// the length of the shorter.
#[inline]
pub fn next_unshared(before: &[Arc<Command>], after: &[Arc<Command>], start: usize) -> usize {
    let len = before.len().min(after.len());
    let mut index = start.min(len);
    if !shared_at(before, after, index) {
        return index;
    }
    while let (Some(old), Some(new)) = (before.get(index..index + LANES), after.get(index..index + LANES)) {
        if !all_shared(old, new) {
            break;
        }
        index += LANES;
    }
    while index < len && shared_at(before, after, index) {
        index += 1;
    }
    index
}

/// One past the last index before `end` at which `before` and `after` do not hold the same command, or 0: the
/// commands from it up to `end` are all shared. Both lists are read from their starts, so align them first.
#[inline]
pub fn previous_unshared(before: &[Arc<Command>], after: &[Arc<Command>], end: usize) -> usize {
    let mut index = end.min(before.len()).min(after.len());
    if index == 0 || !shared_at(before, after, index - 1) {
        return index;
    }
    while index >= LANES {
        let (Some(old), Some(new)) = (before.get(index - LANES..index), after.get(index - LANES..index)) else {
            break;
        };
        if !all_shared(old, new) {
            break;
        }
        index -= LANES;
    }
    while index > 0 && shared_at(before, after, index - 1) {
        index -= 1;
    }
    index
}

/// The indices below the length of the shorter at which `before` and `after` do not hold the same command.
#[inline]
pub fn unshared<'a>(before: &'a [Arc<Command>], after: &'a [Arc<Command>]) -> impl Iterator<Item = usize> + 'a {
    let len = before.len().min(after.len());
    let mut from = 0;
    std::iter::from_fn(move || {
        let found = next_unshared(before, after, from);
        from = found + 1;
        (found < len).then_some(found)
    })
}

fn shared_at(before: &[Arc<Command>], after: &[Arc<Command>], index: usize) -> bool {
    matches!((before.get(index), after.get(index)), (Some(old), Some(new)) if Arc::ptr_eq(old, new))
}

/// Without stopping early, so the compiler compares the pointers many at a time.
#[inline]
fn all_shared(before: &[Arc<Command>], after: &[Arc<Command>]) -> bool {
    before
        .iter()
        .zip(after)
        .fold(true, |shared, (old, new)| shared & Arc::ptr_eq(old, new))
}

/// Writes `commands` into `into` from `at` on, leaving a place that already holds the same command alone.
pub fn write_shared(into: &mut Vec<Arc<Command>>, at: &mut usize, commands: &[Arc<Command>]) {
    let start = *at;
    let overlap = into.len().saturating_sub(start).min(commands.len());
    if let (Some(places), Some(head)) = (into.get_mut(start..start + overlap), commands.get(..overlap)) {
        let mut index = 0;
        loop {
            index = next_unshared(places, head, index);
            match (places.get_mut(index), head.get(index)) {
                (Some(place), Some(command)) => *place = Arc::clone(command),
                _ => break,
            }
            index += 1;
        }
    }
    into.extend_from_slice(commands.get(overlap..).unwrap_or_default());
    *at += commands.len();
}

#[cfg(test)]
mod tests {
    use zelazo_ir::NodeKey;
    use zelazo_layout::Rect;
    use zelazo_theme::Color;

    use super::*;
    use crate::{
        op::{Op, Part},
        radii::Radii,
    };

    #[test]
    fn the_unshared_places_are_found_from_either_end_as_one_at_a_time_finds_them() {
        let mut seed = 0x9e37_79b9_u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let command = |index: usize| {
            let op = Op::Fill {
                rect: Rect::new(0.0, 0.0, 1.0, 1.0),
                radii: Radii::ZERO,
                color: Color::rgb(1, 2, 3),
            };
            Arc::new(Command::new(NodeKey::new(format!("c{index}")), Part::Content, None, op))
        };
        for _ in 0..300 {
            let len = (next() % 120) as usize;
            let before: Vec<Arc<Command>> = (0..len).map(command).collect();
            let rarity = [1, 2, 7, 50, 1000][(next() % 5) as usize];
            let mut after: Vec<Arc<Command>> = before
                .iter()
                .enumerate()
                .map(|(index, kept)| {
                    if next() % rarity == 0 {
                        command(index)
                    } else {
                        Arc::clone(kept)
                    }
                })
                .collect();
            after.truncate(len.saturating_sub((next() % 3) as usize * (next() % 20) as usize));
            let shared = |index: usize| Arc::ptr_eq(&before[index], &after[index]);
            let short = before.len().min(after.len());
            let expected: Vec<usize> = (0..short).filter(|&index| !shared(index)).collect();
            assert_eq!(unshared(&before, &after).collect::<Vec<_>>(), expected);
            for start in 0..=short + 1 {
                let forward = (start.min(short)..short).find(|&index| !shared(index)).unwrap_or(short);
                assert_eq!(next_unshared(&before, &after, start), forward, "from {start}");
                let backward = (0..start.min(short))
                    .rev()
                    .find(|&index| !shared(index))
                    .map_or(0, |index| index + 1);
                assert_eq!(previous_unshared(&before, &after, start), backward, "back from {start}");
            }
        }
    }
}
