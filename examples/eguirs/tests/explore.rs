//! The explorer (`Harness::explore`): only what a user can reach, checked after every step.

use zelazo_example_eguirs::EguiRs;
use zelazo_test::{Explore, Harness};

#[test]
fn exploring_what_a_user_can_reach_finds_no_problem() {
    for seed in 1..=2_u64 {
        let mut h = Harness::new(EguiRs::new()).size(1100, 760);
        let report = h.explore(&Explore::new(seed).steps(50)).unwrap();
        assert!(report.passed(), "{}", report.summary());
    }
}
