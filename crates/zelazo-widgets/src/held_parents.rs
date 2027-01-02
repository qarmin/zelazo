//! The open parents of the rows at the top of a tree, which stay there while the rows inside them go by.

use zelazo_behavior::{clamp_offset, ensure_visible};

use crate::tree_state::TreeRow;

/// How much of the height of a tree its parents may take.
const MOST_OF_HEIGHT: f64 = 0.5;

/// How high the rows of a tree are, all alike, and what shows of them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowsInView {
    pub row: f64,
    pub count: usize,
    pub viewport: f64,
}

impl RowsInView {
    fn content(self) -> f64 {
        self.count as f64 * self.row
    }

    fn most_parents(self) -> usize {
        (self.viewport * MOST_OF_HEIGHT / self.row).floor() as usize
    }

    /// How high the parents over row `index` are when it is the first one under them: `levels` are the rows of a tree whose
    /// parents stay at the top.
    pub(crate) fn parents_over(self, index: usize, levels: Option<&[TreeRow]>) -> f64 {
        let depth = levels.and_then(|rows| rows.get(index)).map_or(0, |row| row.depth);
        depth.min(self.most_parents()) as f64 * self.row
    }

    /// The smallest scroll that shows row `index` whole, and under its parents.
    pub(crate) fn showing(self, offset: f64, index: usize, levels: Option<&[TreeRow]>) -> f64 {
        let parents = self.parents_over(index, levels);
        let top = index as f64 * self.row;
        ensure_visible(offset, top - parents, self.row + parents, self.content(), self.viewport)
    }
}

/// `Node::covered_above` of a row with parents this high over it in a box with this border.
pub(crate) fn covered_by(parents: f64, border: f32) -> u16 {
    if parents > 0.0 {
        (parents + f64::from(border)).ceil() as u16
    } else {
        0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HeldParent {
    pub row: usize,
    pub depth: usize,
    /// Where it stands in the content of the tree.
    pub top: f64,
}

/// The parents away from their own places, the outermost first.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HeldParents {
    parents: Vec<HeldParent>,
    row: f64,
}

impl HeldParents {
    /// Those of a tree scrolled to `offset`. The place of a parent is as far down as it is deep, and the end of its
    /// branch pushes it out from there. Finding them goes back over the rows to the outermost one.
    pub(crate) fn new(rows: &[TreeRow], view: RowsInView, offset: f64) -> Self {
        let offset = clamp_offset(offset, view.content(), view.viewport);
        let mut parents: Vec<HeldParent> = Vec::new();
        for depth in 0..view.most_parents() {
            let place = offset + depth as f64 * view.row;
            let under = (place / view.row).floor() as usize;
            let inside = parents.last().map_or(0, |parent| parent.row + 1);
            let Some(row) = open_parent(rows, inside, under, depth) else {
                break;
            };
            let ends = rows.get(under + 1).is_some_and(|next| next.depth <= depth);
            let top = if ends { under as f64 * view.row } else { place };
            if row as f64 * view.row >= top {
                break;
            }
            parents.push(HeldParent { row, depth, top });
        }
        Self { parents, row: view.row }
    }

    /// The parent over the place `y` of the content.
    pub(crate) fn at(&self, y: f64) -> Option<usize> {
        let covers = |parent: &&HeldParent| (parent.top..parent.top + self.row).contains(&y);
        self.parents.iter().find(covers).map(|parent| parent.row)
    }

    pub(crate) fn get(&self, row: usize) -> Option<&HeldParent> {
        self.parents.iter().find(|parent| parent.row == row)
    }

    pub(crate) fn len(&self) -> usize {
        self.parents.len()
    }

    /// In the order they are painted: one that is pushed out goes under those that stay.
    pub(crate) fn painted(&self) -> impl Iterator<Item = &HeldParent> {
        self.parents.iter().rev()
    }
}

/// The open row `depth` deep that row `under` is in, or is itself; it is not before row `from`.
fn open_parent(rows: &[TreeRow], from: usize, under: usize, depth: usize) -> Option<usize> {
    let row = rows.get(under)?;
    if row.depth < depth || (row.depth == depth && !row.expanded) {
        return None;
    }
    let above = rows.get(from..=under)?;
    let parent = from + above.iter().rposition(|row| row.depth <= depth)?;
    (rows.get(parent)?.depth == depth).then_some(parent)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: f64 = 10.0;

    /// A row is open when the next one is deeper.
    fn tree(depths: &[usize]) -> Vec<TreeRow> {
        let opens = |at: usize| depths.get(at + 1).is_some_and(|next| *next > depths[at]);
        let rows = depths.iter().enumerate();
        rows.map(|(at, &depth)| TreeRow {
            id: at.to_string(),
            label: String::new(),
            depth,
            has_children: opens(at),
            expanded: opens(at),
        })
        .collect()
    }

    fn view(rows: &[TreeRow]) -> RowsInView {
        RowsInView {
            row: ROW,
            count: rows.len(),
            viewport: 60.0,
        }
    }

    fn held(rows: &[TreeRow], offset: f64) -> Vec<(usize, f64)> {
        let held = HeldParents::new(rows, view(rows), offset);
        held.parents.iter().map(|parent| (parent.row, parent.top)).collect()
    }

    #[test]
    fn parents_stay_one_under_the_other_until_their_branch_ends() {
        let rows = tree(&[0, 1, 2, 2, 2, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1]);
        for (offset, expected) in [
            (0.0, vec![]),
            (4.0, vec![(0, 4.0), (1, 14.0)]),
            (20.0, vec![(0, 20.0), (1, 30.0)]),
            (34.0, vec![(0, 34.0), (1, 40.0)]),
            (40.0, vec![(0, 40.0)]),
            (60.0, vec![(0, 60.0)]),
            (63.0, vec![(0, 60.0)]),
            (70.0, vec![]),
            (75.0, vec![(7, 75.0)]),
            (900.0, vec![(7, 100.0)]),
        ] {
            assert_eq!(held(&rows, offset), expected, "{offset}");
        }
    }

    #[test]
    fn half_of_the_tree_at_the_most_is_parents() {
        let deep: Vec<usize> = (0..40).collect();
        assert_eq!(held(&tree(&deep), 200.0), [(0, 200.0), (1, 210.0), (2, 220.0)]);
    }

    #[test]
    fn a_row_shown_comes_out_from_under_its_parents_and_never_lies_under_one() {
        let mut seed = 7_u32;
        let mut below = |limit: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % limit
        };
        for _ in 0..300 {
            let mut depths = vec![0];
            for _ in 0..40 {
                let last = depths.last().copied().unwrap_or(0);
                depths.push(below(last + 2));
            }
            let rows = tree(&depths);
            let (view, index) = (view(&rows), below(rows.len()));
            let offset = view.showing(below(400) as f64, index, Some(&rows));
            let held = HeldParents::new(&rows, view, offset);
            let top = index as f64 * ROW;
            assert!(
                top >= offset && top + ROW <= offset + view.viewport,
                "{depths:?} {index}"
            );
            for y in [top, top + ROW - 1.0] {
                assert_eq!(held.at(y), None, "{depths:?} {index} {offset}");
            }
        }
    }

    #[test]
    fn a_held_parent_that_is_asked_for_shows_where_it_was_held() {
        let rows = tree(&[0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2]);
        let offset = view(&rows).showing(60.0, 1, Some(&rows));
        assert_eq!(offset, 0.0);
        assert_eq!(
            view(&rows).showing(60.0, 1, None),
            10.0,
            "parents that do not stay cover nothing"
        );
    }
}
