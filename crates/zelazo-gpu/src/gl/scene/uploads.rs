use crate::scene::MAX_UPLOADS;
use crate::scene::instances::kept::Changed;

/// The pieces of the quads to send, as (first, end): each changed run, or one piece from the first to the last when
/// there are many.
pub(super) fn uploads(changed: &Changed, quads: usize) -> Vec<(usize, usize)> {
    match changed {
        Changed::All => vec![(0, quads)],
        Changed::Ranges(ranges) if ranges.len() <= MAX_UPLOADS => ranges
            .iter()
            .map(|range| (range.start as usize, (range.end as usize).min(quads)))
            .collect(),
        Changed::Ranges(ranges) => {
            let first = ranges.first().map_or(0, |range| range.start as usize);
            let last = ranges.last().map_or(0, |range| range.end as usize);
            vec![(first, last.min(quads))]
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::*;

    #[test]
    fn changed_runs_go_one_by_one_until_there_are_too_many() {
        assert_eq!(uploads(&Changed::All, 5), [(0, 5)]);
        assert_eq!(uploads(&Changed::Ranges(vec![1..2, 4..9]), 6), [(1, 2), (4, 6)]);
        assert_eq!(uploads(&Changed::Ranges(Vec::new()), 6), []);
        let many: Vec<Range<u32>> = (0..=MAX_UPLOADS as u32).map(|at| at * 2..at * 2 + 1).collect();
        assert_eq!(uploads(&Changed::Ranges(many), 1000), [(0, MAX_UPLOADS * 2 + 1)]);
    }
}
