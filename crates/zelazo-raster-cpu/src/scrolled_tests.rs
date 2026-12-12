use tiny_skia::{FillRule, Mask, Transform};

use super::*;

const SIDE: u32 = 2048;

/// The coverage of `path` in `mask` over `area`, read and cleared.
fn take(mask: &mut Mask, area: (i64, i64, i64, i64)) -> Vec<u8> {
    let (left, top, right, bottom) = area;
    let data = mask.data_mut();
    let mut taken = Vec::new();
    for row in top..bottom {
        for column in left..right {
            let inside = (0..i64::from(SIDE)).contains(&row) && (0..i64::from(SIDE)).contains(&column);
            let index = usize::try_from(row * i64::from(SIDE) + column).unwrap_or(usize::MAX);
            match data.get_mut(index).filter(|_| inside) {
                Some(value) => taken.push(std::mem::take(value)),
                None => taken.push(0),
            }
        }
    }
    taken
}

#[test]
fn shapes_whose_points_move_alike_on_the_grid_scan_the_same_coverage_moved() {
    let mut seed = 0x2545_f491_u32;
    let mut next = move |limit: f32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as f32 / (1 << 24) as f32 * limit
    };
    let (mut before, mut after) = (Mask::new(SIDE, SIDE).unwrap(), Mask::new(SIDE, SIDE).unwrap());
    let size = (SIDE, SIDE);
    let (mut moved, mut kept) = (0, 0);
    for case in 0..600 {
        let quarter = |value: f32| (value * 4.0).round() / 4.0;
        let rect = Rect::new(
            quarter(4.0 + next(1000.0)),
            quarter(4.0 + next(1000.0)),
            quarter(4.0 + next(300.0)),
            quarter(4.0 + next(60.0)),
        );
        let radius = if case % 3 == 0 { 9999.0 } else { quarter(next(12.0)) };
        let (dx, dy) = ((next(64.0) as i32 - 32) as f32, (next(1000.0) as i32 - 200) as f32);
        let to = rect.translated(dx, dy);
        let ring = case % 2 == 0;
        let path = |rect: Rect| {
            if ring {
                ring_corners(rect, Radii::all(radius), 1.0 + quarter(next_free(case)))
            } else {
                rounded_corners(rect, Radii::all(radius))
            }
        };
        let (from_path, to_path) = (path(rect), path(to));
        if !paths_moved((from_path.clone(), to_path.clone()), (dx, dy), size) {
            kept += 1;
            continue;
        }
        moved += 1;
        let rule = if ring { FillRule::EvenOdd } else { FillRule::Winding };
        before.fill_path(&from_path.unwrap(), rule, true, Transform::identity());
        after.fill_path(&to_path.unwrap(), rule, true, Transform::identity());
        let area = (
            rect.x.floor() as i64 - 2,
            rect.y.floor() as i64 - 2,
            rect.right().ceil() as i64 + 4,
            rect.bottom().ceil() as i64 + 4,
        );
        let shifted = (
            area.0 + dx as i64,
            area.1 + dy as i64,
            area.2 + dx as i64,
            area.3 + dy as i64,
        );
        assert!(
            take(&mut before, area) == take(&mut after, shifted),
            "{rect:?} radius {radius} ring {ring} by {dx} {dy}"
        );
    }
    assert!(moved > 300, "{moved} shapes moved alike, {kept} not");
}

fn next_free(case: i32) -> f32 {
    (case % 7) as f32 / 2.0
}
