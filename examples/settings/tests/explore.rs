//! The explorer (`Harness::explore`): only what a user can reach, checked after every step.

use zelazo_example_settings::Settings;
use zelazo_test::{Explore, Harness};

#[test]
fn exploring_what_a_user_can_reach_finds_no_problem() {
    for seed in 1..=3_u64 {
        let mut h = Harness::new(Settings::default()).size(720, 480);
        let report = h.explore(&Explore::new(seed).steps(200)).unwrap();
        assert!(report.passed(), "{}", report.summary());
        let tree = h.tree().unwrap();
        assert!(tree.deaf_tab_stops().is_empty(), "{:?}", tree.deaf_tab_stops());
    }
}

#[test]
fn exploring_from_every_registered_screen_state_finds_no_problem() {
    let runs = zelazo_example_settings::registry()
        .unwrap()
        .explore_all(
            &Explore::new(5).steps(60),
            &zelazo_theme::Theme::dark(),
            zelazo_example_settings::WINDOW,
        )
        .unwrap();
    assert!(runs.len() >= 8);
    for (screen, state, report) in runs {
        assert!(report.passed(), "{screen}__{state}: {}", report.summary());
    }
}
