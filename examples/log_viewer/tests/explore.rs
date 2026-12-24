//! The explorer (`Harness::explore`): only what a user can reach, checked after every step.

use zelazo_example_log_viewer::still;
use zelazo_test::{Explore, Harness};

#[test]
fn exploring_what_a_user_can_reach_finds_no_problem() {
    for seed in 1..=3_u64 {
        let mut h = Harness::new(still(2_300)).size(1000, 600);
        let report = h.explore(&Explore::new(seed).steps(200)).unwrap();
        assert!(report.passed(), "{}", report.summary());
        let tree = h.tree().unwrap();
        assert!(tree.deaf_tab_stops().is_empty(), "{:?}", tree.deaf_tab_stops());
    }
}
