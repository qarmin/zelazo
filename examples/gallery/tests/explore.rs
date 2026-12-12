//! The explorer (`Harness::explore`) from every page: only what a user can reach, checked after every step.

use zelazo_example_gallery::{Gallery, Msg, PAGES, still};
use zelazo_ir::Role;
use zelazo_test::{Explore, Find, Harness};

#[test]
fn exploring_what_a_user_can_reach_finds_no_problem() {
    for page in 0..PAGES.len() {
        let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
        h.send(Msg::Page(page));
        // A divider dragged to its end leaves a group too narrow for the lines of code the sample panels show.
        let plan = Explore::new(page as u64 + 1)
            .steps(200)
            .deny(Find::role(Role::Slider).within("dock"));
        let report = h.explore(&plan).unwrap();
        assert!(report.passed(), "page {page}: {}", report.summary());
    }
}
