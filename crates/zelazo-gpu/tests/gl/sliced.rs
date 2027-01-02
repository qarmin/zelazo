use crate::{common_sliced, fixture::benches};

#[test]
fn a_picture_cut_along_its_borders_keeps_them_and_stretches_the_rest() {
    let assets = common_sliced::assets();
    for mut bench in benches() {
        let level = bench.level();
        let (frame, _) = bench.draw(&common_sliced::plain(), &assets);
        common_sliced::check_plain(&frame);
        let (result, stats) = bench.against(&common_sliced::plain(), &assets, 1);
        assert!(result.is_identical(), "{level:?}: {result:?}");
        assert_eq!(stats.draw_calls, 1, "{level:?}: nine quads of one texture");
        let (result, _) = bench.against(&common_sliced::several(), &assets, 3);
        assert!(result.is_identical(), "{level:?}: {result:?}");
    }
}
