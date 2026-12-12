//! Random input (`Harness::monkey`).

use zelazo_example_log_viewer::still;
use zelazo_test::Harness;

#[test]
fn random_input_never_gives_a_frame_that_differs_from_one_made_from_scratch() {
    for seed in 1..=3_u64 {
        let mut h = Harness::new(still(2_300)).size(1000, 600);
        assert_eq!(h.monkey(seed, 300), Ok(()));
    }
}
