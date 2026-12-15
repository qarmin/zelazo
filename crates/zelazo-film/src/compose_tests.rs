use super::*;

fn frame(width: u32, height: u32) -> Frame {
    let data = (0..width * height).flat_map(|index| [index as u8, 0, 0, 255]).collect();
    Frame { width, data }
}

#[test]
fn a_cut_repeats_each_pixel_as_a_square() {
    let crop = PixelRect {
        x: 1,
        y: 1,
        width: 2,
        height: 1,
    };
    let image = cut(&frame(4, 3), crop, 2);
    assert_eq!((image.width, image.height), (4, 2));
    let reds: Vec<u8> = image.data.as_chunks::<4>().0.iter().map(|pixel| pixel[0]).collect();
    assert_eq!(reds, [5, 5, 6, 6, 5, 5, 6, 6]);
}

#[test]
fn one_bare_tile_is_the_frame_itself_and_a_grid_has_even_sides() {
    let bare = Board::new((320, 240), 1, 3, false, false);
    assert_eq!((bare.width, bare.height), (320, 240));
    let grid = Board::new((101, 51), 5, 3, true, true);
    assert_eq!(grid.columns, 3);
    assert_eq!(grid.width, (3 * 101 + 4 * PAD).next_multiple_of(2));
    assert_eq!(
        grid.height,
        (2 * (LABEL_HEIGHT + 51) + 3 * PAD + CAPTION_HEIGHT).next_multiple_of(2)
    );
    assert_eq!(grid.tile(4), (PAD + 101 + PAD, PAD + LABEL_HEIGHT + 51 + PAD));
}

#[test]
fn the_picture_shows_each_tile_pixel_for_pixel() {
    let crop = PixelRect {
        x: 0,
        y: 0,
        width: 4,
        height: 3,
    };
    let mut composer = Composer::new(vec![crop, crop], vec!["A".to_owned(), "B".to_owned()], 2, 3, true);
    let board = composer.board.clone();
    let source = Arc::new(frame(4, 3));
    let picture = composer
        .compose(&[Arc::clone(&source), source], "caption")
        .unwrap()
        .to_vec();
    let at = |x: u32, y: u32| {
        let start = ((y * board.width + x) * 4) as usize;
        picture[start]
    };
    let (x, y) = board.tile(1);
    let top = y + board.label;
    for (dx, dy, red) in [(0, 0, 0), (2, 2, 0), (3, 0, 1), (11, 8, 11)] {
        assert_eq!(at(x + dx, top + dy), red, "at {dx},{dy}");
    }
}
