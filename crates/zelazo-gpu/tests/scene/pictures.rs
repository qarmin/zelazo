use crate::{
    common_pictures::{add_fonts, texts},
    fixture::bench,
};

#[test]
fn glyphs_in_color_match_the_reference() {
    let Some(mut bench) = bench() else { return };
    add_fonts(&bench.text);
    let scene = texts();
    let (result, stats) = bench.against_reference(&scene, 3);
    assert!(result.differing == 0, "{result:?}");
    assert_eq!(
        stats.textures, 2,
        "one for the big glyphs of each large text: {stats:?}"
    );
    let (again, stats) = bench.draw(&scene);
    assert_eq!(stats.glyphs_rasterized + stats.texture_uploads, 0, "{stats:?}");
    assert_eq!(again, bench.draw(&scene).0);
}
