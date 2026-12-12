//! Damage regions merged: rects that overlap or touch become their bounding box until none do.

use zelazo_layout::Rect;

/// Up to this many kept rects a pass compares each rect with every kept one; with more it starts again on a grid,
/// which finds the kept rects a rect may touch. Rects that mostly merge (a page changed whole) keep few.
const GRID_FROM: usize = 64;
/// Cells along each side of the grid at most.
const MAX_SIDE: usize = 64;

/// Past this many times `max` rects, rects spread over their bounds become them at once (`spread_over`).
const SPREAD_FROM: usize = 8;
/// Cells along each side of the grid `spread_over` looks at.
const SPREAD_SIDE: usize = 16;

/// Merges rects that overlap or touch until none do; too many leftovers become one bounding rect. Very many rects
/// spread over their bounds (a page of texts changed apart) become it without merging.
pub fn coalesce(rects: Vec<Rect>, max: usize) -> Vec<Rect> {
    if rects.len() > max.saturating_mul(SPREAD_FROM)
        && let Some(bounds) = spread_over(&rects)
    {
        return vec![bounds];
    }
    merge_all(rects, max)
}

/// The bounds of `rects` when they touch nine in ten cells of a coarse grid over them and their areas add up to at
/// least half of it: merging so many would end in those bounds, or in regions covering most of them.
fn spread_over(rects: &[Rect]) -> Option<Rect> {
    let bounds = rects.iter().copied().reduce(union)?;
    let area: f64 = rects
        .iter()
        .map(|rect| f64::from(rect.width) * f64::from(rect.height))
        .sum();
    if area * 2.0 < f64::from(bounds.width) * f64::from(bounds.height) {
        return None;
    }
    let grid = Grid {
        bounds,
        side: SPREAD_SIDE,
        cell: (bounds.width / SPREAD_SIDE as f32, bounds.height / SPREAD_SIDE as f32),
    };
    let mut touched = [false; SPREAD_SIDE * SPREAD_SIDE];
    for &rect in rects {
        for at in grid.cells(grid.span(rect)) {
            if let Some(cell) = touched.get_mut(at) {
                *cell = true;
            }
        }
    }
    let count = touched.iter().filter(|cell| **cell).count();
    (count * 10 >= touched.len() * 9).then_some(bounds)
}

fn merge_all(mut rects: Vec<Rect>, max: usize) -> Vec<Rect> {
    let mut merged = true;
    while merged {
        (rects, merged) = match merge_pass(&rects, GRID_FROM) {
            Some(pass) => pass,
            None => merge_pass_on_grid(rects),
        };
    }
    if rects.len() > max {
        rects.into_iter().reduce(union).into_iter().collect()
    } else {
        rects
    }
}

/// Every rect in turn joins the first kept rect it touches, or is kept itself; `None` once more than `most` are kept.
fn merge_pass(rects: &[Rect], most: usize) -> Option<(Vec<Rect>, bool)> {
    let mut merged = false;
    let mut result: Vec<Rect> = Vec::with_capacity(rects.len().min(most.saturating_add(1)));
    for &rect in rects {
        if let Some(existing) = result.iter_mut().find(|existing| touches(**existing, rect)) {
            *existing = union(*existing, rect);
            merged = true;
        } else if result.len() == most {
            return None;
        } else {
            result.push(rect);
        }
    }
    Some((result, merged))
}

/// [`merge_pass`] with the kept rects listed in the cells of a grid they cover: two rects that touch share a cell
/// (the cell of a coordinate never decreases with it), so the first kept rect a rect touches is the first among
/// those in its cells. Many small rects apart (600 boxes fading) cost about one comparison each, not one per kept
/// rect.
fn merge_pass_on_grid(rects: Vec<Rect>) -> (Vec<Rect>, bool) {
    let Some(bounds) = rects.iter().copied().reduce(union) else {
        return (rects, false);
    };
    let side = (rects.len() as f64).sqrt().ceil().clamp(1.0, MAX_SIDE as f64) as usize;
    let grid = Grid {
        bounds,
        side,
        cell: (bounds.width / side as f32, bounds.height / side as f32),
    };
    let mut cells = Cells::new(side * side, rects.len());
    // The cells each kept rect is listed in so far.
    let mut listed: Vec<[usize; 4]> = Vec::with_capacity(rects.len());
    let mut merged = false;
    let mut result: Vec<Rect> = Vec::with_capacity(rects.len());
    for rect in rects {
        let span = grid.span(rect);
        let mut first: Option<usize> = None;
        for at in grid.cells(span) {
            for index in cells.listed(at) {
                let earlier = first.is_none_or(|found| index < found);
                if earlier && result.get(index).is_some_and(|kept| touches(*kept, rect)) {
                    first = Some(index);
                }
            }
        }
        let (index, grown, before) = match first.and_then(|index| Some((index, *result.get(index)?))) {
            Some((index, kept)) => {
                merged = true;
                (index, union(kept, rect), listed.get(index).copied())
            }
            None => {
                result.push(rect);
                listed.push(span);
                (result.len() - 1, rect, None)
            }
        };
        if let Some(kept) = result.get_mut(index) {
            *kept = grown;
        }
        // Listed in the cells it reaches now that it was not listed in yet: a rect that grows a little at a time
        // across the whole grid is listed in every cell once, not once per step.
        let now = grid.span(grown);
        for at in grid.cells_outside(now, before) {
            cells.list(at, index);
        }
        if let Some(span) = listed.get_mut(index) {
            *span = now;
        }
    }
    (result, merged)
}

/// The kept rects listed in each cell, as lists linked through one array: a cell costs no allocation of its own.
struct Cells {
    /// Per cell, its last entry; `NONE` for none.
    last: Vec<u32>,
    /// Per entry, the rect and the entry listed before it in the same cell.
    entries: Vec<(u32, u32)>,
}

const NONE: u32 = u32::MAX;

impl Cells {
    fn new(cells: usize, rects: usize) -> Self {
        Self {
            last: vec![NONE; cells],
            entries: Vec::with_capacity(rects * 2),
        }
    }

    fn list(&mut self, cell: usize, rect: usize) {
        let (Some(last), Ok(rect), Ok(entry)) = (
            self.last.get_mut(cell),
            u32::try_from(rect),
            u32::try_from(self.entries.len()),
        ) else {
            return;
        };
        self.entries.push((rect, *last));
        *last = entry;
    }

    fn listed(&self, cell: usize) -> impl Iterator<Item = usize> + '_ {
        let mut at = self.last.get(cell).copied().unwrap_or(NONE);
        std::iter::from_fn(move || {
            let (rect, before) = *self.entries.get(usize::try_from(at).ok()?)?;
            at = before;
            Some(rect as usize)
        })
    }
}

struct Grid {
    bounds: Rect,
    side: usize,
    cell: (f32, f32),
}

impl Grid {
    /// The first and last column and row of the cells `rect` covers, edges included.
    fn span(&self, rect: Rect) -> [usize; 4] {
        let at = |value: f32, origin: f32, size: f32| {
            if size > 0.0 {
                (((value - origin) / size).max(0.0) as usize).min(self.side - 1)
            } else {
                0
            }
        };
        let (width, height) = self.cell;
        [
            at(rect.x, self.bounds.x, width),
            at(rect.right(), self.bounds.x, width),
            at(rect.y, self.bounds.y, height),
            at(rect.bottom(), self.bounds.y, height),
        ]
    }

    fn cells(&self, [left, right, top, bottom]: [usize; 4]) -> impl Iterator<Item = usize> + '_ {
        (top..=bottom).flat_map(move |row| (left..=right).map(move |column| row * self.side + column))
    }

    /// The cells of `span` that are not in `inner` (all of them without it), row by row.
    fn cells_outside(&self, span: [usize; 4], inner: Option<[usize; 4]>) -> impl Iterator<Item = usize> + '_ {
        let [left, right, top, bottom] = span;
        (top..=bottom).flat_map(move |row| {
            let skipped = inner
                .filter(|[_, _, inner_top, inner_bottom]| (*inner_top..=*inner_bottom).contains(&row))
                .map(|[inner_left, inner_right, _, _]| (inner_left, inner_right));
            let (gap, after) = skipped.map_or((right + 1, right + 1), |(inner_left, inner_right)| {
                (inner_left, inner_right + 1)
            });
            (left..gap)
                .chain(after..=right)
                .map(move |column| row * self.side + column)
        })
    }
}

fn touches(a: Rect, b: Rect) -> bool {
    a.x <= b.right() && b.x <= a.right() && a.y <= b.bottom() && b.y <= a.bottom()
}

fn union(a: Rect, b: Rect) -> Rect {
    let (left, top) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(
        left,
        top,
        a.right().max(b.right()) - left,
        a.bottom().max(b.bottom()) - top,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The merging that compares every pair in every pass.
    fn every_pair(mut rects: Vec<Rect>, max: usize) -> Vec<Rect> {
        let mut merged = true;
        while merged {
            (rects, merged) = merge_pass(&rects, usize::MAX).unwrap_or_default();
        }
        if rects.len() > max {
            rects.into_iter().reduce(union).into_iter().collect()
        } else {
            rects
        }
    }

    #[test]
    fn the_grid_merges_exactly_as_comparing_every_pair_does() {
        let mut seed = 0x0bad_5eed_u32;
        let mut next = move |limit: f32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32 * limit
        };
        for case in 0..200 {
            let count = 64 + case * 3;
            let spread = 200.0 + next(2000.0);
            let size = 1.0 + next(60.0);
            let rects: Vec<Rect> = (0..count)
                .map(|index| {
                    // Some on a lattice so that edges meet exactly, some anywhere.
                    if index % 3 == 0 {
                        let (column, row) = ((index % 17) as f32, (index / 17) as f32);
                        Rect::new(column * 20.0, row * 20.0, 20.0, 20.0 - (index % 2) as f32)
                    } else {
                        Rect::new(next(spread), next(spread), next(size), next(size))
                    }
                })
                .collect();
            assert_eq!(
                Some(merge_pass_on_grid(rects.clone())),
                merge_pass(&rects, usize::MAX),
                "one pass, case {case}"
            );
            for max in [8, 32, 10_000] {
                assert_eq!(
                    merge_all(rects.clone(), max),
                    every_pair(rects.clone(), max),
                    "case {case}, max {max}"
                );
            }
        }
    }

    #[test]
    fn many_rects_spread_over_their_bounds_become_them_without_merging() {
        let wall: Vec<Rect> = (0..2000)
            .map(|index| Rect::new((index % 40) as f32 * 40.0, (index / 40) as f32 * 18.0, 36.0, 14.0))
            .collect();
        let bounds = Rect::new(0.0, 0.0, 39.0 * 40.0 + 36.0, 49.0 * 18.0 + 14.0);
        assert_eq!(spread_over(&wall), Some(bounds));
        assert_eq!(coalesce(wall.clone(), 32), vec![bounds]);
        assert_eq!(merge_all(wall, 32), vec![bounds], "what merging them would give");

        let corners: Vec<Rect> = (0..600)
            .map(|index| {
                let x = if index % 2 == 0 { 0.0 } else { 1500.0 };
                Rect::new(x + (index % 10) as f32, (index % 7) as f32, 30.0, 30.0)
            })
            .collect();
        assert_eq!(spread_over(&corners), None, "two clusters far apart");
        assert_eq!(coalesce(corners, 32).len(), 2);

        let lines: Vec<Rect> = (0..640)
            .map(|index| Rect::new((index % 20) as f32 * 50.0, (index / 20) as f32 * 30.0, 50.0, 2.0))
            .collect();
        assert_eq!(spread_over(&lines), None, "thin lines cover little of their bounds");
        assert_eq!(coalesce(lines, 32).len(), 32);
    }
}
