/// xorshift64: the same seed gives the same steps on every machine.
pub(crate) struct Random(u64);

impl Random {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub(crate) fn below(&mut self, bound: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u32::try_from(self.0 % u64::from(bound.max(1))).unwrap_or(0)
    }

    pub(crate) fn pick<T: Copy>(&mut self, of: &[T]) -> Option<T> {
        let index = self.below(u32::try_from(of.len()).unwrap_or(u32::MAX));
        of.get(usize::try_from(index).ok()?).copied()
    }

    pub(crate) fn point(&mut self, (width, height): (u32, u32)) -> (f32, f32) {
        (self.below(width) as f32, self.below(height) as f32)
    }

    /// An index drawn with the chance of each entry proportional to its weight; `None` when all weigh nothing.
    pub(crate) fn weighted(&mut self, weights: &[u32]) -> Option<usize> {
        let total: u64 = weights.iter().map(|&weight| u64::from(weight)).sum();
        let total = u32::try_from(total).ok().filter(|&total| total > 0)?;
        let mut left = self.below(total);
        weights.iter().position(|&weight| {
            if left < weight {
                return true;
            }
            left -= weight;
            false
        })
    }
}
