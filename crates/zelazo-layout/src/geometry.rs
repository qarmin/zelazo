use serde::{Deserialize, Serialize};

/// Extent used for the axis a clip does not restrict; large enough to contain any window, small enough to stay exact.
pub const UNBOUNDED: f32 = f32::MAX / 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    pub fn right(self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    pub fn center(self) -> Point {
        Point {
            x: self.x + self.width / 2.0,
            y: self.y + self.height / 2.0,
        }
    }

    pub fn contains(self, point: Point) -> bool {
        point.x >= self.x && point.x < self.right() && point.y >= self.y && point.y < self.bottom()
    }

    pub fn intersect(self, other: Self) -> Option<Self> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        let result = Self::new(left, top, right - left, bottom - top);
        (!result.is_empty()).then_some(result)
    }

    /// This clip with the sides of `window` along an axis it does not restrict, for whoever reads the numbers.
    #[must_use]
    pub fn told_within(self, window: Self) -> Self {
        let mut told = self;
        if self.width >= UNBOUNDED {
            (told.x, told.width) = (window.x, window.width);
        }
        if self.height >= UNBOUNDED {
            (told.y, told.height) = (window.y, window.height);
        }
        told
    }

    pub fn translated(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }
}

/// `f64::round` (halves away from zero, the sign of zero kept) without the library call it is on a CPU with no
/// rounding instruction (ARMv7): a conversion to `i32` truncates, and the rest decides.
pub(crate) fn round(value: f64) -> f64 {
    if value.abs() < f64::from(i32::MAX) {
        let truncated = f64::from(value as i32);
        // Exact: below 2^31 the fraction is what the mantissa holds beyond the whole part.
        let rest = value - truncated;
        let rounded = if rest >= 0.5 {
            truncated + 1.0
        } else if rest <= -0.5 {
            truncated - 1.0
        } else {
            truncated
        };
        rounded.copysign(value)
    } else {
        value.round()
    }
}

/// `f32::round` as `round` does it.
pub(crate) fn round_f32(value: f32) -> f32 {
    round(f64::from(value)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_is_half_open() {
        let rect = Rect::new(10.0, 10.0, 20.0, 5.0);
        assert!(rect.contains(Point { x: 10.0, y: 10.0 }));
        assert!(rect.contains(Point { x: 29.9, y: 14.9 }));
        assert!(!rect.contains(Point { x: 30.0, y: 12.0 }));
        assert!(!rect.contains(Point { x: 12.0, y: 15.0 }));
    }

    #[test]
    fn intersection_of_disjoint_or_touching_rects_is_none() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(
            a.intersect(Rect::new(5.0, 5.0, 10.0, 10.0)),
            Some(Rect::new(5.0, 5.0, 5.0, 5.0))
        );
        assert_eq!(a.intersect(Rect::new(10.0, 0.0, 5.0, 5.0)), None);
        assert_eq!(a.intersect(Rect::new(20.0, 20.0, 1.0, 1.0)), None);
    }

    #[test]
    fn unbounded_clip_keeps_the_other_rect_intact() {
        let wide = Rect::new(-UNBOUNDED / 2.0, 0.0, UNBOUNDED, 10.0);
        assert_eq!(
            wide.intersect(Rect::new(3.0, 2.0, 100.0, 50.0)),
            Some(Rect::new(3.0, 2.0, 100.0, 8.0))
        );
    }

    #[test]
    fn helpers() {
        let rect = Rect::new(1.0, 2.0, 3.0, 4.0);
        assert_eq!((rect.right(), rect.bottom()), (4.0, 6.0));
        assert_eq!(rect.center(), Point { x: 2.5, y: 4.0 });
        assert_eq!(rect.translated(1.0, 1.0), Rect::new(2.0, 3.0, 3.0, 4.0));
        assert!(Rect::new(0.0, 0.0, 0.0, 5.0).is_empty());
    }

    #[test]
    fn round_is_the_standard_one() {
        let mut values = vec![
            0.0,
            -0.0,
            0.5,
            -0.5,
            1.5,
            -1.5,
            2.5,
            -2.5,
            0.499_999_999_999_999_94,
            -0.499_999_999_999_999_94,
            4_503_599_627_370_495.5,
            2_147_483_646.5,
            2_147_483_647.5,
            -2_147_483_648.5,
            1e300,
            -1e300,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MIN_POSITIVE,
        ];
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        for _ in 0..100_000 {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let unit = (state >> 11) as f64 / (1_u64 << 53) as f64;
            values.push((unit - 0.5) * 20_000.0);
            values.push(f64::from_bits(state));
        }
        for value in values {
            let (ours, std) = (round(value), value.round());
            assert!(
                ours.to_bits() == std.to_bits() || (ours.is_nan() && std.is_nan()),
                "{value:e}: {ours} {std}"
            );
            let single = value as f32;
            let (ours, std) = (round_f32(single), single.round());
            assert!(
                ours.to_bits() == std.to_bits() || (ours.is_nan() && std.is_nan()),
                "{single:e}: {ours} {std}"
            );
        }
    }
}
