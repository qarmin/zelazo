use zelazo_app::Key;
use zelazo_example_gallery::{Gallery, Msg, still};
use zelazo_ir::CheckState;
use zelazo_test::{Harness, Selector};
use zelazo_widgets::DockNode;

#[test]
fn a_dock_divider_with_the_focus_moves_by_the_arrow_keys() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(5));
    let fraction = |h: &Harness<Gallery>| match &h.app().dock.root {
        DockNode::Split { fraction, .. } => *fraction,
        DockNode::Tabs { .. } => f32::NAN,
    };
    h.focus("dock-divider-").unwrap();
    h.key(Key::Right).unwrap();
    assert!((fraction(&h) - 0.35).abs() < 1e-3, "{}", fraction(&h));
    h.key(Key::Left).unwrap();
    h.key(Key::Left).unwrap();
    assert!((fraction(&h) - 0.25).abs() < 1e-3, "{}", fraction(&h));
    h.key(Key::End).unwrap();
    assert_eq!(fraction(&h), 0.9, "as far as the dock lets a split go");
}

#[test]
fn the_view_menu_shows_which_panels_of_the_dock_are_open_and_switches_them() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(5));
    let notes = "menu-1-menu-item-3";
    let checked = |h: &Harness<Gallery>| {
        h.runtime()
            .node()
            .find(&notes.into())
            .and_then(|item| item.state.checked)
    };
    for (before, after) in [(CheckState::On, CheckState::Off), (CheckState::Off, CheckState::On)] {
        h.click("menu-1").unwrap();
        assert_eq!(checked(&h), Some(before));
        h.click(notes).unwrap();
        assert_eq!(h.app().dock.contains("notes"), after == CheckState::On);
    }
    h.assert_clean();
}

#[test]
fn a_tab_let_go_outside_the_dock_opens_its_panel_in_a_window_and_closing_it_brings_the_panel_back() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(5));
    let dock = h.rect("dock").unwrap();
    h.drag(
        "dock-tab-notes",
        Selector::Point(dock.x + 300.0, dock.y + dock.height + 40.0),
    )
    .unwrap();
    let floating: Vec<_> = h
        .app()
        .dock
        .floating
        .iter()
        .map(|f| (f.panel.clone(), f.window))
        .collect();
    assert_eq!(floating, [("notes".to_owned(), zelazo_widgets::FIRST_DOCK_WINDOW)]);
    h.rect("dock-tab-notes").unwrap_err();
    let window = zelazo_widgets::FIRST_DOCK_WINDOW;
    assert!(h.windows().contains(&window), "{:?}", h.windows());
    assert!(h.select_window(window));
    h.rect("notes-text-0").unwrap();
    h.assert_clean();
    assert!(h.select_window(zelazo_ir::WindowId::MAIN));
    assert!(h.close_window(window));
    assert!(h.app().dock.floating.is_empty());
    assert!(!h.windows().contains(&window));
    let DockNode::Split { second, .. } = &h.app().dock.root else {
        panic!("still split")
    };
    let DockNode::Split { first, .. } = second.as_ref() else {
        panic!("still split")
    };
    assert_eq!(
        first.as_ref(),
        &DockNode::Tabs {
            panels: vec!["main".into(), "notes".into()],
            active: 1
        },
        "back in the group it left, shown"
    );
    h.assert_clean();
}
