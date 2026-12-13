use zelazo_layout::Rect;
use zelazo_scene::{MemoryAssets, Rgba8Image};

use crate::{
    fixture::{bench, list},
    images::media,
};

/// One-pixel black and white stripes: drawn shrunk without levels, a box shows whichever stripes it lands on.
pub(crate) fn stripes(width: u32, height: u32) -> Rgba8Image {
    let data = (0..width * height)
        .flat_map(|at| {
            let value = if (at % width).is_multiple_of(2) { 255 } else { 0 };
            [value, value, value, 255]
        })
        .collect();
    Rgba8Image { width, height, data }
}

#[test]
fn an_image_drawn_shrunk_is_sampled_from_its_level_as_the_reference_does() {
    let Some(mut bench) = bench() else { return };
    bench.assets = MemoryAssets::default().with("stripes", stripes(256, 192));
    let scene = list([
        media(Rect::new(8.0, 8.0, 32.0, 24.0), "stripes", None),
        media(Rect::new(50.0, 8.0, 100.0, 70.0), "stripes", None),
        media(Rect::new(10.5, 90.25, 60.0, 45.0), "stripes", None),
    ]);
    let (result, stats) = bench.against_reference(&scene, 2);
    assert!(result.percent() < 0.5 && result.max_delta <= 8, "{result:?}");
    assert_eq!(stats.textures, 3, "a texture per level drawn");
    let (drawn, _) = bench.draw(&scene);
    for (x, y) in [(20, 20), (100, 40), (40, 110)] {
        let [red, ..] = drawn.pixel(x, y).expect("a pixel inside");
        assert!(red.abs_diff(128) <= 8, "stripes averaged to grey at {x},{y}, not {red}");
    }
}
