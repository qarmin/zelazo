//! Video frames shown turned or mirrored, or shrunk to a level, converted by OpenGL.

use zelazo_scene::DisplayList;

use super::fixture::benches;
use super::strided;

#[test]
fn turned_and_mirrored_frames_converted_by_opengl_are_shown_as_the_cpu_shows_them() {
    let (commands, assets) = strided::every_orientation();
    let list = DisplayList::from_iter(commands);
    for mut bench in benches() {
        let (result, _) = bench.against(&list, &assets, 1);
        assert!(result.is_identical(), "{:?}: {result:?}", bench.level());
    }
}

#[test]
fn frames_drawn_shrunk_are_sampled_from_the_level_the_cpu_samples() {
    let (commands, assets) = strided::every_level();
    let list = DisplayList::from_iter(commands);
    for mut bench in benches() {
        let (result, _) = bench.against(&list, &assets, 1);
        assert!(result.is_identical(), "{:?}: {result:?}", bench.level());
    }
}
