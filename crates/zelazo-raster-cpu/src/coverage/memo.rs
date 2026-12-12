const SLOTS: usize = 256;

#[derive(Clone, Copy)]
struct Slot {
    key: u64,
    result: [u8; 4],
}

/// Remembers the result of blending one paint over a destination pixel at one coverage, so the repeated pixel and
/// coverage pairs of a gradient edge or a flat background cost a lookup; a result always equals the computation.
pub(super) struct Memo {
    paint: [u32; 4],
    slots: Box<[Option<Slot>; SLOTS]>,
}

impl Default for Memo {
    fn default() -> Self {
        Self {
            paint: [0; 4],
            slots: Box::new([None; SLOTS]),
        }
    }
}

impl Memo {
    /// Drops the remembered results when the paint changes.
    pub(super) fn paint(&mut self, paint: [u32; 4]) {
        if self.paint != paint {
            self.paint = paint;
            self.slots.fill(None);
        }
    }

    pub(super) fn blend(&mut self, pixel: &mut [u8; 4], alpha: u8, compute: impl FnOnce(&mut [u8; 4])) {
        let key = u64::from(u32::from_ne_bytes(*pixel)) << 8 | u64::from(alpha);
        let index = (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 56) as usize;
        let Some(entry) = self.slots.get_mut(index) else {
            compute(pixel);
            return;
        };
        if let Some(slot) = *entry
            && slot.key == key
        {
            *pixel = slot.result;
            return;
        }
        compute(pixel);
        *entry = Some(Slot { key, result: *pixel });
    }
}
