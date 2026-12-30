use zelazo_scene::NoAssets;

use crate::{
    common_pictures::{add_fonts, texts},
    fixture::benches,
};

#[test]
fn glyphs_in_color_match_the_reference() {
    for mut bench in benches() {
        add_fonts(&bench.text);
        let scene = texts();
        let (result, _) = bench.against(&scene, &NoAssets, 3);
        assert!(result.differing == 0, "{:?}: {result:?}", bench.level());
        let (_, stats) = bench.draw(&scene, &NoAssets);
        assert_eq!(stats.glyphs_rasterized + stats.texture_uploads, 0, "{stats:?}");
    }
}
