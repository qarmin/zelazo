//! Every widget of every gallery page hovered, held down and focused: no fault in any theme, and the look of each
//! state in a stored sheet per page (a row per widget: at rest, hovered, pressed, focused).

use std::path::PathBuf;

use zelazo_example_gallery::{Msg, PAGES, still};
use zelazo_test::{Harness, PoseSweep};
use zelazo_theme::Theme;

fn sheet_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

#[test]
fn every_widget_in_every_pose_is_clean_in_every_built_in_theme() {
    let mut problems = Vec::new();
    for theme in zelazo_theme::Builtin::ALL.iter().map(|which| Theme::builtin(*which)) {
        for (page, title) in PAGES.iter().enumerate() {
            let mut h = Harness::new(still()).size(860, 620).theme(theme.clone());
            h.send(Msg::Page(page));
            let report = h.sweep_poses(&PoseSweep::default()).unwrap();
            assert!(!report.looks.is_empty(), "{title}: nothing to pose");
            problems.extend(
                report
                    .problems()
                    .into_iter()
                    .map(|line| format!("{} {title}: {line}", theme.name)),
            );
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_controls_page_in_every_pose_matches_its_stored_sheet() {
    let mut h = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(0));
    let report = h
        .sweep_poses(&PoseSweep {
            pictures: true,
            ..PoseSweep::default()
        })
        .unwrap();
    let sheet = report.sheet().unwrap().expect("pictures");
    let path = sheet_path("controls_poses.png");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        sheet.save_png(&path).unwrap();
    }
    let stored = zelazo_raster_cpu::Frame::from_png(&std::fs::read(&path).unwrap()).unwrap();
    let result = zelazo_raster_cpu::compare(&sheet, &stored, 0).unwrap();
    assert!(
        result.is_identical(),
        "{} pixels differ at {:?}; run with UPDATE_GOLDEN=1 only for a deliberate visual change",
        result.differing,
        result.bounds
    );
}
