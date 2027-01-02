use crate::{common_sliced, fixture::bench};

#[test]
fn a_picture_cut_along_its_borders_keeps_them_and_stretches_the_rest() {
    let Some(mut bench) = bench() else { return };
    bench.assets = common_sliced::assets();
    let (frame, _) = bench.draw(&common_sliced::plain());
    common_sliced::check_plain(&frame);
    let (result, _) = bench.against_reference(&common_sliced::plain(), 1);
    assert!(result.is_identical(), "{result:?}");
    let (result, stats) = bench.against_reference(&common_sliced::several(), 3);
    assert!(result.is_identical(), "{result:?}");
    assert_eq!(
        stats.textures, 4,
        "a smooth and a nearest one of the small picture, two levels of the large one"
    );
}
