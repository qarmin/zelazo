use crate::{
    common_corners::{CORNER_PIXELS, CORNER_TOLERANCE, corners},
    fixture::bench,
};

#[test]
fn small_round_corners_cover_their_pixels_as_the_reference_does() {
    let Some(mut bench) = bench() else { return };
    let (result, _) = bench.against_reference(&corners(), CORNER_TOLERANCE);
    assert!(result.differing <= CORNER_PIXELS, "{result:?}");
}
