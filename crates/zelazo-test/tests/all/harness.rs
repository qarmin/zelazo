mod fixture;

use std::time::{SystemTime, UNIX_EPOCH};

use fixture::*;
use zelazo_app::{App, DispatchError, Element, Task, ViewCx};
use zelazo_ir::{Code, EventKind, Role};
use zelazo_raster_cpu::{Frame, compare};
use zelazo_test::{
    DamageKind, Harness, HarnessError, Key, KeyOutcome, Manifest, Modifiers, Registry, ScreenCase, Selector,
    TREE_FORMAT, TreeDump, sweep,
};
use zelazo_theme::Theme;
use zelazo_widgets::button;

#[test]
fn a_frame_is_rendered_on_demand_only_when_something_changed_and_is_deterministic() {
    let mut first = harness();
    assert_eq!(first.frames_rendered(), 0);
    let frame: Frame = first.frame().unwrap().clone();
    assert_eq!((frame.width(), frame.height()), (400, 520));
    first.frame().unwrap();
    first.tree().unwrap();
    assert_eq!(
        first.frames_rendered(),
        1,
        "nothing changed, so nothing was drawn again"
    );
    first.click("agree").unwrap();
    first.frame().unwrap();
    assert_eq!(first.frames_rendered(), 2);
    let mut second = harness();
    assert_eq!(
        compare(&frame, second.frame().unwrap(), 0).unwrap().differing,
        0,
        "same app, same pixels"
    );
    Frame::from_png(&second.png().unwrap()).unwrap();
}

#[test]
fn the_tree_lists_every_node_with_path_index_role_and_geometry() {
    let mut h = harness();
    let tree = h.tree().unwrap();
    assert_eq!(
        (tree.format, tree.window.width, tree.window.height, tree.theme.as_str()),
        (TREE_FORMAT, 400, 520, "dark")
    );
    let root = node(&tree, "root");
    assert_eq!((root.path.as_str(), root.idx.len(), root.parent), ("root", 0, None));
    let save = node(&tree, "save");
    assert_eq!(
        (save.role, save.interactive, save.focusable, save.state.disabled),
        (Role::Button, true, true, false)
    );
    assert_eq!(save.path, "root/panel/form/buttons/save");
    assert_eq!(save.idx, [0, 0, 5, 0]);
    assert_eq!(save.listens, [EventKind::Press]);
    assert_eq!(save.rect, h.rect("save").unwrap());
    let label = node(&tree, "save-label");
    assert_eq!(
        (label.text.as_deref(), label.foreground.as_deref()),
        (Some("Zapisz"), Some("color.on_accent")),
        "the effective style is shown"
    );
    let locked = node(&tree, "locked");
    assert!(locked.interactive && !locked.focusable && locked.state.disabled);
    assert_eq!(node(&tree, "name").name.as_deref(), Some("Imię"));
    assert!(tree.nodes.iter().all(|n| n.visible && n.z > 0));
    let json = h.tree_json().unwrap();
    assert_eq!(
        serde_json::from_str::<TreeDump>(&json).unwrap(),
        h.tree().unwrap(),
        "the JSON reads back to the same dump"
    );
}

#[test]
fn clicking_by_key_by_index_and_by_point_reaches_the_same_handler() {
    let mut h = harness();
    assert_eq!(h.click("save").unwrap(), Some(Msg::Save));
    assert_eq!(h.click(Selector::idx(&[0, 0, 5, 0])).unwrap(), Some(Msg::Save));
    let label = h.rect("save-label").unwrap().center();
    assert_eq!(
        h.click((label.x, label.y)).unwrap(),
        Some(Msg::Save),
        "a click on the label counts as a click on the button"
    );
    assert_eq!(h.app().saved, 3);
    assert_eq!(h.click((1.0, 1.0)).unwrap(), None, "empty space has nothing to click");
    assert!(matches!(h.click("nope"), Err(HarnessError::NoSuchNode(_))));
    assert!(matches!(
        h.click("locked"),
        Err(HarnessError::Dispatch(DispatchError::Disabled(_)))
    ));
}

#[test]
fn typing_edits_the_text_through_the_application_and_the_caret_lives_in_the_ui_store() {
    let mut h = harness();
    h.type_text("name", "Zażółć").unwrap();
    assert_eq!(h.app().name, "Zażółć");
    assert_eq!(
        h.runtime().ui().text[&zelazo_ir::NodeKey::new("name")].caret,
        "Zażółć".len()
    );
    assert_eq!(h.text("name-text").as_deref(), Some("Zażółć"));
    h.key(Key::Backspace).unwrap();
    assert_eq!(h.app().name, "Zażół");
    h.press_key(Key::Left, Modifiers::SHIFT).unwrap();
    h.press_key(Key::Left, Modifiers::SHIFT).unwrap();
    h.type_text("name", "X").unwrap();
    assert_eq!(h.app().name, "ZażX", "typing replaced the two selected letters");
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    h.key(Key::Char('Q')).unwrap();
    assert_eq!(h.app().name, "Q");
    assert!(matches!(h.type_text("agree", "x"), Err(HarnessError::NotATextField(_))));
    h.assert_clean();
}

#[test]
fn the_keyboard_moves_focus_activates_and_submits() {
    let mut h = harness();
    assert_eq!(
        h.key(Key::Tab).unwrap(),
        KeyOutcome::FocusMoved(zelazo_ir::NodeKey::new("name"))
    );
    h.type_text("name", "Ola").unwrap();
    assert_eq!(
        h.key(Key::Enter).unwrap(),
        KeyOutcome::Message(Msg::Submit("Ola".into()))
    );
    h.key(Key::Space).unwrap();
    assert_eq!(h.app().name, "Ola ", "space types into a text field");
    assert_eq!(
        h.key(Key::Tab).unwrap(),
        KeyOutcome::FocusMoved(zelazo_ir::NodeKey::new("agree"))
    );
    assert_eq!(h.key(Key::Space).unwrap(), KeyOutcome::Message(Msg::Agree(true)));
    assert_eq!(
        h.press_key(Key::Tab, Modifiers::SHIFT).unwrap(),
        KeyOutcome::FocusMoved(zelazo_ir::NodeKey::new("name"))
    );
    let tree = h.tree().unwrap();
    assert!(node(&tree, "name").focused && !node(&tree, "agree").focused);
    assert_eq!(h.key(Key::Escape).unwrap(), KeyOutcome::Ignored);
}

#[test]
fn arrows_move_the_selection_of_a_focused_list_row() {
    let mut h = harness();
    h.click("files-0").unwrap();
    assert_eq!(h.app().selected, Some(0));
    assert_eq!(h.key(Key::Down).unwrap(), KeyOutcome::Message(Msg::Pick(1)));
    assert_eq!(h.key(Key::Down).unwrap(), KeyOutcome::Message(Msg::Pick(2)));
    assert_eq!(
        h.key(Key::Down).unwrap(),
        KeyOutcome::Ignored,
        "the last row has no next one"
    );
    assert_eq!(h.key(Key::Up).unwrap(), KeyOutcome::Message(Msg::Pick(1)));
    assert!(
        h.tree()
            .unwrap()
            .nodes
            .iter()
            .find(|n| n.key.as_str() == "files-1")
            .is_some_and(|n| n.state.selected && n.focused)
    );
}

#[test]
fn hover_repaints_only_the_hovered_control_and_reports_how_little_changed() {
    let mut h = harness();
    h.tree().unwrap();
    h.hover("save").unwrap();
    let tree = h.tree().unwrap();
    assert!(node(&tree, "save").hovered && node(&tree, "save").repainted);
    let repainted: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|n| n.repainted)
        .map(|n| n.key.as_str())
        .collect();
    assert_eq!(repainted, ["save"], "nothing else was redrawn");
    let stats = h.stats().unwrap();
    assert_eq!((stats.damage, stats.damage_regions), (DamageKind::Regions, 1));
    assert!(stats.damage_area_percent < 3.0, "{stats:?}");
    assert_eq!(stats.errors + stats.warnings, 0);
    assert!(stats.skipped > 0 && stats.drawn <= stats.scene.commands);
    h.hover("save").unwrap();
    assert_eq!(
        h.stats().unwrap().damage,
        DamageKind::None,
        "hovering the same node again changes nothing"
    );
    h.pointer_leave();
    assert!(!node(&h.tree().unwrap(), "save").hovered);
}

#[test]
fn press_and_release_in_stages_clicks_only_when_released_on_the_same_node() {
    let mut h = harness();
    h.press_down("save").unwrap();
    assert!(node(&h.tree().unwrap(), "save").pressed);
    assert_eq!(h.release("load").unwrap(), None, "released elsewhere: no click");
    h.press_down("save").unwrap();
    assert_eq!(h.release("save").unwrap(), Some(Msg::Save));
    assert_eq!(h.app().saved, 1);
}

#[test]
fn scrolling_is_clamped_to_the_content_and_reported_to_the_application() {
    let mut h = harness();
    let tree = h.tree().unwrap();
    let scroller = node(&tree, "scroller");
    assert!(
        scroller.scroll.as_ref().is_some_and(|s| (s.max_y - 60.0).abs() < 1.0),
        "six 20px lines in a 60px box can scroll by 60: {:?}",
        scroller.scroll
    );
    h.scroll("scroller", 0.0, 30.0).unwrap();
    assert_eq!(h.app().scrolled, (0.0, 30.0));
    h.scroll("scroller", 0.0, 10_000.0).unwrap();
    let max = node(&h.tree().unwrap(), "scroller")
        .scroll
        .as_ref()
        .map_or_default(|s| s.max_y);
    assert_eq!(
        h.app().scrolled.1.to_bits(),
        f64::from(max).to_bits(),
        "never past the end"
    );
    h.scroll("scroller", 0.0, -99_999.0).unwrap();
    assert_eq!(h.app().scrolled.1, 0.0);
}

#[test]
fn tasks_finish_when_the_clock_advances_and_the_log_records_them() {
    let mut h = harness();
    h.click("load").unwrap();
    assert_eq!(h.app().loaded, None);
    assert_eq!(h.advance(16), 1);
    assert_eq!(h.app().loaded, Some(7));
    assert_eq!(h.clock().now_ms(), 16);
    assert_eq!(h.runtime().log().len(), 2);
}

#[test]
fn a_long_scripted_session_never_trips_the_automatic_partial_repaint_check() {
    let mut h = harness();
    h.assert_clean();
    for step in 0..4 {
        h.hover("save").unwrap();
        h.assert_clean();
        h.click("agree").unwrap();
        h.assert_clean();
        h.type_text("name", "ab").unwrap();
        h.assert_clean();
        h.click(format!("files-{}", step % 3).as_str()).unwrap();
        h.assert_clean();
        h.scroll("scroller", 0.0, 17.0).unwrap();
        h.assert_clean();
        h.key(Key::Tab).unwrap();
        h.assert_clean();
        h.pointer_leave();
        h.assert_clean();
    }
    assert!(!h.diagnostics().unwrap().has(Code::RepaintMismatch));
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!("zelazo-test-{tag}-{}-{nanos}", std::process::id()))
}

#[test]
fn every_registered_screen_is_photographed_in_every_theme_under_a_stable_name() {
    let mut registry = Registry::new();
    registry
        .add(ScreenCase::new("settings", "empty", |theme, (w, h)| {
            Harness::new(Form::default()).theme(theme).size(w, h)
        }))
        .unwrap();
    registry
        .add(ScreenCase::new("settings", "filled", |theme, (w, h)| {
            let mut harness = Harness::new(Form::default()).theme(theme).size(w, h);
            harness.type_text("name", "Ola").unwrap();
            harness.click("agree").unwrap();
            harness
        }))
        .unwrap();
    assert!(matches!(
        registry.add(ScreenCase::new("settings", "empty", |t, (w, h)| Harness::new(
            Form::default()
        )
        .theme(t)
        .size(w, h))),
        Err(HarnessError::DuplicateScreen { .. })
    ));
    assert!(matches!(
        registry.add(ScreenCase::new("bad name", "x", |t, (w, h)| Harness::new(
            Form::default()
        )
        .theme(t)
        .size(w, h))),
        Err(HarnessError::InvalidName(_))
    ));
    assert_eq!(registry.len(), 2);
    let form = |theme, (w, h)| Harness::new(Form::default()).theme(theme).size(w, h);
    let mut twins = Registry::new();
    twins.add(ScreenCase::new("a", "b__c", form)).unwrap();
    assert!(
        twins.add(ScreenCase::new("a__b", "c", form)).is_err(),
        "both would be written to `a__b__c__dark.png`"
    );

    let directory = temp_dir("capture");
    let manifest = registry
        .capture_all(&[Theme::dark(), Theme::light()], &[1.0, 2.0], (400, 520), &directory)
        .unwrap();
    let names: Vec<&str> = manifest.shots.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "settings__empty__dark",
            "settings__empty__dark__x2",
            "settings__empty__light",
            "settings__empty__light__x2",
            "settings__filled__dark",
            "settings__filled__dark__x2",
            "settings__filled__light",
            "settings__filled__light__x2"
        ]
    );
    for shot in &manifest.shots {
        let picture = Frame::from_png(&std::fs::read(directory.join(&shot.png)).unwrap()).unwrap();
        let pixels = |units: u32| (units as f32 * shot.scale) as u32;
        assert_eq!(
            (picture.width(), picture.height()),
            (pixels(400), pixels(520)),
            "{}",
            shot.name
        );
        let tree: TreeDump =
            serde_json::from_str(&std::fs::read_to_string(directory.join(&shot.tree)).unwrap()).unwrap();
        assert_eq!(
            (tree.theme.as_str(), shot.errors + shot.warnings),
            (shot.theme.as_str(), 0)
        );
        // A press by key builds a frame to see what lies at its point, so only an untouched screen is a first frame,
        // or one shot at another scale, which lays out and paints anew.
        let first = if shot.state == "empty" || !shot.name.ends_with(&shot.theme) {
            "initial"
        } else {
            "regions"
        };
        assert!(
            std::fs::read_to_string(directory.join(&shot.stats))
                .unwrap()
                .contains(&format!("\"damage\": \"{first}\""))
        );
    }
    let stored: Manifest =
        serde_json::from_str(&std::fs::read_to_string(directory.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(stored, manifest);
    let filled = std::fs::read(directory.join("settings__filled__dark.png")).unwrap();
    let empty = std::fs::read(directory.join("settings__empty__dark.png")).unwrap();
    assert_ne!(filled, empty);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn sweep_clicks_every_enabled_control_and_reports_the_ones_that_break_something() {
    let report = sweep(harness).unwrap();
    let visited: Vec<&str> = report.visited.iter().map(zelazo_ir::NodeKey::as_str).collect();
    assert!(
        visited.contains(&"save")
            && visited.contains(&"agree")
            && visited.contains(&"files-2")
            && !visited.contains(&"locked")
    );
    assert!(report.problems.is_empty(), "{:?}", report.problems);

    struct Trap(bool);
    impl App for Trap {
        type Msg = ();

        fn update(&mut self, (): ()) -> Task<()> {
            self.0 = true;
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<()> {
            let mut root = Element::container("root").child(button(cx, "go", "Go").on_press(()));
            if self.0 {
                root = root.child(Element::container("dup")).child(Element::container("dup"));
            }
            root
        }
    }
    let report = sweep(|| Harness::new(Trap(false))).unwrap();
    assert_eq!(report.problems.len(), 1);
    assert_eq!(report.problems[0].key.as_str(), "go");
    assert!(report.problems[0].diagnostics.has(Code::DuplicateKey));
}

#[test]
fn scrolling_moves_the_content_on_screen_and_the_partial_repaint_still_matches_a_full_render() {
    let mut h = harness();
    let before = node(&h.tree().unwrap(), "line2").rect.y;
    h.scroll("scroller", 0.0, 30.0).unwrap();
    let tree = h.tree().unwrap();
    assert_eq!(node(&tree, "line2").rect.y, before - 30.0);
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    assert!(node(&tree, "line2").repainted);
    h.scroll("scroller", 0.0, 10_000.0).unwrap();
    assert!(h.tree().unwrap().diagnostics.is_empty());
}
