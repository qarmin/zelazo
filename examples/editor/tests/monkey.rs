//! Random input (`Harness::monkey`).

use zelazo_example_editor::Notes;
use zelazo_test::Harness;

#[test]
fn random_input_never_gives_a_frame_that_differs_from_one_made_from_scratch() {
    for seed in 1..=3_u64 {
        let mut h = Harness::new(Notes::default()).size(760, 520);
        assert_eq!(h.monkey(seed, 300), Ok(()));
    } // In a narrow window the label of a button wraps into a line more than its box holds; wheeled out of the
    // window, that line was painted by a full render and not by the repaint of the region (RepaintMismatch).
    let mut h = Harness::new(Notes::default()).size(760, 520);
    assert_eq!(h.monkey(66, 110), Ok(()));
}
