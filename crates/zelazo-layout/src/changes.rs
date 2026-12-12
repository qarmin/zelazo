//! How a tree differs from the one a frame before: found by comparing a digest of every node with the digest of
//! the node at the same place, and when the shape is another, by finding the run of nodes that came or went.

use std::hash::{Hash, Hasher};

use rustc_hash::FxHasher;
use zelazo_ir::{Node, Run, Splice, TreeChanges};

use crate::engine::Flat;

/// What a node is compared by with the node at its place a frame before.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Content {
    /// A hash of the key: which node it is, whatever it shows. Only where a run of nodes came or went is told by
    /// it, so two keys with one hash cost a frame its memory and nothing else.
    key: u64,
    /// `Node::digest`: everything of its own.
    digest: u64,
    pub(crate) children: usize,
    /// Drawn away from its box (`Style::translate`, `Style::scale`).
    pub(crate) moves: bool,
}

impl Content {
    pub(crate) fn of(node: &Node) -> Self {
        let mut hasher = FxHasher::default();
        node.key.hash(&mut hasher);
        Self {
            key: hasher.finish(),
            digest: node.digest(),
            children: node.children.len(),
            moves: node.style.effects.transform.is_some(),
        }
    }
}

/// What every node of the tree seen last was, with how many of them are drawn away from their box.
#[derive(Default)]
pub(crate) struct Contents {
    list: Vec<Content>,
    moving: usize,
}

impl Contents {
    pub(crate) fn len(&self) -> usize {
        self.list.len()
    }

    pub(crate) fn get(&self, index: usize) -> Option<&Content> {
        self.list.get(index)
    }

    pub(crate) fn clear(&mut self) {
        self.list.clear();
        self.moving = 0;
    }

    pub(crate) fn moves_any(&self) -> bool {
        self.moving > 0
    }

    fn replace(&mut self, now: Vec<Content>) {
        self.moving = now.iter().filter(|content| content.moves).count();
        self.list = now;
    }

    fn set(&mut self, index: usize, now: Content) {
        if let Some(kept) = self.list.get_mut(index) {
            self.moving = self.moving + usize::from(now.moves) - usize::from(kept.moves);
            *kept = now;
        }
    }
}

/// Narrows what the caller `told` about the tree down to the nodes whose content differs from the tree seen
/// last. Marks mean the shape stayed; a tree of another shape is a splice when the two share a start and an end.
/// `read` is the content of every node of `flat` when it was found as the tree was listed.
pub(crate) fn find_changes(
    contents: &mut Contents,
    told: &TreeChanges,
    (flat, read): (&[Flat<'_>], Option<Vec<Content>>),
) -> TreeChanges {
    if told.is_none() && flat.len() == contents.len() {
        return TreeChanges::None;
    }
    let read = read.filter(|read| read.len() == flat.len());
    let all =
        |read: Option<Vec<Content>>| read.unwrap_or_else(|| flat.iter().map(|entry| Content::of(entry.node)).collect());
    if flat.len() != contents.len() {
        let now = all(read);
        let changes = spliced(&contents.list, &now).map_or(TreeChanges::All, TreeChanges::Spliced);
        contents.replace(now);
        return changes;
    }
    let marks = told.marks(flat.len());
    let (mut reshaped, mut renamed) = (false, false);
    let mut differ = Vec::new();
    let mut index = marks.next_changed(0..flat.len());
    while let (Some(entry), Some(kept)) = (flat.get(index), contents.list.get(index)) {
        let now = read
            .as_ref()
            .and_then(|read| read.get(index).copied())
            .unwrap_or_else(|| Content::of(entry.node));
        if now != *kept {
            reshaped |= now.children != kept.children;
            renamed |= now.key != kept.key;
            differ.push((index, now));
        }
        index = marks.next_changed(index + 1..flat.len());
    }
    // As many nodes as before but other ones: a window of rows that moved on by some rows.
    if renamed {
        let now = all(read);
        if let Some(splice) = spliced(&contents.list, &now).filter(|splice| splice.runs().len() == 2) {
            contents.replace(now);
            return TreeChanges::Spliced(splice);
        }
    }
    let any = !differ.is_empty();
    let mut changed = vec![false; flat.len()];
    for (index, now) in differ {
        if let Some(changed) = changed.get_mut(index) {
            contents.set(index, now);
            *changed = true;
        }
    }
    match (reshaped, any) {
        // As many nodes under other parents: a splice that replaces nothing says which nodes to look at.
        (true, _) => TreeChanges::Spliced(Splice::regrouped(changed)),
        (false, true) => TreeChanges::Nodes(changed),
        (false, false) => TreeChanges::None,
    }
}

/// The runs of `old` that gave way to runs of `now`, when the nodes before and after them are the same nodes: the
/// usual change of shape, a subtree that came or went, or a window that moved on (the rows of a virtual list, some
/// gone at one end and others come at the other). `None` when the root is another node or most of the tree is new,
/// which is then cheaper to build anew.
fn spliced(old: &[Content], now: &[Content]) -> Option<Splice> {
    let same = |(old, now): &(&Content, &Content)| old.key == now.key;
    let at = old.iter().zip(now).take_while(same).count();
    let shorter = old.len().min(now.len());
    let after = old
        .iter()
        .rev()
        .zip(now.iter().rev())
        .take(shorter - at)
        .take_while(same)
        .count();
    if at == 0 {
        return None;
    }
    let (old_run, now_run) = (old.get(at..old.len() - after)?, now.get(at..now.len() - after)?);
    let runs = moved_window(at, old_run, now_run).unwrap_or_else(|| {
        vec![Run {
            at,
            removed: old_run.len(),
            inserted: now_run.len(),
        }]
    });
    let inserted: usize = runs.iter().map(|run| run.inserted).sum();
    if inserted * 4 > now.len() * 3 {
        return None;
    }
    let mut splice = Splice::new(runs, Vec::new())?;
    splice.changed = (0..now.len())
        .map(|index| {
            let before = splice.before(index).and_then(|before| old.get(before));
            before.is_none_or(|old| Some(old) != now.get(index))
        })
        .collect();
    Some(splice)
}

/// The same nodes moved to one end of the run, as a scrolled window of rows: the old run is gone + kept and the new
/// one kept + come, or the other way round. Two runs then, one that removes and one that inserts.
fn moved_window(at: usize, old: &[Content], now: &[Content]) -> Option<Vec<Run>> {
    let keys = |contents: &[Content]| contents.iter().map(|content| content.key).collect::<Vec<_>>();
    let same_keys = |a: &[Content], b: &[Content]| a.len() == b.len() && keys(a) == keys(b);
    let (first_old, first_now) = (old.first()?, now.first()?);
    if let Some(gone) = old
        .iter()
        .position(|content| content.key == first_now.key)
        .filter(|&gone| gone > 0)
    {
        let kept = old.len() - gone;
        if kept <= now.len() && same_keys(old.get(gone..)?, now.get(..kept)?) {
            let come = now.len() - kept;
            let removed = Run {
                at,
                removed: gone,
                inserted: 0,
            };
            let inserted = Run {
                at: at + old.len(),
                removed: 0,
                inserted: come,
            };
            return Some(if come == 0 {
                vec![removed]
            } else {
                vec![removed, inserted]
            });
        }
    }
    let come = now
        .iter()
        .position(|content| content.key == first_old.key)
        .filter(|&come| come > 0)?;
    let kept = now.len() - come;
    if kept > old.len() || !same_keys(now.get(come..)?, old.get(..kept)?) {
        return None;
    }
    let gone = old.len() - kept;
    let inserted = Run {
        at,
        removed: 0,
        inserted: come,
    };
    let removed = Run {
        at: at + kept,
        removed: gone,
        inserted: 0,
    };
    Some(if gone == 0 {
        vec![inserted]
    } else {
        vec![inserted, removed]
    })
}
