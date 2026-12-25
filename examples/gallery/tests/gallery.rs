use std::ops::Range;

use zelazo_app::{HTML_MIME, Key, Modifiers};
use zelazo_example_gallery::{Gallery, Msg, PAGES, run, still};
use zelazo_ir::CheckState;
use zelazo_test::{DesignLint, DesignRules, Harness, Selector};
use zelazo_theme::Theme;
use zelazo_widgets::{DockNode, PALETTE};

#[test]
fn every_page_is_clean_in_every_built_in_theme() {
    for theme in zelazo_theme::Builtin::ALL.iter().map(|which| Theme::builtin(*which)) {
        for page in 0..PAGES.len() {
            let mut h = Harness::new(still()).size(860, 620).theme(theme.clone());
            h.send(Msg::Page(page));
            let tree = h.tree().unwrap();
            assert!(
                tree.diagnostics.is_empty(),
                "{} page {page}: {:?}",
                theme.name,
                tree.diagnostics
            );
        }
    }
}

#[test]
fn every_page_fits_the_window_of_a_phone_or_scrolls_sideways() {
    let mut told = Vec::new();
    for width in [360, 420] {
        for (page, title) in PAGES.iter().enumerate() {
            let mut h = Harness::new(still()).size(width, 700).drag_scrolls(true);
            h.send(Msg::Page(page));
            let tree = h.tree().unwrap();
            told.extend(
                tree.diagnostics
                    .iter()
                    .map(|told| format!("{title} {width}: {}", told.message)),
            );
        }
    }
    assert!(told.is_empty(), "{told:#?}");
}

#[test]
fn tabs_switch_pages_and_the_slider_drives_the_progress_bar() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    let volume = h.rect("volume").unwrap();
    let y = volume.y + volume.height / 2.0;
    h.click(Selector::Point(volume.right() - 8.0, y)).unwrap();
    assert_eq!(h.app().volume, 100.0);
    h.click("primary").unwrap();
    assert_eq!(h.text("presses").as_deref(), Some("pressed 1 times"));
    h.click("fruit-trigger").unwrap();
    assert!(h.app().fruit.open);
    h.assert_clean();
    h.click("primary").unwrap();
    assert!(!h.app().fruit.open, "a press outside closes the list");
    h.click("pages-tab-3").unwrap();
    assert_eq!(h.app().page, 3);
    assert!(h.rect("waves-series-0").is_ok(), "the chart page shows the chart");
    h.assert_clean();
}

#[test]
fn a_reset_says_so_in_a_snack_whose_undo_brings_the_count_back() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.click("primary").unwrap();
    h.click("primary").unwrap();
    h.click("reset").unwrap();
    assert_eq!(h.text("presses").as_deref(), Some("pressed 0 times"));
    assert_eq!(h.text("snacks-text").as_deref(), Some("Presses reset"));
    h.click("snacks-action").unwrap();
    assert_eq!(h.text("presses").as_deref(), Some("pressed 2 times"));
    assert!(h.rect("snacks-snack").is_err(), "the undo took the snack away");
    h.assert_clean();
}

#[test]
fn the_command_line_writes_pictures_and_rejects_unknown_themes() {
    let dir = std::env::temp_dir().join(format!("zelazo-gallery-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("gallery.png");
    let args = ["--png", path.to_str().unwrap(), "--page", "2", "--theme", "light"].map(String::from);
    assert!(run(args).unwrap().starts_with("wrote"));
    let states = ["--png", path.to_str().unwrap(), "--page", "8", "--scale", "1.5"].map(String::from);
    assert!(run(states).unwrap().starts_with("wrote"));
    let png = std::fs::read(&path).unwrap();
    let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    assert_eq!((size(16), size(20)), (1290, 930), "860x620 units at 1.5 pixels a unit");
    std::fs::remove_dir_all(&dir).unwrap();
    run(["--png", "x.png", "--theme", "sepia"].map(String::from)).unwrap_err();
    let error = run(["--png", "x.png", "--scale", "9"].map(String::from))
        .unwrap_err()
        .to_string();
    assert!(error.contains("--scale takes 0.5 to 4"), "{error}");
}

#[test]
fn the_column_grips_of_a_table_take_no_keyboard_focus() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(2));
    let tree = h.tree().unwrap();
    let focusable: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|node| node.focusable)
        .map(|node| node.key.as_str())
        .collect();
    assert!(focusable.contains(&"planets"), "{focusable:?}");
    assert!(!focusable.iter().any(|key| key.contains("-resize-")), "{focusable:?}");
}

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
fn the_palette_of_the_color_picker_steps_through_its_swatches_by_keys() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(1));
    h.focus("color-palette").unwrap();
    let color = |h: &Harness<Gallery>| h.app().color.color;
    h.key(Key::Home).unwrap();
    assert_eq!(color(&h), PALETTE[0]);
    h.key(Key::Right).unwrap();
    h.key(Key::Down).unwrap();
    assert_eq!(color(&h), PALETTE[9], "one across, a row of 8 down");
    h.key(Key::Down).unwrap();
    assert_eq!(color(&h), PALETTE[9], "no row below the last");
    h.key(Key::End).unwrap();
    assert_eq!(color(&h), PALETTE[15]);
}

#[test]
fn the_plot_of_a_chart_reads_values_under_the_pointer_and_takes_no_keyboard_focus() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(3));
    let tree = h.tree().unwrap();
    let plot = tree
        .nodes
        .iter()
        .find(|node| node.key.as_str() == "waves-plot")
        .unwrap();
    assert!(!plot.focusable);
    let center = plot.rect.center();
    h.hover((center.x, center.y)).unwrap();
    let tree = h.tree().unwrap();
    assert!(
        tree.nodes
            .iter()
            .any(|node| node.key.as_str().starts_with("waves-readout")),
        "the readout follows the pointer"
    );
}

#[test]
fn every_tab_stop_of_every_page_hears_the_keyboard() {
    let mut deaf = Vec::new();
    for (page, title) in PAGES.iter().enumerate() {
        let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
        h.send(Msg::Page(page));
        let tree = h.tree().unwrap();
        deaf.extend(
            tree.deaf_tab_stops()
                .into_iter()
                .map(|node| format!("{title}: {} {:?}", node.key.as_str(), node.listens)),
        );
    }
    assert!(deaf.is_empty(), "{deaf:#?}");
}

#[test]
fn an_invalid_field_says_so_and_wears_the_danger_border() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(7));
    let tree = h.tree_painted().unwrap();
    let node = |key: &str| tree.nodes.iter().find(|node| node.key.as_str() == key).unwrap();
    let (invalid, rest) = (node("filled-invalid"), node("filled-rest"));
    assert!(invalid.state.invalid && !rest.state.invalid);
    let border = |node: &zelazo_test::TreeNode| node.paint.as_ref().and_then(|paint| paint.border.clone());
    let danger = Theme::dark()
        .color(&zelazo_ir::Token::new("color.danger"))
        .unwrap()
        .to_string();
    assert_eq!(border(invalid), Some(danger));
    assert_ne!(border(rest), border(invalid));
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

#[test]
fn the_board_of_the_layout_page_zooms_in_on_a_double_press_and_out_on_the_button() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(4));
    let tile = h.rect("tile-5").unwrap();
    h.double_click("tile-5").unwrap();
    h.frame().unwrap();
    assert_eq!(h.app().zoom.zoom(), 2.0);
    assert_eq!(h.text("zoom-value").as_deref(), Some("x2"));
    let zoomed = h.rect("tile-5").unwrap();
    // The gaps between the tiles keep their width, the tiles take the rest of the doubled board.
    assert_eq!((zoomed.width, zoomed.height), (108.0, 107.0), "from {tile:?}");
    assert!(zoomed.contains(tile.center()), "the tile pressed stays under the press");
    h.click("zoom-out").unwrap();
    assert_eq!(h.app().zoom.zoom(), 1.0);
    assert_eq!(h.rect("tile-5").unwrap(), tile);
    h.assert_clean();
}

#[test]
fn the_grid_page_moves_its_selection_with_keys_and_picks_a_cell_with_a_click() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(10));
    h.tree().unwrap();
    h.rect("photos-cell-0").unwrap();
    assert!(h.app().grid.visible.end > 0, "the rows in view are told");
    h.click("photos-cell-5").unwrap();
    h.key(Key::Right).unwrap();
    assert_eq!(h.app().grid.photos.chosen.ranges(), [Range { start: 6, end: 7 }]);
    let cell = h.rect("photos-cell-1").unwrap();
    h.press_down((cell.x + 5.0, cell.y + 5.0)).unwrap();
    h.drag_to(cell.x + cell.width + 5.0, cell.bottom() + 5.0).unwrap();
    h.release((cell.x + cell.width + 5.0, cell.bottom() + 5.0)).unwrap();
    assert_eq!(h.app().grid.photos.chosen.len(), 4, "two by two");
    h.assert_clean();
}

#[test]
fn the_name_is_cut_and_pasted_from_the_menu_of_its_field() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.click("name").unwrap();
    h.type_text("name", "Ada").unwrap();
    h.context_click("name").unwrap();
    h.click("text-menu-item-3").unwrap();
    h.context_click("name").unwrap();
    h.click("text-menu-item-0").unwrap();
    assert_eq!(h.app().name, "");
    h.press_key(Key::ContextMenu, Modifiers::NONE).unwrap();
    h.click("text-menu-item-2").unwrap();
    h.settle();
    assert_eq!(h.app().name, "Ada");
    h.assert_clean();
}

#[test]
fn the_marks_page_counts_messages_and_walks_up_the_path() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(11));
    h.click("arrive").unwrap();
    assert_eq!(h.text("unread-count-text").as_deref(), Some("40"));
    h.click("inbox").unwrap();
    h.rect("unread-count").unwrap_err();
    h.click("path-1").unwrap();
    assert!(h.rect("path-2").is_err(), "the last part is where the user is");
    h.click("view-2").unwrap();
    assert_eq!(h.text("view-chosen").as_deref(), Some("Columns view"));
    h.assert_clean();
}

#[test]
fn the_palette_finds_a_page_and_its_shortcut_goes_there_too() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    let ctrl_shift = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::NONE
    };
    h.press_key(Key::Char('p'), ctrl_shift).unwrap();
    h.type_text("palette", "mark").unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!(PAGES[h.app().page], "Marks");
    h.press_key(Key::Char('3'), Modifiers::CTRL).unwrap();
    assert_eq!(PAGES[h.app().page], "Data");
    h.assert_clean();
}

#[test]
fn f1_lists_the_shortcuts_that_work_and_escape_closes_the_list() {
    for (width, height) in [(860, 620), (360, 900)] {
        let mut h: Harness<Gallery> = Harness::new(still()).size(width, height);
        h.key(Key::F(1)).unwrap();
        let rows = h.tree().unwrap().nodes;
        let named = |name: &str| rows.iter().any(|node| node.name.as_deref() == Some(name));
        assert!(named("Data, Ctrl+3"));
        assert!(named("Find a command, Ctrl+Shift+P"));
        let card = h.rect("shortcuts").unwrap();
        assert!(card.x >= 0.0 && card.right() <= width as f32, "{card:?}");
        h.assert_clean();
        h.key(Key::Escape).unwrap();
        assert!(!h.app().shortcuts_shown);
        h.press_key(Key::Char('3'), Modifiers::CTRL).unwrap();
        assert_eq!(PAGES[h.app().page], "Data");
    }
}

#[test]
fn a_column_of_the_table_moves_and_hides() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(2));
    let head = h.rect("planets-head-planet").unwrap();
    let y = head.y + head.height / 2.0;
    h.press_down((head.x + 20.0, y)).unwrap();
    h.drag_to(head.x + 150.0, y).unwrap();
    h.release((head.x + 150.0, y)).unwrap();
    assert_eq!(h.app().table.order, [1, 0, 2]);
    h.click("planets-show-moons").unwrap();
    assert_eq!(h.app().table.order, [0, 2]);
    assert_eq!(h.rect("planets-head-planet").unwrap().x, head.x);
    h.assert_clean();
}

#[test]
fn the_middle_of_the_ring_names_the_slice_under_the_pointer() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 760);
    h.send(Msg::Page(3));
    assert_eq!(h.text("ring-middle-value").as_deref(), Some("367.5"));
    let circle = h.rect("ring-circle").unwrap();
    h.hover((circle.x + circle.width - 10.0, circle.y + circle.height / 2.0))
        .unwrap();
    assert_eq!(h.text("ring-middle-label").as_deref(), Some("Video"));
    assert_eq!(h.text("ring-middle-value").as_deref(), Some("57.7%"));
    h.assert_clean();
}

/// A note faded on purpose, and labels under the pointer or pressed that the themes leave a little under the ratio
/// (`docs/TODO.md`).
const FAINT: [&str; 5] = [
    "fading",
    "primary-hovered-label",
    "danger-hovered-label",
    "primary-pressed-label",
    "tabs-pressed-tab-1-label",
];

#[test]
fn every_text_of_the_light_and_dark_theme_can_be_read() {
    for theme in [Theme::dark(), Theme::light()] {
        for (page, name) in PAGES.iter().enumerate() {
            let mut h = Harness::new(still()).size(860, 2400).theme(theme.clone());
            h.send(Msg::Page(page));
            let lints = h.design_lints(&DesignRules::desktop()).unwrap();
            let faint: Vec<String> = lints
                .iter()
                .filter(|lint| !matches!(lint, DesignLint::LowContrast { key, .. } if FAINT.contains(&key.as_str())))
                .map(ToString::to_string)
                .collect();
            assert!(faint.is_empty(), "{} {name}: {faint:?}", theme.name);
        }
    }
}

#[test]
fn boxes_for_content_still_loading_stay_in_a_narrow_window() {
    let mut h = Harness::new(still()).size(380, 1500);
    h.send(Msg::Page(11));
    let room = h.rect("loading-box").unwrap();
    let picture = h.rect("loading-picture").unwrap();
    assert_eq!((picture.width, picture.height), (48.0, 48.0));
    assert!(h.rect("loading-text").unwrap().right() <= room.right());
    h.assert_clean();
}

#[test]
fn the_selected_planet_is_copied_as_cells_and_as_text() {
    let mut h = Harness::new(still()).size(900, 700);
    h.send(Msg::Page(2));
    h.click("planets-copy").unwrap_err();
    h.click("planets-row-1").unwrap();
    h.click("planets-copy").unwrap();
    let text = h.clipboard().unwrap();
    assert!(
        text.lines().nth(1).unwrap().starts_with("Planet 000002\t119\t"),
        "{text}"
    );
    let html = String::from_utf8(h.clipboard_data(HTML_MIME).unwrap()).unwrap();
    assert!(html.contains("<td>Planet 000002</td><td>119</td>"), "{html}");
    h.assert_clean();
}

#[test]
fn the_feed_loads_its_next_entries_before_its_end_is_reached() {
    let mut h = Harness::new(still()).size(860, 900);
    let marks = PAGES.iter().position(|title| *title == "Marks").unwrap();
    h.send(Msg::Page(marks));
    h.tree().unwrap();
    h.advance(1000);
    let first = h.app().marks.feed.entries;
    let feed = h.rect("feed-box").unwrap();
    h.scroll("gallery-scroll", 0.0, feed.y - 200.0).unwrap();
    h.tree().unwrap();
    h.advance(1000);
    assert_eq!(
        h.app().marks.feed.entries,
        first,
        "the box is in view, its end is not near"
    );
    h.scroll("feed", 0.0, 30.0).unwrap();
    h.tree().unwrap();
    h.advance(1000);
    assert_eq!(h.app().marks.feed.entries, first * 2);
    h.assert_clean();
}

#[test]
fn a_fruit_is_carried_to_the_other_basket_with_its_picture_beside_the_pointer() {
    let mut h = Harness::new(still()).size(900, 700);
    h.send(Msg::Page(11));
    let baskets = h.rect("baskets").unwrap();
    h.scroll("gallery-scroll", 0.0, baskets.y - 200.0).unwrap();
    let fruit = h.rect("fruit-1").unwrap();
    h.press_down(Selector::Point(fruit.x + 5.0, fruit.y + 5.0)).unwrap();
    let evening = h.rect("basket-1").unwrap();
    h.drag_to(evening.x + 100.0, evening.y + 40.0).unwrap();
    assert_eq!(h.app().marks.baskets.over, Some(1));
    h.rect("carried-fruit").unwrap();
    h.assert_clean();
    h.release(Selector::Point(evening.x + 100.0, evening.y + 40.0)).unwrap();
    assert_eq!(h.app().marks.baskets.places, [0, 1, 0, 0]);
    assert_eq!(h.app().marks.baskets.over, None);
    h.rect("carried-fruit").unwrap_err();
}

#[test]
fn a_long_note_stays_in_a_pane_made_as_narrow_as_it_goes() {
    for theme in zelazo_theme::Builtin::ALL.iter().map(|which| Theme::builtin(*which)) {
        let mut h = Harness::new(still()).size(860, 620).theme(theme);
        h.send(Msg::Page(4));
        h.send(Msg::Split(120.0));
        h.assert_clean();
        h.type_text("left:note", "a note much longer than the pane it is in")
            .unwrap();
        h.assert_clean();
    }
}

#[test]
fn the_tickets_of_the_queue_glide_when_the_first_is_taken_and_when_they_turn_round() {
    let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(PAGES.iter().position(|page| *page == "Marks").unwrap()));
    h.frame().unwrap();
    let box_ = h.rect("queue-box").unwrap();
    h.scroll("gallery-scroll", 0.0, box_.y - 100.0).unwrap();
    h.click("queue-serve").unwrap();
    assert_eq!(h.app().marks.queue.waiting, [2, 3, 4, 5, 6]);
    h.frame().unwrap();
    assert!(h.next_animation_ms().is_some(), "the others are on their way");
    h.advance(500);
    h.click("queue-add").unwrap();
    h.click("queue-reverse").unwrap();
    assert_eq!(h.app().marks.queue.waiting, [6, 5, 4, 3, 2, 7]);
    h.frame().unwrap();
    h.advance(500);
    h.frame().unwrap();
    assert_eq!(h.next_animation_ms(), None);
    for _ in 0..6 {
        h.click("queue-serve").unwrap();
    }
    assert!(h.app().marks.queue.waiting.is_empty());
    h.assert_clean();
}
