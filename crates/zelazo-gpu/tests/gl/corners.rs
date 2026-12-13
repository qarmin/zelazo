use zelazo_scene::NoAssets;

use crate::{
    common_corners::{CORNER_PIXELS, CORNER_TOLERANCE, corners},
    fixture::benches,
};

#[test]
fn small_round_corners_cover_their_pixels_as_the_reference_does() {
    for mut bench in benches() {
        let (result, _) = bench.against(&corners(), &NoAssets, CORNER_TOLERANCE);
        assert!(result.differing <= CORNER_PIXELS, "{:?}: {result:?}", bench.level());
    }
}
