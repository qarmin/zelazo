use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use zelazo_example_settings::{
    EMAIL_INVALID, Msg, NAME_REQUIRED, Profile, STATES, Settings, WINDOW, parse, registry, run, state_harness,
};
use zelazo_ir::NodeKey;
use zelazo_raster_cpu::{Frame, compare};
use zelazo_test::{Harness, Key, KeyOutcome, Manifest, sweep};
use zelazo_theme::{TextScale, Theme};

fn harness(screen: &str, state: &str) -> Harness<Settings> {
    state_harness(screen, state, Theme::dark(), WINDOW)
        .expect("steps succeed")
        .unwrap_or_else(|| panic!("no state {screen}__{state}"))
}

fn text_of(h: &mut Harness<Settings>, key: &str) -> Option<String> {
    let tree = h.tree().expect("a tree");
    let node = tree.nodes.iter().find(|n| n.key.as_str() == key)?;
    node.text.clone()
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!("zelazo-settings-{tag}-{}-{nanos}", std::process::id()))
}

#[test]
fn every_screen_state_renders_cleanly_in_every_built_in_theme_under_stable_names() {
    let directory = temp_dir("capture");
    let manifest = registry()
        .unwrap()
        .capture_all(
            &zelazo_theme::Builtin::ALL
                .iter()
                .map(|which| Theme::builtin(*which))
                .collect::<Vec<_>>(),
            &[1.0],
            WINDOW,
            &directory,
        )
        .unwrap();
    assert_eq!(manifest.shots.len(), STATES.len() * zelazo_theme::Builtin::ALL.len());
    let names: Vec<&str> = manifest.shots.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        &names[..5],
        [
            "profile__empty__dark",
            "profile__empty__light",
            "profile__empty__neon",
            "profile__empty__high_contrast",
            "profile__filled__dark"
        ]
    );
    assert!(
        names.contains(&"profile__confirm__light")
            && names.contains(&"appearance__light_selected__dark")
            && names.contains(&"about__default__dark")
    );
    for shot in &manifest.shots {
        assert_eq!((shot.errors, shot.warnings), (0, 0), "{} has diagnostics", shot.name);
    }
    let stored: Manifest =
        serde_json::from_str(&std::fs::read_to_string(directory.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(stored, manifest);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn validation_errors_appear_only_after_a_failed_save_and_name_the_problem() {
    let mut h = harness("profile", "empty");
    assert!(
        text_of(&mut h, "name-error").is_none(),
        "no errors before the first attempt"
    );
    h.click("save").unwrap();
    assert_eq!(text_of(&mut h, "name-error").as_deref(), Some(NAME_REQUIRED));
    assert_eq!(text_of(&mut h, "email-error").as_deref(), Some(EMAIL_INVALID));
    let tree = h.tree().unwrap();
    assert_eq!(
        tree.nodes
            .iter()
            .find(|n| n.key.as_str() == "name-error")
            .and_then(|n| n.foreground.clone())
            .as_deref(),
        Some("color.danger")
    );
    assert!(!h.app().dialog_open);
    h.type_text("name", "Anna").unwrap();
    h.type_text("email", "anna@example.com").unwrap();
    assert!(
        text_of(&mut h, "name-error").is_none() && text_of(&mut h, "email-error").is_none(),
        "fixing the fields clears the messages"
    );
    h.assert_clean();
}

#[test]
fn a_valid_form_asks_for_confirmation_and_saves_with_progress() {
    let mut h = harness("profile", "filled");
    h.click("save").unwrap();
    assert!(h.app().dialog_open);
    h.click("confirm-ok").unwrap();
    assert_eq!((h.app().dialog_open, h.app().saving), (false, Some(0.0)));
    h.send(Msg::Progress(0.6));
    let tree = h.tree().unwrap();
    let bar = tree
        .nodes
        .iter()
        .find(|n| n.key.as_str() == "save-progress")
        .expect("a progress bar");
    assert_eq!(bar.state.value, Some(zelazo_ir::Value::Number(f64::from(0.6f32))));
    assert!(
        tree.nodes
            .iter()
            .find(|n| n.key.as_str() == "save")
            .is_some_and(|n| n.state.disabled),
        "saving twice is not possible"
    );
    assert_eq!(h.advance(16), 1);
    assert_eq!((h.app().saving, h.app().saved), (None, true));
    assert_eq!(text_of(&mut h, "saved-note").as_deref(), Some("Zapisano pomyślnie"));
    h.assert_clean();
}

#[test]
fn cancelling_the_dialog_changes_nothing_but_closes_it() {
    let mut h = harness("profile", "confirm");
    let before = h.app().clone();
    h.click("confirm-cancel").unwrap();
    assert!(!h.app().dialog_open);
    assert_eq!(
        Settings {
            dialog_open: true,
            ..h.app().clone()
        },
        before
    );
    assert!(h.tree().unwrap().nodes.iter().all(|n| n.key.as_str() != "confirm"));
}

#[test]
fn escape_cancels_the_dialog() {
    let mut h = harness("profile", "confirm");
    assert_eq!(
        h.key(Key::Escape).unwrap(),
        KeyOutcome::Message(zelazo_example_settings::Msg::Cancel)
    );
    assert!(!h.app().dialog_open);
}

#[test]
fn the_dialog_is_centred_hides_the_page_and_traps_the_keyboard_focus() {
    let mut h = harness("profile", "confirm");
    let card = h.rect("confirm").unwrap();
    assert!(
        (card.center().x - 360.0).abs() <= 1.0 && (card.center().y - 240.0).abs() <= 1.0,
        "{card:?}"
    );
    let tree = h.tree().unwrap();
    let node = |key: &str| {
        tree.nodes
            .iter()
            .find(|n| n.key.as_str() == key)
            .unwrap_or_else(|| panic!("no node {key}"))
    };
    assert_eq!(
        node("save").covered_by.as_ref().map(NodeKey::as_str),
        Some("confirm-backdrop"),
        "the page button is hidden under the backdrop"
    );
    assert_eq!(node("confirm-ok").covered_by, None);
    assert!(node("confirm-backdrop").z > node("content").z);
    let mut seen = Vec::new();
    for _ in 0..6 {
        if let KeyOutcome::FocusMoved(key) = h.key(Key::Tab).unwrap() {
            seen.push(key.to_string());
        }
    }
    assert!(
        seen.iter().all(|key| key.starts_with("confirm")),
        "focus stayed in the dialog: {seen:?}"
    );
    assert_eq!(&seen[..3], ["confirm-cancel", "confirm-ok", "confirm-cancel"]);
}

#[test]
fn navigation_switches_pages_and_the_theme_choice_is_exposed_to_the_shell() {
    let mut h = harness("appearance", "default");
    assert_eq!(h.app().theme(), zelazo_theme::Builtin::Dark);
    h.click("theme-1").unwrap();
    assert_eq!(h.app().theme(), zelazo_theme::Builtin::Light);
    h.click("compact").unwrap();
    assert!(h.app().compact);
    h.click("nav-about").unwrap();
    assert_eq!(text_of(&mut h, "about-version").as_deref(), Some("Wersja 0.1.0"));
    assert_eq!(
        text_of(&mut h, "about-released").as_deref(),
        Some("Wydano 2 stycznia 2027")
    );
    assert!(
        h.tree().unwrap().nodes.iter().all(|n| n.key.as_str() != "theme"),
        "the appearance page is gone"
    );
    let light = Harness::new(Settings::default()).theme(Theme::light());
    assert_eq!(light.runtime().theme().name, "light");
}

#[test]
fn sweeping_every_state_finds_nothing_that_complains() {
    for (screen, state, _) in STATES {
        let report = sweep(|| state_harness(screen, state, Theme::dark(), WINDOW).unwrap().unwrap()).unwrap();
        assert!(report.problems.is_empty(), "{screen}__{state}: {:?}", report.problems);
        assert!(!report.visited.is_empty(), "{screen}__{state} has nothing to click");
    }
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

fn check_golden(h: &mut Harness<Settings>, name: &str) {
    let frame = h.frame().expect("a frame").clone();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        frame.save_png(&golden(name)).expect("a writable golden file");
    }
    let stored = Frame::from_png(&std::fs::read(golden(name)).expect("stored screenshot")).expect("a PNG");
    let result = compare(&frame, &stored, 0).expect("same size");
    assert!(
        result.is_identical(),
        "{name}: {} pixels differ at {:?}; run with UPDATE_GOLDEN=1 only for a deliberate visual change",
        result.differing,
        result.bounds
    );
}

#[test]
fn the_key_screens_match_their_stored_screenshots() {
    check_golden(&mut harness("profile", "error"), "profile_error_dark.png");
    check_golden(&mut harness("profile", "saving"), "profile_saving_dark.png");
    let mut light = state_harness("profile", "confirm", Theme::light(), WINDOW)
        .unwrap()
        .unwrap();
    check_golden(&mut light, "profile_confirm_light.png");
    check_golden(
        &mut harness("appearance", "light_selected"),
        "appearance_light_selected_dark.png",
    );
}

#[test]
fn the_command_line_writes_a_screenshot_its_tree_its_stats_and_its_scene() {
    let directory = temp_dir("cli");
    let (png, tree, stats, scene) = (
        directory.join("a.png"),
        directory.join("a.tree.json"),
        directory.join("a.stats.json"),
        directory.join("a.scene.json"),
    );
    let args: Vec<String> = [
        "--screen",
        "profile__error",
        "--theme",
        "light",
        "--png",
        png.to_str().unwrap(),
        "--tree",
        tree.to_str().unwrap(),
        "--stats",
        stats.to_str().unwrap(),
        "--scene",
        scene.to_str().unwrap(),
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    let message = run(parse(args).unwrap()).unwrap();
    assert_eq!(message, "profile__error (light): 0 diagnostics");
    Frame::from_png(&std::fs::read(&png).unwrap()).unwrap();
    assert!(std::fs::read_to_string(&tree).unwrap().contains("\"name-error\""));
    assert!(std::fs::read_to_string(&stats).unwrap().contains("\"format\": 1"));
    let saved = zelazo_raster_cpu::SavedScene::from_json(&std::fs::read_to_string(&scene).unwrap()).unwrap();
    assert_eq!(saved.size, WINDOW);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_scripted_session_replays_to_the_same_state_from_its_log() {
    let mut h = harness("profile", "empty");
    h.type_text("name", "Anna Kowalska").unwrap();
    h.type_text("email", "anna@example.com").unwrap();
    h.click("newsletter").unwrap();
    h.click("save").unwrap();
    h.click("confirm-ok").unwrap();
    h.send(Msg::Progress(0.4));
    h.advance(16);
    let log = h.runtime().log().clone();
    assert!(log.len() >= 6, "{} messages", log.len());
    let replayed = zelazo_app::Runtime::replay(Settings::default(), &log);
    assert_eq!(replayed.app(), h.app());
    assert_eq!(replayed.log(), &log);
    assert!(replayed.app().saved && replayed.app().newsletter);
}

#[test]
fn every_state_is_clean_in_english_and_in_the_longer_pseudo_locale() {
    for locale in ["en", zelazo_i18n::PSEUDO] {
        for (screen, state, _) in STATES {
            let mut h = state_harness(screen, state, Theme::dark(), WINDOW).unwrap().unwrap();
            h.send(Msg::Locale(locale.to_owned()));
            let tree = h.tree().unwrap();
            assert!(
                tree.diagnostics.is_empty(),
                "{locale} {screen}__{state}: {:?}",
                tree.diagnostics
            );
        }
    }
    zelazo_example_settings::tr::complete().unwrap();
    let mut h = state_harness("profile", "error", Theme::dark(), WINDOW)
        .unwrap()
        .unwrap();
    h.send(Msg::Locale("en".to_owned()));
    assert_eq!(text_of(&mut h, "name-error").as_deref(), Some("Enter your name"));
    assert_eq!(h.tree().unwrap().language.as_deref(), Some("en"));
    h.send(Msg::Locale(zelazo_i18n::PSEUDO.to_owned()));
    assert_eq!(h.tree().unwrap().language, None, "no language has such texts");
}

fn filled(profile: Profile) -> Harness<Settings> {
    Harness::new(Settings {
        name: "Anna".to_owned(),
        email: "anna@example.com".to_owned(),
        profile,
        ..Settings::default()
    })
    .theme(Theme::dark())
    .size(WINDOW.0, WINDOW.1)
}

#[test]
fn a_slow_save_stays_in_progress_until_its_latency_passes() {
    let mut h = filled(Profile::new(300, 0.0).unwrap());
    h.click("save").unwrap();
    h.click("confirm-ok").unwrap();
    h.advance(200);
    assert_eq!((h.app().saving.is_some(), h.app().saved), (true, false));
    h.advance(150);
    assert_eq!((h.app().saving, h.app().saved), (None, true));
    h.assert_clean();
}

#[test]
fn a_failing_save_shows_the_error_and_a_retry_may_succeed() {
    let mut h = filled(Profile::new(50, 1.0).unwrap());
    h.click("save").unwrap();
    h.click("confirm-ok").unwrap();
    h.advance(60);
    assert_eq!(
        (h.app().saving, h.app().saved, h.app().save_failed),
        (None, false, true)
    );
    assert_eq!(
        text_of(&mut h, "save-failed-note").as_deref(),
        Some("Nie udało się zapisać")
    );
    h.send(Msg::Go(zelazo_example_settings::Page::About));
    h.send(Msg::Go(zelazo_example_settings::Page::Profile));
    h.assert_clean();
}

#[test]
fn a_very_long_value_scrolls_in_its_field_and_does_not_widen_the_page() {
    let mut h = harness("profile", "empty");
    h.type_text("email", &"w".repeat(200)).unwrap();
    h.assert_clean();
}

#[test]
fn every_page_fits_a_phone_and_scrolls_in_a_low_window() {
    for (page, state, last) in [
        ("profile", "empty", "save"),
        ("appearance", "default", "compact"),
        ("about", "default", "about-license"),
    ] {
        for (width, height, scrolls) in [(360, 300, "root"), (720, 160, "content")] {
            let mut h = harness(page, state).size(width, height);
            h.assert_clean();
            h.scroll(scrolls, 0.0, 1_000.0).unwrap();
            let last = h.rect(last).unwrap();
            assert!(
                last.y >= 0.0 && last.y + last.height <= height as f32,
                "{page} {width}x{height}: {last:?}"
            );
        }
    }
}

#[test]
fn the_sidebar_holds_its_buttons_in_a_larger_system_text() {
    let mut h = Harness::new(Settings::default()).size(720, 480);
    h.set_text_scale(TextScale::new(2.0).expect("a scale"));
    h.assert_clean();
}

#[test]
fn every_screen_state_is_whole_in_every_built_in_theme_also_with_larger_text_and_a_smaller_window() {
    let themes: Vec<Theme> = zelazo_theme::Builtin::ALL
        .iter()
        .map(|which| Theme::builtin(*which))
        .collect();
    registry()
        .unwrap()
        .check_all_fit(&zelazo_test::DesignRules::desktop(), &themes, &[WINDOW])
        .assert_whole();
}
