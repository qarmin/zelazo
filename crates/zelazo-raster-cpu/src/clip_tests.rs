use tiny_skia::Color;

use super::*;

#[test]
fn a_clip_of_whole_pixels_cuts_without_a_mask_and_one_through_pixels_does_not() {
    let bounds = Rect::new(0.0, 0.0, 30.0, 30.0);
    let mut clip = Clip::default();
    assert_eq!(clip.cut_to_whole_pixels(bounds), Some(bounds));
    clip.set(Some(Rect::new(5.0, 6.0, 10.0, 100.0)), 40, 20);
    assert_eq!(clip.cut_to_whole_pixels(bounds), Some(Rect::new(5.0, 6.0, 10.0, 14.0)));
    clip.set(Some(Rect::new(5.5, 6.0, 10.0, 10.0)), 40, 20);
    assert_eq!(clip.cut_to_whole_pixels(bounds), None);
}

#[test]
fn the_mask_is_opaque_on_every_pixel_counted_as_fully_inside_and_clear_outside_the_clip() {
    let (width, height) = (40, 30);
    for rect in [
        Rect::new(3.3, 2.7, 20.1, 11.6),
        Rect::new(-5.0, 4.0, 30.5, 100.0),
        Rect::new(0.0, 0.0, 40.0, 30.0),
        Rect::new(5.0, 6.0, 10.0, 12.0),
        Rect::new(10.5, 10.5, 0.8, 0.8),
    ] {
        let mut clip = Clip::default();
        assert!(clip.set(Some(rect), width, height));
        let mask = clip.mask().unwrap().data().to_vec();
        for y in 0..height {
            for x in 0..width {
                let value = mask[(y * width + x) as usize];
                let pixel = Rect::new(x as f32, y as f32, 1.0, 1.0);
                if clip.mask_for(pixel).is_none() {
                    assert_eq!(value, 255, "{rect:?} at {x},{y}");
                }
                if rect.intersect(pixel).is_none() {
                    assert_eq!(value, 0, "{rect:?} at {x},{y}");
                }
            }
        }
    }
}

#[test]
fn a_mask_drawn_piece_by_piece_is_the_whole_mask_where_it_was_asked_for_and_clear_elsewhere() {
    let (width, height) = (40, 30);
    let pieces = [
        Rect::new(4.2, 3.5, 3.0, 2.0),
        Rect::new(20.0, 9.7, 6.5, 4.0),
        Rect::new(-3.0, 25.0, 9.0, 9.0),
        Rect::new(12.0, 1.0, 1.0, 27.0),
    ];
    for rect in [
        Rect::new(3.3, 2.7, 20.1, 11.6),
        Rect::new(-5.0, 4.0, 30.5, 100.0),
        Rect::new(5.0, 6.0, 10.0, 12.0),
        Rect::new(1.25, 20.75, 37.5, 9.0),
    ] {
        let mut whole_mask = Clip::default();
        whole_mask.set(Some(rect), width, height);
        let expected = whole_mask.mask().unwrap().data().to_vec();
        let mut clip = Clip::default();
        clip.set(Some(rect), width, height);
        let mut asked: Vec<Rect> = Vec::new();
        for piece in pieces {
            if clip.mask_for(piece).is_none() {
                continue;
            }
            asked.push(Rect::new(
                piece.x - 2.0,
                piece.y - 2.0,
                piece.width + 4.0,
                piece.height + 4.0,
            ));
            let mask = clip.mask.as_ref().unwrap().data();
            for (at, (&value, &wanted)) in mask.iter().zip(&expected).enumerate() {
                let pixel = Rect::new((at % 40) as f32, (at / 40) as f32, 1.0, 1.0);
                if asked.iter().any(|area| area.intersect(pixel).is_some()) {
                    assert_eq!(value, wanted, "{rect:?} after {piece:?} at {pixel:?}");
                } else if rect.intersect(pixel).is_none() {
                    assert_eq!(value, 0, "{rect:?} after {piece:?} at {pixel:?}");
                }
            }
        }
        assert!(clip.into_spare().unwrap().data().iter().all(|&value| value == 0));
    }
}

#[test]
fn a_reused_mask_buffer_holds_the_same_bytes_as_a_fresh_one() {
    let (width, height) = (40, 30);
    let rects = [
        Rect::new(3.3, 2.7, 20.1, 11.6),
        Rect::new(-5.0, 4.0, 30.5, 100.0),
        Rect::new(10.5, 10.5, 0.8, 0.8),
        Rect::new(0.0, 0.0, 40.0, 30.0),
        Rect::new(50.0, 2.0, 10.0, 10.0),
        Rect::new(1.25, 20.75, 37.5, 9.0),
    ];
    let mut spare = None;
    for (round, rect) in rects.iter().chain(rects.iter().rev()).enumerate() {
        let mut fresh = Clip::default();
        fresh.set(Some(*rect), width, height);
        let expected = fresh.mask().unwrap().data().to_vec();
        let mut clip = Clip::reusing(spare.take());
        clip.set(Some(*rect), width, height);
        assert_eq!(clip.mask().unwrap().data(), expected.as_slice(), "{rect:?}");
        let next = rects[(round + 1) % rects.len()];
        clip.set(Some(next), width, height);
        fresh.set(Some(next), width, height);
        assert_eq!(
            clip.mask().unwrap().data(),
            fresh.mask().unwrap().data(),
            "{rect:?} then {next:?}"
        );
        spare = clip.into_spare();
        assert!(spare.as_ref().unwrap().data().iter().all(|&value| value == 0));
    }
}

#[test]
fn a_split_fill_gives_the_same_pixels_as_the_masked_fill() {
    let (width, height) = (160, 120);
    let clips = [
        Rect::new(1.0, 3.0, 150.0, 110.0),
        Rect::new(2.3, 1.6, 140.4, 100.7),
        Rect::new(1.0, 69.0, 62.0, 40.0),
        Rect::new(152.0, 10.0, 6.0, 25.0),
        Rect::new(152.5, 10.0, 6.0, 25.25),
    ];
    let mut shapes = vec![
        (Rect::new(0.0, 2.0, 160.0, 118.0), 4.0),
        (Rect::new(5.5, 4.25, 120.3, 90.6), 9.7),
        (Rect::new(-10.0, -10.0, 200.0, 200.0), 0.0),
        (Rect::new(10.0, 10.0, 100.0, 100.0), 50.0),
        (Rect::new(1.0, 30.0, 158.0, 24.0), 0.0),
        (Rect::new(0.0, 68.0, 160.0, 52.0), 4.0),
        (Rect::new(1.0, 1.0, 158.0, 26.0), 0.0),
        (Rect::new(1.0, 100.0, 158.0, 26.0), 0.0),
        (Rect::new(1.0, 100.5, 158.0, 26.0), 0.0),
    ];
    let mut seed = 0x9e37_79b9_u32;
    let mut next = move |limit: f32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1 << 24) as f32 * limit
    };
    for _ in 0..40 {
        let rect = Rect::new(
            next(40.0) - 10.0,
            next(40.0) - 10.0,
            80.0 + next(90.0),
            70.0 + next(60.0),
        );
        shapes.push((rect, next(12.0)));
    }
    let colors = [Color::from_rgba8(28, 31, 38, 255), Color::from_rgba8(200, 120, 40, 140)];
    let mut cache = CoverageCache::default();
    for _ in 0..2 {
        for clip_rect in clips {
            for &(rect, radius) in &shapes {
                for color in colors {
                    let path = crate::shapes::rounded_corners(rect, Radii::all(radius)).unwrap();
                    let mut clip = Clip::default();
                    clip.set(Some(clip_rect), width, height);
                    let mut expected = Pixmap::new(width, height).unwrap();
                    expected.fill(Color::from_rgba8(90, 200, 10, 255));
                    let mut split = expected.clone();
                    let paint = solid(color, true);
                    expected.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), clip.mask());
                    clip.fill(&mut split, &path, (rect, Radii::all(radius)), color, &mut cache);
                    assert!(
                        expected.data() == split.data(),
                        "{clip_rect:?} {rect:?} {radius} {color:?}"
                    );
                }
            }
        }
    }
    let covered: f32 = {
        let mut clip = Clip::default();
        clip.set(Some(clips[0]), width, height);
        clip.covered_parts(shapes[0].0, shapes[0].1)
            .iter()
            .map(|p| p.width * p.height)
            .sum()
    };
    assert!(covered >= SPLIT_FILL_AREA);
}

#[test]
fn a_fill_inside_the_clip_gives_the_same_pixels_the_first_time_and_from_its_kept_coverage() {
    let (width, height) = (160, 120);
    let mut shapes = vec![
        (Rect::new(10.0, 12.0, 90.0, 32.0), 6.0),
        (Rect::new(10.5, 12.25, 90.3, 32.6), 6.0),
        (Rect::new(20.0, 20.0, 12.0, 12.0), 2.0),
        (Rect::new(20.0, 20.0, 40.0, 40.0), 20.0),
        (Rect::new(4.0, 4.0, 150.0, 110.0), 0.0),
        (Rect::new(30.0, 30.0, 1.0, 1.0), 0.0),
        (Rect::new(17.0, 9.0, 33.0, 21.0), 0.0),
        (Rect::new(17.5, 9.0, 33.0, 21.25), 0.0),
        (Rect::new(40.0, 50.0, 100.0, 3.0), -1.0),
    ];
    let mut seed = 0x1234_5678_u32;
    let mut next = move |limit: f32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1 << 24) as f32 * limit
    };
    for _ in 0..60 {
        let rect = Rect::new(4.0 + next(60.0), 4.0 + next(40.0), 1.0 + next(80.0), 1.0 + next(60.0));
        shapes.push((rect, next(14.0)));
    }
    let colors = [Color::from_rgba8(28, 31, 38, 255), Color::from_rgba8(200, 120, 40, 140)];
    let grounds = [Color::from_rgba8(90, 200, 10, 255), Color::from_rgba8(13, 17, 23, 255)];
    let mut cache = CoverageCache::default();
    // The first fill of a shape scans its path, the second measures its coverage, the later ones blend it.
    for round in 0..3 {
        for &(rect, radius) in &shapes {
            for (color, ground) in colors.into_iter().zip(grounds) {
                let path = crate::shapes::rounded_corners(rect, Radii::all(radius)).unwrap();
                let mut clip = Clip::default();
                clip.set(Some(Rect::new(2.0, 2.0, 156.0, 116.0)), width, height);
                assert!(clip.mask_for(rect).is_none(), "{rect:?} is inside the clip");
                let mut expected = Pixmap::new(width, height).unwrap();
                expected.fill(ground);
                let mut drawn = expected.clone();
                let paint = solid(color, true);
                expected.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
                clip.fill(&mut drawn, &path, (rect, Radii::all(radius)), color, &mut cache);
                assert!(
                    expected.data() == drawn.data(),
                    "round {round} {rect:?} {radius} {color:?}"
                );
            }
        }
    }
}

#[test]
fn a_shape_reaching_a_partly_covered_pixel_keeps_the_mask() {
    let mut clip = Clip::default();
    clip.set(Some(Rect::new(2.5, 2.0, 10.0, 10.0)), 20, 20);
    assert!(clip.mask_for(Rect::new(3.0, 2.0, 9.0, 10.0)).is_none());
    assert!(clip.mask_for(Rect::new(2.9, 2.0, 5.0, 5.0)).is_some());
    assert!(clip.mask_for(Rect::new(3.0, 2.0, 9.1, 5.0)).is_some());
}

#[test]
fn a_round_cut_over_a_part_of_the_box_gives_the_pixels_of_the_cut_over_all_of_it() {
    let shape = Rect::new(8.0, 217.0, 231.0, 8.0);
    let radii = Radii::all(4.0);
    let (width, height) = (300, 300);
    let cut = |area: Rect| {
        let mut mask = Mask::new(width, height).expect("a mask");
        mask.data_mut().fill(255);
        cut_round(&mut mask, area, shape, radii);
        mask
    };
    let whole = cut(shape);
    for left in [9.0, 10.0, 11.0, 12.0, 13.0] {
        let part = cut(Rect::new(left, 217.0, 239.0 - left, 8.0));
        for y in 217..225 {
            for x in left as usize..239 {
                let at = y * width as usize + x;
                assert_eq!(part.data()[at], whole.data()[at], "cut from {left} at {x},{y}");
            }
        }
    }
}
