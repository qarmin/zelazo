//! Searching lists of flags, such as the marks of changed nodes, faster than one flag at a time.

const LANES: usize = 64;

/// The indices of the `true`s of `list`, in order; runs of 64 `false`s are passed over at once.
#[inline]
pub fn set_indices(list: &[bool]) -> impl Iterator<Item = usize> + '_ {
    list.chunks(LANES)
        .enumerate()
        .filter(|(_, lanes)| any(lanes))
        .flat_map(|(chunk, lanes)| {
            let set = lanes.iter().enumerate().filter(|(_, set)| **set);
            set.map(move |(lane, _)| chunk * LANES + lane)
        })
}

/// The first `true` of `list`, or its length.
pub(crate) fn first_true(list: &[bool]) -> usize {
    // A changed node tends to have changed neighbours: the next one is looked at before whole runs.
    if list.first() == Some(&true) {
        return 0;
    }
    let mut passed = 0;
    for lanes in list.chunks(LANES) {
        if any(lanes) {
            return passed + lanes.iter().position(|&lane| lane).unwrap_or(0);
        }
        passed += lanes.len();
    }
    passed
}

/// Without stopping early, so the compiler reads the lanes many at a time.
#[inline]
fn any(lanes: &[bool]) -> bool {
    lanes.iter().fold(false, |found, &lane| found | lane)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_indices_are_the_trues_in_order_and_the_first_true_is_the_first_of_them() {
        let mut seed = 0x2545_f491_u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        for _ in 0..300 {
            let len = (next() % 400) as usize;
            let rarity = [1, 2, 5, 97, 1000][(next() % 5) as usize];
            let list: Vec<bool> = (0..len).map(|_| next() % rarity == 0).collect();
            let expected: Vec<usize> = (0..len).filter(|&index| list[index]).collect();
            assert_eq!(set_indices(&list).collect::<Vec<_>>(), expected, "{list:?}");
            assert_eq!(first_true(&list), expected.first().copied().unwrap_or(len), "{list:?}");
        }
    }
}
