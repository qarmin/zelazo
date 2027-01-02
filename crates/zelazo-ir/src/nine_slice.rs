//! A picture with borders that keep their size while the rest is stretched (CSS `border-image`, Qt `BorderImage`).

use serde::{Deserialize, Serialize};

use crate::style::Px;

/// Where a stretched run of texels begins and ends beside the middles of its first and last texel: enough that a run of
/// one texel still has a length, too little to show a color from beyond.
const SLACK: f32 = 1.0 / 512.0;

/// Cuts a picture into nine parts along its borders: the corners keep their size, the edges are stretched along the box
/// and the middle both ways, as the frame of a themed button or panel needs. The widths count in units of `size`, the
/// size the picture is drawn for: the pixels of the file, or for one drawn twice as dense half of them. In a box too small
/// for its borders they shrink together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NineSlice {
    pub size: [u16; 2],
    /// Top, right, bottom and left border, in units of `size`.
    pub borders: [u16; 4],
    /// Pixels of the box a unit of `size` takes in the borders.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: Px,
}

const fn one() -> Px {
    Px(1.0)
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands over a reference"
)]
fn is_one(scale: &Px) -> bool {
    *scale == one()
}

/// One of the parts of a [`NineSlice`] in its box; rectangles are `[x, y, width, height]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// The whole pixels it covers.
    pub area: [f32; 4],
    /// Where the whole picture lies for the right part of it to be in `area`.
    pub picture: [f32; 4],
}

/// A run of pixels along one axis, and the start and length of the whole picture that puts the right texels there.
#[derive(Clone, Copy)]
struct Run {
    pixels: (f32, f32),
    picture: (f32, f32),
}

/// One axis of the picture: its units, the borders at its start and end, and how many texels it has.
#[derive(Clone, Copy)]
struct Axis {
    units: f32,
    borders: (f32, f32),
    texels: f32,
    smooth: bool,
}

impl NineSlice {
    /// A picture `width` by `height` with the same border on every side.
    pub const fn new(width: u16, height: u16, border: u16) -> Self {
        Self {
            size: [width, height],
            borders: [border; 4],
            scale: one(),
        }
    }

    /// Top, right, bottom and left border.
    #[must_use]
    pub const fn borders(mut self, borders: [u16; 4]) -> Self {
        self.borders = borders;
        self
    }

    /// The borders `factor` times as wide in the box.
    #[must_use]
    pub fn scaled(mut self, factor: f32) -> Self {
        self.scale = Px(self.scale.0 * factor);
        self
    }

    /// Everything that tells two apart, for a digest.
    pub fn bits(self) -> [u64; 2] {
        let pack = |high: u16, low: u16| u64::from(high) << 16 | u64::from(low);
        let [width, height] = self.size;
        let [top, right, bottom, left] = self.borders;
        [
            pack(top, right) << 32 | pack(bottom, left),
            pack(width, height) << 32 | u64::from(self.scale.0.to_bits()),
        ]
    }

    /// Pixels a unit takes in a box `width` by `height`: `scale`, or less where the borders would not fit.
    fn unit(self, width: f32, height: f32) -> f32 {
        let [top, right, bottom, left] = self.borders.map(f32::from);
        let scale = if self.scale.0.is_finite() {
            self.scale.0.max(0.0)
        } else {
            1.0
        };
        let share = |length: f32, borders: f32| {
            if borders > 0.0 {
                length.max(0.0) / borders
            } else {
                f32::INFINITY
            }
        };
        scale.min(share(width, left + right)).min(share(height, top + bottom))
    }

    /// The size the whole picture has at the scale of its borders in a box `width` by `height`.
    pub fn drawn(self, width: f32, height: f32) -> (f32, f32) {
        let unit = self.unit(width, height);
        let [units_across, units_down] = self.size.map(f32::from);
        (units_across * unit, units_down * unit)
    }

    /// The parts that show something in the box `rect` of a picture with `texels`, which are not read beyond the cuts
    /// where a part is stretched and `smooth` blends between them. None for a picture or a box without a size.
    pub fn pieces(
        self,
        [x, y, width, height]: [f32; 4],
        texels: (u32, u32),
        smooth: bool,
    ) -> impl Iterator<Item = Piece> {
        let unit = self.unit(width, height);
        let [top, right, bottom, left] = self.borders.map(f32::from);
        let [units_across, units_down] = self.size.map(f32::from);
        let across = Axis {
            units: units_across,
            borders: (left, right),
            texels: texels.0 as f32,
            smooth,
        };
        let down = Axis {
            units: units_down,
            borders: (top, bottom),
            texels: texels.1 as f32,
            smooth,
        };
        let (columns, rows) = (across.runs(x, width, unit), down.runs(y, height, unit));
        rows.into_iter().flatten().flat_map(move |row| {
            columns.into_iter().flatten().map(move |column| Piece {
                area: [column.pixels.0, row.pixels.0, column.pixels.1, row.pixels.1],
                picture: [column.picture.0, row.picture.0, column.picture.1, row.picture.1],
            })
        })
    }
}

fn whole(edge: f32) -> f32 {
    (edge + 0.5).floor()
}

impl Axis {
    /// The first border, the middle and the last border in a box from `start` on; `None` where a part has no pixels.
    fn runs(self, start: f32, length: f32, unit: f32) -> [Option<Run>; 3] {
        let usable = self.units > 0.0 && self.texels > 0.0 && length > 0.0 && (start + length).is_finite();
        if !usable {
            return [None; 3];
        }
        let end = start + length;
        let first_cut = self.borders.0.min(self.units);
        let last_cut = (self.units - self.borders.1).max(first_cut);
        let first = whole(start + self.borders.0 * unit).min(whole(end));
        let last = whole(end - self.borders.1 * unit).max(first).min(whole(end));
        let texel = |units: f32| units * self.texels / self.units;
        [
            self.run((whole(start), first), (0.0, texel(first_cut)), false),
            self.run((first, last), (texel(first_cut), texel(last_cut)), true),
            self.run((last, whole(end)), (texel(last_cut), self.texels), false),
        ]
    }

    /// The texels of `from` in the pixels of `to`. The middle is stretched from the middle of its first texel to that of
    /// its last one, so a smooth picture never shows a border smeared over it.
    fn run(self, to: (f32, f32), from: (f32, f32), is_middle: bool) -> Option<Run> {
        let pixels = to.1 - to.0;
        if pixels <= 0.0 {
            return None;
        }
        let inset = if self.smooth && is_middle && (from.1 - from.0 - pixels).abs() > SLACK {
            let (low, high) = (from.0.ceil() + 0.5, from.1.floor() - 0.5);
            (low.min(high), high.max(low))
        } else {
            from
        };
        let (low, high) = if inset.1 - inset.0 < 2.0 * SLACK {
            let middle = f32::midpoint(inset.0, inset.1);
            (middle - SLACK, middle + SLACK)
        } else {
            inset
        };
        let scale = pixels / (high - low);
        Some(Run {
            pixels: (to.0, pixels),
            picture: (low.mul_add(-scale, to.0), self.texels * scale),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: NineSlice = NineSlice::new(32, 16, 4);

    fn pieces(slice: NineSlice, rect: [f32; 4], texels: (u32, u32)) -> Vec<Piece> {
        slice.pieces(rect, texels, true).collect()
    }

    /// The texels at the first and the last pixel edge of a piece, across.
    fn read(piece: &Piece, texels: f32) -> (f32, f32) {
        let at = |x: f32| (x - piece.picture[0]) / piece.picture[2] * texels;
        (at(piece.area[0]), at(piece.area[0] + piece.area[2]))
    }

    #[test]
    fn corners_keep_their_size_and_the_rest_fills_the_box() {
        let found = pieces(FRAME, [10.0, 20.0, 100.0, 50.0], (32, 16));
        let areas: Vec<_> = found.iter().map(|piece| piece.area).collect();
        assert_eq!(areas.len(), 9);
        assert_eq!(areas[0], [10.0, 20.0, 4.0, 4.0]);
        assert_eq!(areas[4], [14.0, 24.0, 92.0, 42.0]);
        assert_eq!(areas[8], [106.0, 66.0, 4.0, 4.0]);
        assert_eq!(found[0].picture, [10.0, 20.0, 32.0, 16.0], "a corner at its own size");
        assert_eq!(found[8].picture, [78.0, 54.0, 32.0, 16.0]);
    }

    #[test]
    fn a_stretched_middle_reads_no_texel_of_the_borders() {
        let middle = pieces(FRAME, [0.0, 0.0, 300.0, 50.0], (32, 16))[4];
        let (first, last) = read(&middle, 32.0);
        assert!(
            (first - 4.5).abs() < 0.01 && (last - 27.5).abs() < 0.01,
            "{first} {last}"
        );
        let thin = NineSlice::new(9, 9, 4);
        let (first, last) = read(&pieces(thin, [0.0, 0.0, 300.0, 50.0], (9, 9))[4], 9.0);
        assert!(
            (first - 4.5).abs() < 0.01 && (last - 4.5).abs() < 0.01,
            "one texel: {first} {last}"
        );
    }

    #[test]
    fn the_parts_meet_on_whole_pixels_at_any_scale() {
        for scale in [0.5, 1.0, 1.25, 1.5, 2.0, 3.7] {
            let found = pieces(FRAME.scaled(scale), [3.3, 7.6, 90.5, 61.2], (64, 32));
            let covered: f32 = found.iter().map(|piece| piece.area[2] * piece.area[3]).sum();
            assert_eq!(covered, 91.0 * 61.0, "{scale}");
            assert!(
                found
                    .iter()
                    .flat_map(|piece| piece.area)
                    .all(|edge| edge.fract() == 0.0)
            );
        }
    }

    #[test]
    fn borders_shrink_together_in_a_small_box_and_no_size_shows_nothing() {
        let found = pieces(FRAME, [0.0, 0.0, 40.0, 4.0], (32, 16));
        assert_eq!(found[0].area, [0.0, 0.0, 2.0, 2.0]);
        assert_eq!(found.len(), 6, "no middle row");
        assert_eq!(FRAME.drawn(40.0, 4.0), (16.0, 8.0));
        assert!(pieces(FRAME, [0.0, 0.0, 0.0, 4.0], (32, 16)).is_empty());
        assert!(pieces(NineSlice::new(0, 0, 4), [0.0, 0.0, 9.0, 9.0], (32, 16)).is_empty());
        assert!(pieces(FRAME, [0.0, 0.0, f32::NAN, 4.0], (32, 16)).is_empty());
    }

    #[test]
    fn borders_wider_than_the_picture_leave_every_number_finite() {
        for border in [16, 400] {
            for piece in pieces(NineSlice::new(32, 32, border), [0.0, 0.0, 2000.0, 1000.0], (32, 32)) {
                assert!(piece.picture.iter().all(|edge| edge.is_finite()), "{piece:?}");
                assert!(piece.picture[2] > 0.0 && piece.picture[3] > 0.0, "{piece:?}");
            }
        }
    }

    #[test]
    fn it_reads_back_as_it_was_written() {
        let json = serde_json::to_string(&FRAME).unwrap();
        assert_eq!(json, r#"{"size":[32,16],"borders":[4,4,4,4]}"#);
        let doubled = FRAME.scaled(2.0);
        for slice in [FRAME, doubled] {
            let json = serde_json::to_string(&slice).unwrap();
            assert_eq!(serde_json::from_str::<NineSlice>(&json).unwrap(), slice);
        }
        assert_ne!(FRAME.bits(), doubled.bits());
    }
}
