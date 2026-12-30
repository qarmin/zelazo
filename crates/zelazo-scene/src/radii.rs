use serde::{Deserialize, Deserializer, Serialize, Serializer};
use zelazo_layout::Rect;

use crate::fingerprint::Fingerprint;

/// The radius of each corner of a box in pixels, clockwise from the top left (CSS `border-radius`). In a display
/// list one number when all four are the same, else the four.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radii {
    pub top_left: f32,
    pub top_right: f32,
    pub bottom_right: f32,
    pub bottom_left: f32,
}

impl Radii {
    pub const ZERO: Self = Self::all(0.0);

    pub const fn all(radius: f32) -> Self {
        Self::new([radius; 4])
    }

    /// Clockwise from the top left.
    pub const fn new([top_left, top_right, bottom_right, bottom_left]: [f32; 4]) -> Self {
        Self {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }

    /// The rounder of the two at every corner.
    #[must_use]
    pub fn max(self, other: Self) -> Self {
        Self {
            top_left: self.top_left.max(other.top_left),
            top_right: self.top_right.max(other.top_right),
            bottom_right: self.bottom_right.max(other.bottom_right),
            bottom_left: self.bottom_left.max(other.bottom_left),
        }
    }

    /// `radius` on the corners `rounds` marks, clockwise from the top left; the others square.
    pub fn only(radius: f32, rounds: [bool; 4]) -> Self {
        let [top_left, top_right, bottom_right, bottom_left] = rounds;
        let pick = |rounds: bool| if rounds { radius } else { 0.0 };
        Self::new([pick(top_left), pick(top_right), pick(bottom_right), pick(bottom_left)])
    }

    /// Clockwise from the top left.
    pub const fn array(self) -> [f32; 4] {
        [self.top_left, self.top_right, self.bottom_right, self.bottom_left]
    }

    pub fn map(self, change: impl Fn(f32) -> f32) -> Self {
        Self::new(self.array().map(change))
    }

    /// Every corner square.
    pub fn is_square(self) -> bool {
        self.array().iter().all(|&radius| radius <= 0.0)
    }

    /// The one radius of all four corners, when they have one.
    pub fn uniform(self) -> Option<f32> {
        let [first, rest @ ..] = self.array();
        rest.iter()
            .all(|radius| radius.to_bits() == first.to_bits())
            .then_some(first)
    }

    /// Each rounded corner `by` further out (a focus ring, a shadow's spread); a square one stays square.
    pub fn grown(self, by: f32) -> Self {
        self.map(|radius| if radius > 0.0 { (radius + by).max(0.0) } else { radius })
    }

    /// Scaled down together where two corners of one side would overlap, as CSS does; four equal radii are left as
    /// they are, every renderer cuts those at half the shorter side.
    pub fn fitted(self, rect: Rect) -> Self {
        if self.uniform().is_some() {
            return self;
        }
        let [top_left, top_right, bottom_right, bottom_left] = self.array().map(|radius| radius.max(0.0));
        let room = |side: f32, sum: f32| if sum > side { side / sum } else { 1.0 };
        let scale = room(rect.width, top_left + top_right)
            .min(room(rect.width, bottom_left + bottom_right))
            .min(room(rect.height, top_left + bottom_left))
            .min(room(rect.height, top_right + bottom_right));
        Self::new([top_left, top_right, bottom_right, bottom_left].map(|radius| radius * scale))
    }

    /// Four equal radii hash as a radius always has, and so do a radius and square corners.
    pub(crate) fn fingerprint(self, hasher: &mut Fingerprint) {
        let largest = self.array().into_iter().fold(0.0, f32::max);
        let corners = self.array();
        let square_bits = corners
            .iter()
            .enumerate()
            .fold(0_u8, |bits, (index, &radius)| bits | u8::from(radius <= 0.0) << index);
        if corners
            .iter()
            .all(|&radius| radius <= 0.0 || radius.to_bits() == largest.to_bits())
        {
            hasher.float(largest).tag(if largest > 0.0 { square_bits } else { 0 });
        } else {
            hasher.float(largest).tag(16);
            for radius in corners {
                hasher.float(radius);
            }
        }
    }
}

impl Serialize for Radii {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.uniform() {
            Some(radius) => radius.serialize(serializer),
            None => self.array().serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Radii {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            All(f32),
            Each([f32; 4]),
        }
        Ok(match Repr::deserialize(deserializer)? {
            Repr::All(radius) => Self::all(radius),
            Repr::Each(radii) => Self::new(radii),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radii_fit_their_box_and_read_back_as_one_number_or_four() {
        let rect = Rect::new(0.0, 0.0, 40.0, 40.0);
        assert_eq!(Radii::all(99.0).fitted(rect), Radii::all(99.0));
        assert_eq!(
            Radii::new([30.0, 10.0, 0.0, 0.0]).fitted(rect),
            Radii::new([30.0, 10.0, 0.0, 0.0])
        );
        assert_eq!(
            Radii::new([30.0, 30.0, 0.0, 10.0]).fitted(rect),
            Radii::new([20.0, 20.0, 0.0, 10.0 * (40.0 / 60.0)])
        );
        assert_eq!(serde_json::to_string(&Radii::all(6.0)).unwrap(), "6.0");
        let each = Radii::new([12.0, 12.0, 4.0, 4.0]);
        assert_eq!(serde_json::to_string(&each).unwrap(), "[12.0,12.0,4.0,4.0]");
        assert_eq!(serde_json::from_str::<Radii>("[12.0,12.0,4.0,4.0]").unwrap(), each);
        assert_eq!(
            Radii::new([4.0, 0.0, 0.0, 4.0]).grown(2.0),
            Radii::new([6.0, 0.0, 0.0, 6.0])
        );
    }

    #[test]
    fn a_radius_with_square_corners_hashes_as_it_did_before_four_radii() {
        let hash = |radii: Radii| {
            let mut hasher = Fingerprint::new();
            radii.fingerprint(&mut hasher);
            hasher.finish()
        };
        let old = |radius: f32, square: u8| {
            let mut hasher = Fingerprint::new();
            hasher.float(radius).tag(square);
            hasher.finish()
        };
        assert_eq!(hash(Radii::all(6.0)), old(6.0, 0));
        assert_eq!(hash(Radii::new([6.0, 0.0, 0.0, 6.0])), old(6.0, 0b0110));
        assert_ne!(hash(Radii::new([6.0, 4.0, 4.0, 6.0])), hash(Radii::all(6.0)));
    }
}
