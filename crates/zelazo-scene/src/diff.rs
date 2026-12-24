use std::sync::Arc;

use rustc_hash::FxHashMap;
use serde::Serialize;
use zelazo_ir::NodeKey;
use zelazo_layout::Rect;

use crate::{
    ink::{NoInk, TextChange, TextInk},
    list::DisplayList,
    op::{Command, Op, Part, backdrop_reach},
    regions::coalesce,
    scroll::{Scroll, Votes},
    shared::{next_unshared, previous_unshared},
    watch::Watch,
};

/// More separate regions than this are not worth tracking; they collapse into their bounding box.
pub const MAX_REGIONS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Removed,
    Changed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    pub key: NodeKey,
    pub part: Part,
    pub kind: ChangeKind,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Damage {
    None,
    Regions(Vec<Rect>),
    Full,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SceneDiff {
    pub damage: Damage,
    pub changes: Vec<Change>,
    #[serde(skip)]
    pub scroll: Option<Scroll>,
}

/// What to repaint when `next` replaces `previous`. Commands are matched by node key and part.
/// A different paint order of the commands both lists share damages the whole window, because
/// what covers what changed and a region cannot describe that.
pub fn diff(previous: &DisplayList, next: &DisplayList) -> SceneDiff {
    diff_knowing(previous, next, true, &NoInk)
}

/// [`diff`] that keeps what it read of the last `next`: a frame after a small change reads only the commands that
/// list does not share with it. Of a long text that changed only the rows that look different are damaged.
#[derive(Debug, Default)]
pub struct Differ {
    watch: Watch,
}

impl Differ {
    pub fn diff(&mut self, previous: &DisplayList, next: &DisplayList, ink: &dyn TextInk) -> SceneDiff {
        let blurs = self.watch.note(next).blurs;
        diff_knowing(previous, next, blurs, ink)
    }
}

/// `blurs`: whether `next` may have a backdrop; without one no command of it needs to be read past the changes.
fn diff_knowing<'a>(previous: &'a DisplayList, next: &'a DisplayList, blurs: bool, ink: &dyn TextInk) -> SceneDiff {
    // Two frames mostly start and end with the same commands in the same order, some of them drawn differently,
    // around one run that came or went (a menu that opened). Only those runs are matched by key, which gives the
    // answer of matching both lists whole, and a command both lists share is not read at all.
    let (old, new) = (previous.commands.as_slice(), next.commands.as_slice());
    let mut head_redrawn = Vec::new();
    let start = head_run(old, new, &mut head_redrawn);
    let rest = old.len().min(new.len()) - start;
    let mut tail_redrawn = Vec::new();
    let tails = (old.get(old.len() - rest..), new.get(new.len() - rest..));
    let end = tail_run(
        tails.0.unwrap_or_default(),
        tails.1.unwrap_or_default(),
        &mut tail_redrawn,
    );
    tail_redrawn.reverse();
    let old_run = old.get(start..old.len() - end).unwrap_or_default();
    let new_run = new.get(start..new.len() - end).unwrap_or_default();
    let redrawn = |pairs: Vec<(&'a Command, &'a Command)>| {
        pairs
            .into_iter()
            .map(|(before, after)| (before, Some(after), ChangeKind::Changed))
    };
    let (matched, reordered) = diff_by_key(old_run, new_run);
    let (gone, added): (Vec<_>, Vec<_>) = matched.into_iter().partition(|found| found.2 != ChangeKind::Added);
    // In the order of the old list, then what is new, as matching the whole lists reports them.
    let found = redrawn(head_redrawn)
        .chain(gone)
        .chain(redrawn(tail_redrawn))
        .chain(added);
    let mut changes = Vec::new();
    let mut dirty: Vec<Rect> = Vec::new();
    let mut votes = Votes::default();
    for (command, replacement, kind) in found {
        if let Some(after) = replacement {
            votes.note(command, after);
        }
        record(&mut changes, &mut dirty, command, replacement, kind, ink);
    }
    if blurs && !reordered && !dirty.is_empty() {
        blur_again(next, &mut dirty);
    }
    let damage = if reordered {
        Damage::Full
    } else if dirty.is_empty() {
        Damage::None
    } else {
        Damage::Regions(coalesce(dirty, MAX_REGIONS))
    };
    let scroll = matches!(damage, Damage::Regions(_)).then(|| votes.winner()).flatten();
    SceneDiff {
        damage,
        changes,
        scroll,
    }
}

/// How many pairs from the first are one command of both lists (the same pointer, or the same key and part), with
/// those among them drawn differently pushed to `redrawn`.
fn head_run<'a>(
    old: &'a [Arc<Command>],
    new: &'a [Arc<Command>],
    redrawn: &mut Vec<(&'a Command, &'a Command)>,
) -> usize {
    let mut index = 0;
    loop {
        index = next_unshared(old, new, index);
        let (Some(before), Some(after)) = (old.get(index), new.get(index)) else {
            return index;
        };
        if !same_place(before, after, redrawn) {
            return index;
        }
        index += 1;
    }
}

/// `head_run` from the ends of two lists of the same length, with `redrawn` pushed last first.
fn tail_run<'a>(
    old: &'a [Arc<Command>],
    new: &'a [Arc<Command>],
    redrawn: &mut Vec<(&'a Command, &'a Command)>,
) -> usize {
    let mut end = old.len().min(new.len());
    loop {
        end = previous_unshared(old, new, end);
        let Some(last) = end.checked_sub(1) else {
            break;
        };
        let (Some(before), Some(after)) = (old.get(last), new.get(last)) else {
            break;
        };
        if !same_place(before, after, redrawn) {
            break;
        }
        end = last;
    }
    old.len().min(new.len()) - end
}

/// Whether two different commands at one place are one node's part, pushed to `redrawn` when drawn differently.
fn same_place<'a>(before: &'a Command, after: &'a Command, redrawn: &mut Vec<(&'a Command, &'a Command)>) -> bool {
    if before.part != after.part || before.key != after.key {
        return false;
    }
    if before.hash != after.hash {
        redrawn.push((before, after));
    }
    true
}

/// A backdrop shows what lies under it blurred, so a change within its reach repaints its whole box; in paint order,
/// so a backdrop over another takes what the one below repaints.
fn blur_again(next: &DisplayList, dirty: &mut Vec<Rect>) {
    for command in &next.commands {
        // The kind first: the bounds of every other command are not needed here.
        let Op::Backdrop { blur, .. } = &command.op else {
            continue;
        };
        let Some(shown) = command.bounds() else {
            continue;
        };
        let reach = backdrop_reach(*blur);
        let read = Rect::new(
            shown.x - reach,
            shown.y - reach,
            shown.width + 2.0 * reach,
            shown.height + 2.0 * reach,
        );
        if dirty.iter().any(|region| region.intersect(read).is_some()) {
            dirty.push(shown);
        }
    }
}

type Found<'a> = (&'a Command, Option<&'a Command>, ChangeKind);

/// Every command of `previous` that is gone or drawn differently in `next`, then every command only `next` has;
/// and whether the commands both have are in another order.
fn diff_by_key<'a>(previous: &'a [Arc<Command>], next: &'a [Arc<Command>]) -> (Vec<Found<'a>>, bool) {
    if previous.is_empty() && next.is_empty() {
        return (Vec::new(), false);
    }
    // Keys are unique within a list, so the commands both lists have keep their order exactly when their places in
    // `next`, read in the order of `previous`, only grow.
    let at: FxHashMap<(&NodeKey, Part), (usize, &Command)> = next
        .iter()
        .enumerate()
        .map(|(i, c)| ((&c.key, c.part), (i, &**c)))
        .collect();
    let mut shared = vec![false; next.len()];
    let mut last = None;
    let mut reordered = false;
    let mut found: Vec<Found<'a>> = Vec::new();
    for command in previous {
        let Some(&(index, after)) = at.get(&(&command.key, command.part)) else {
            found.push((command, None, ChangeKind::Removed));
            continue;
        };
        if let Some(seen) = shared.get_mut(index) {
            *seen = true;
        }
        reordered |= last.is_some_and(|last| index < last);
        last = Some(index);
        if after.hash != command.hash {
            found.push((command, Some(after), ChangeKind::Changed));
        }
    }
    let added = next.iter().zip(&shared).filter(|(_, shared)| !**shared);
    found.extend(added.map(|(command, _)| (&**command, None, ChangeKind::Added)));
    (found, reordered)
}

fn record(
    changes: &mut Vec<Change>,
    dirty: &mut Vec<Rect>,
    command: &Command,
    replacement: Option<&Command>,
    kind: ChangeKind,
    ink: &dyn TextInk,
) {
    changes.push(Change {
        key: command.key.clone(),
        part: command.part,
        kind,
    });
    let change = replacement.map_or(TextChange::Unknown, |after| text_change(command, after, ink));
    let bounds = [command.bounds(), replacement.and_then(Command::bounds)];
    dirty.extend(bounds.into_iter().flatten().filter_map(|bounds| match change {
        TextChange::Unknown => Some(bounds),
        TextChange::Nothing => None,
        TextChange::Rows { top, bottom } => {
            // Whole pixels, as every other bounds of a text.
            let (top, bottom) = (top.floor(), bottom.ceil());
            bounds.intersect(Rect::new(bounds.x, top, bounds.width, bottom - top))
        }
    }));
}

/// Of a text lower than this many times its size the rows are not looked for: painting it again costs as little.
const WORTH_ROWS: f32 = 5.0;

fn text_change(before: &Command, after: &Command, ink: &dyn TextInk) -> TextChange {
    let long = |op: &Op| matches!(op, Op::Text { rect, typography, .. } if rect.height > WORTH_ROWS * typography.size);
    if long(&before.op) && long(&after.op) && before.clip == after.clip && before.clip_radii == after.clip_radii {
        ink.change(&before.op, &after.op)
    } else {
        TextChange::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer without skipping anything: both lists matched by key from the first command to the last.
    fn whole_by_key(previous: &DisplayList, next: &DisplayList) -> SceneDiff {
        let (found, reordered) = diff_by_key(&previous.commands, &next.commands);
        let mut changes = Vec::new();
        let mut dirty = Vec::new();
        let mut votes = Votes::default();
        for (command, replacement, kind) in found {
            if let Some(after) = replacement {
                votes.note(command, after);
            }
            record(&mut changes, &mut dirty, command, replacement, kind, &NoInk);
        }
        let damage = if reordered {
            Damage::Full
        } else if dirty.is_empty() {
            Damage::None
        } else {
            Damage::Regions(coalesce(dirty, MAX_REGIONS))
        };
        let scroll = matches!(damage, Damage::Regions(_)).then(|| votes.winner()).flatten();
        SceneDiff {
            damage,
            changes,
            scroll,
        }
    }

    #[test]
    fn overlapping_and_touching_rects_merge_into_one() {
        let merged = coalesce(
            vec![
                Rect::new(0.0, 0.0, 10.0, 10.0),
                Rect::new(10.0, 0.0, 10.0, 10.0),
                Rect::new(5.0, 5.0, 2.0, 2.0),
            ],
            8,
        );
        assert_eq!(merged, vec![Rect::new(0.0, 0.0, 20.0, 10.0)]);
    }

    #[test]
    fn chains_of_overlaps_merge_transitively() {
        let merged = coalesce(
            vec![
                Rect::new(0.0, 0.0, 10.0, 10.0),
                Rect::new(30.0, 0.0, 10.0, 10.0),
                Rect::new(8.0, 0.0, 24.0, 10.0),
            ],
            8,
        );
        assert_eq!(merged, vec![Rect::new(0.0, 0.0, 40.0, 10.0)]);
    }

    #[test]
    fn disjoint_rects_stay_separate_until_there_are_too_many() {
        let rects: Vec<Rect> = (0..5).map(|i| Rect::new(i as f32 * 100.0, 0.0, 10.0, 10.0)).collect();
        assert_eq!(coalesce(rects.clone(), 8).len(), 5);
        assert_eq!(coalesce(rects, 3), vec![Rect::new(0.0, 0.0, 410.0, 10.0)]);
    }

    #[test]
    fn the_same_commands_in_place_diff_as_by_key() {
        let fill = |key: &str, x: f32, red: u8| {
            Command::new(
                NodeKey::new(key),
                Part::Fill,
                None,
                crate::op::Op::Fill {
                    rect: Rect::new(x, 0.0, 10.0, 10.0),
                    radii: crate::Radii::ZERO,
                    color: zelazo_theme::Color::rgb(red, 0, 0),
                },
            )
        };
        let list = |commands: Vec<Command>| DisplayList::from_iter(commands);
        let before = list(vec![
            fill("a", 0.0, 1),
            fill("b", 20.0, 1),
            fill("c", 40.0, 1),
            fill("d", 60.0, 1),
        ]);
        let after = list(vec![
            fill("a", 0.0, 1),
            fill("b", 25.0, 1),
            fill("c", 40.0, 2),
            fill("d", 60.0, 1),
        ]);
        let in_place = diff(&before, &after);
        assert_eq!(in_place, whole_by_key(&before, &after));
        assert_eq!(in_place.changes.len(), 2);
        assert_eq!(diff(&before, &before), whole_by_key(&before, &before));
        let reordered = list(vec![
            fill("b", 20.0, 1),
            fill("a", 0.0, 1),
            fill("c", 40.0, 1),
            fill("d", 60.0, 1),
        ]);
        assert_eq!(diff(&before, &reordered), whole_by_key(&before, &reordered));
        assert_eq!(diff(&before, &reordered).damage, Damage::Full);
    }

    #[test]
    fn a_run_that_came_or_went_diffs_as_the_whole_lists_matched_by_key() {
        let fill = |key: &str, red: u8| {
            Command::new(
                NodeKey::new(key),
                Part::Fill,
                None,
                crate::op::Op::Fill {
                    rect: Rect::new(f32::from(red) * 20.0, 0.0, 10.0, 10.0),
                    radii: crate::Radii::ZERO,
                    color: zelazo_theme::Color::rgb(red, 0, 0),
                },
            )
        };
        let list = |keys: &[(&str, u8)]| DisplayList::from_iter(keys.iter().map(|(key, red)| fill(key, *red)));
        let before = list(&[("a", 1), ("b", 2), ("c", 3), ("d", 4), ("e", 5)]);
        let cases = [
            list(&[("a", 1), ("b", 2), ("x", 7), ("y", 8), ("c", 3), ("d", 4), ("e", 5)]),
            list(&[("a", 1), ("d", 4), ("e", 5)]),
            list(&[("a", 1), ("b", 2), ("c", 9), ("x", 7), ("d", 4), ("e", 5)]),
            list(&[("a", 1), ("c", 3), ("b", 2), ("d", 4), ("e", 5), ("z", 6)]),
            list(&[("x", 7), ("a", 1), ("b", 2), ("c", 3), ("d", 4), ("e", 5)]),
            list(&[("a", 1), ("b", 2), ("c", 3), ("d", 4), ("e", 5), ("x", 7)]),
            // Drawn differently at both ends around a run that came, one that went and one that was replaced.
            list(&[("a", 9), ("b", 2), ("x", 7), ("c", 3), ("d", 4), ("e", 8)]),
            list(&[("a", 9), ("b", 2), ("d", 4), ("e", 8)]),
            list(&[("a", 9), ("x", 7), ("y", 6), ("d", 8), ("e", 5)]),
            // Two drawn differently after a run that came, reported in the order of the list.
            list(&[("a", 1), ("x", 7), ("b", 2), ("c", 9), ("d", 8), ("e", 5)]),
            list(&[]),
        ];
        for after in &cases {
            for (old, new) in [(&before, after), (after, &before)] {
                assert_eq!(diff(old, new), whole_by_key(old, new));
            }
        }
        // A node that gains a border: the same key at the same place is another part, not the old one changed.
        let parts = |parts: &[Part]| {
            let commands = parts.iter().map(|part| Command {
                part: *part,
                ..fill("a", 1)
            });
            DisplayList::from_iter(commands.chain([fill("b", 2)]))
        };
        let (plain, framed) = (
            parts(&[Part::Fill, Part::Content]),
            parts(&[Part::Fill, Part::Border, Part::Content]),
        );
        assert_eq!(diff(&plain, &framed), whole_by_key(&plain, &framed));
        assert_eq!(diff(&framed, &plain), whole_by_key(&framed, &plain));
        let mixed = whole_by_key(&before, &list(&[("x", 7), ("a", 1), ("c", 9), ("e", 5), ("y", 8)]));
        let reported: Vec<(&str, ChangeKind)> = mixed.changes.iter().map(|c| (c.key.as_str(), c.kind)).collect();
        assert_eq!(
            reported,
            [
                ("b", ChangeKind::Removed),
                ("c", ChangeKind::Changed),
                ("d", ChangeKind::Removed),
                ("x", ChangeKind::Added),
                ("y", ChangeKind::Added),
            ]
        );
        assert_ne!(mixed.damage, Damage::Full);
        let opened = diff(&before, &cases[0]);
        assert_eq!(opened.changes.len(), 2);
        assert_eq!(
            diff(&before, &cases[3]).damage,
            Damage::Full,
            "two commands swapped places"
        );
    }

    #[test]
    fn a_differ_that_kept_the_last_list_diffs_as_reading_it_whole() {
        let command = |key: &str, x: f32, backdrop: bool| {
            let rect = Rect::new(x, 0.0, if backdrop { 40.0 } else { 10.0 }, 10.0);
            let op = if backdrop {
                crate::op::Op::Backdrop {
                    rect,
                    radii: crate::Radii::ZERO,
                    blur: 4.0,
                    tint: zelazo_theme::Color::rgb(255, 255, 255),
                }
            } else {
                crate::op::Op::Fill {
                    rect,
                    radii: crate::Radii::ZERO,
                    color: zelazo_theme::Color::rgb(1, 0, 0),
                }
            };
            Arc::new(Command::new(NodeKey::new(key), Part::Fill, None, op))
        };
        let (under, panel, far) = (
            command("u", 0.0, false),
            command("p", 5.0, true),
            command("f", 200.0, false),
        );
        let moved = command("u", 3.0, false);
        let list = |commands: &[&Arc<Command>]| DisplayList {
            commands: commands.iter().map(|command| Arc::clone(command)).collect(),
        };
        let frames = [
            list(&[&under, &far]),
            list(&[&under, &panel, &far]),
            list(&[&moved, &panel, &far]),
            list(&[&under, &panel, &far]),
            list(&[&moved, &far]),
            list(&[&under, &far]),
            list(&[&under, &panel]),
            list(&[&moved, &panel]),
        ];
        let mut differ = Differ::default();
        for pair in frames.windows(2) {
            let [before, after] = pair else { continue };
            let kept = differ.diff(before, after, &NoInk);
            assert_eq!(kept, diff(before, after));
            if after.commands.iter().any(|command| Arc::ptr_eq(command, &panel)) && !kept.changes.is_empty() {
                assert!(
                    matches!(&kept.damage, Damage::Regions(regions) if regions.iter().any(|region| region.x <= 5.0 && region.right() >= 45.0)),
                    "{kept:?}"
                );
            }
        }
    }
}
