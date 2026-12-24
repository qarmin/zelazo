use zelazo_app::Key;
use zelazo_example_eguirs::{EguiRs, Msg, demos::Demo};
use zelazo_test::{Harness, Selector};
use zelazo_theme::{Builtin, Theme};

const SIZE: (u32, u32) = (1100, 760);

fn harness(theme: Builtin) -> Harness<EguiRs> {
    Harness::new(EguiRs::new())
        .size(SIZE.0, SIZE.1)
        .theme(Theme::builtin(theme))
}

#[test]
fn every_demo_is_clean_in_every_built_in_theme() {
    for &theme in Builtin::ALL {
        for demo in Demo::ALL {
            let mut h = harness(theme);
            if !h.app().is_open(demo) {
                h.send(Msg::Toggle(demo));
            }
            let tree = h.tree().unwrap();
            assert!(
                tree.diagnostics.is_empty(),
                "{theme:?} {demo:?}: {:?}",
                tree.diagnostics
            );
        }
    }
}

#[test]
fn the_list_opens_and_closes_a_demo() {
    let mut h = harness(Builtin::Dark);
    assert!(!h.app().is_open(Demo::Sliders));
    h.click("open-sliders").unwrap();
    assert!(h.app().is_open(Demo::Sliders));
    h.rect("windows-sliders").unwrap();
    h.click("windows-sliders-close").unwrap();
    assert!(!h.app().is_open(Demo::Sliders));
    h.assert_clean();
}

#[test]
fn a_modal_blocks_the_window_until_it_is_answered() {
    let mut h = harness(Builtin::Dark);
    h.send(Msg::Toggle(Demo::Modals));
    h.click("md-open-confirm").unwrap();
    h.rect("md-confirm").unwrap();
    h.click("md-confirm-yes").unwrap();
    h.rect("md-confirm").unwrap_err();
    assert_eq!(h.text("md-answer").as_deref(), Some("You said yes"));
    h.assert_clean();
}

#[test]
fn a_window_follows_its_title_bar_when_dragged() {
    let mut h = harness(Builtin::Dark);
    let before = h.rect("windows-widget-gallery").unwrap();
    let title = h.rect("windows-widget-gallery-title").unwrap();
    let (x, y) = (title.x + 40.0, title.y + title.height / 2.0);
    h.drag(Selector::Point(x, y), Selector::Point(x + 120.0, y + 60.0))
        .unwrap();
    let after = h.rect("windows-widget-gallery").unwrap();
    assert!(
        (after.x - before.x - 120.0).abs() < 2.0 && (after.y - before.y - 60.0).abs() < 2.0,
        "{before:?} -> {after:?}"
    );
    h.assert_clean();
}

#[test]
fn a_window_dragged_half_out_of_its_area_is_cut_at_the_edge_without_a_warning() {
    let mut h = harness(Builtin::Dark);
    let area = h.rect("windows").unwrap();
    let title = h.rect("windows-widget-gallery-title").unwrap();
    let (x, y) = (title.x + 40.0, title.y + title.height / 2.0);
    h.drag(Selector::Point(x, y), Selector::Point(area.right() - 20.0, y))
        .unwrap();
    let window = h.rect("windows-widget-gallery").unwrap();
    assert!(window.right() > area.right() + 50.0, "{window:?} in {area:?}");
    h.assert_clean();
}

fn open_demo(demo: Demo) -> Harness<EguiRs> {
    let mut h = Harness::new(EguiRs::showing(demo)).size(SIZE.0, SIZE.1);
    h.assert_clean();
    h
}

#[test]
fn a_popup_opens_next_to_its_anchor_and_closes_on_a_click_inside() {
    let mut h = open_demo(Demo::Popups);
    h.click("pop-open").unwrap();
    let anchor = h.rect("pop-anchor").unwrap();
    let popup = h.rect("pop-popup").unwrap();
    assert!(
        popup.y > anchor.y + anchor.height,
        "below the anchor: {anchor:?} {popup:?}"
    );
    h.click("pop-popup-open").unwrap();
    h.rect("pop-popup").unwrap_err();
    h.assert_clean();
}

#[test]
fn a_right_click_opens_the_context_menu_and_a_pick_closes_it() {
    let mut h = open_demo(Demo::Popups);
    let area = h.rect("pop-area").unwrap();
    h.context_click(Selector::Point(area.x + 20.0, area.y + 20.0)).unwrap();
    h.rect("pop-menu").unwrap();
    h.click("pop-menu-item-1").unwrap();
    assert_eq!(h.text("pop-picked").as_deref(), Some("Picked: Rename"));
    h.rect("pop-menu").unwrap_err();
}

#[test]
fn painting_with_a_drag_adds_a_line() {
    let mut h = open_demo(Demo::Painting);
    let canvas = h.rect("paint-canvas").unwrap();
    h.drag(
        Selector::Point(canvas.x + 30.0, canvas.y + 30.0),
        Selector::Point(canvas.x + 120.0, canvas.y + 90.0),
    )
    .unwrap();
    h.rect("paint-line-0").unwrap();
    h.click("paint-clear").unwrap();
    h.rect("paint-line-0").unwrap_err();
}

#[test]
fn dragging_a_control_point_bends_the_curve() {
    let mut h = open_demo(Demo::PaintBezier);
    let handle = h.rect("pb-handle-1").unwrap();
    let (x, y) = (handle.x + handle.width / 2.0, handle.y + handle.height / 2.0);
    h.drag(Selector::Point(x, y), Selector::Point(x + 40.0, y + 30.0))
        .unwrap();
    let moved = h.rect("pb-handle-1").unwrap();
    assert!(
        (moved.x - handle.x - 40.0).abs() < 2.0 && (moved.y - handle.y - 30.0).abs() < 2.0,
        "{handle:?} -> {moved:?}"
    );
}

#[test]
fn dragging_an_item_moves_it_to_another_column() {
    let mut h = open_demo(Demo::DragAndDrop);
    let item = h.rect("dd-item-0-0").unwrap();
    let target = h.rect("dd-item-1-0").unwrap();
    h.drag(
        Selector::Point(item.x + 10.0, item.y + 10.0),
        Selector::Point(target.x + 10.0, target.y + 10.0),
    )
    .unwrap();
    assert_eq!(h.text("dd-text-1-0").unwrap(), "Item A");
    h.rect("dd-item-1-3").unwrap();
    h.rect("dd-item-0-3").unwrap_err();
}

#[test]
fn a_column_that_got_more_items_grows_with_them() {
    let mut h = open_demo(Demo::DragAndDrop);
    for _ in 0..3 {
        let item = h.rect("dd-item-0-0").unwrap();
        let target = h.rect("dd-item-1-0").unwrap();
        h.drag(
            Selector::Point(item.x + 10.0, item.y + 10.0),
            Selector::Point(target.x + 10.0, target.y + 10.0),
        )
        .unwrap();
    }
    h.rect("dd-item-1-5").unwrap();
    h.assert_clean();
}

#[test]
fn dancing_strings_draw_and_color_on_request() {
    let mut h = open_demo(Demo::DancingStrings);
    h.rect("ds-0").unwrap();
    h.click("ds-colored").unwrap();
    h.rect("ds-0-0").unwrap();
    h.rect("ds-0").unwrap_err();
}

#[test]
fn a_window_background_hides_what_lies_below_it() {
    let mut h = open_demo(Demo::Sliders);
    let body = h.rect("windows-sliders").unwrap();
    let hit = h.hovered_at(body.x + 2.0, body.y + 2.0).unwrap();
    assert!(
        hit.as_ref()
            .is_none_or(|key| key.as_str().starts_with("windows-sliders")),
        "{hit:?}"
    );
}

#[test]
fn undo_and_redo_walk_through_the_changes() {
    let mut h = open_demo(Demo::UndoRedo);
    h.click("ur-flag").unwrap();
    h.click("ur-undo").unwrap();
    h.click("ur-redo").unwrap();
    h.click("ur-redo").unwrap_err();
}

#[test]
fn a_prompt_completes_commands_at_its_start_and_people_anywhere() {
    let mut h = open_demo(Demo::Completion);
    h.type_text("cp-prompt", "/he").unwrap();
    h.key(Key::Tab).unwrap();
    h.type_text("cp-prompt", "/cl @al").unwrap();
    h.key(Key::Enter).unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.text("cp-sent").as_deref(), Some("Sent: /help /cl @Alan "));
}

#[test]
fn a_click_inside_the_container_counts_but_its_buttons_keep_their_action() {
    let mut h = open_demo(Demo::InteractiveContainer);
    h.click("ic-add").unwrap();
    assert_eq!(h.text("ic-count").unwrap(), "Count: 100");
    h.click("ic-reset").unwrap();
    assert_eq!(h.text("ic-count").unwrap(), "Count: 0");
    h.click("ic-note").unwrap();
    h.click("ic-container").unwrap();
    assert_eq!(h.text("ic-count").unwrap(), "Count: 1");
}

#[test]
fn the_frame_follows_its_options() {
    let mut h = open_demo(Demo::Frame);
    let before = h.rect("frame-preview").unwrap();
    h.click("frame-fill-1").unwrap();
    h.click("frame-reset").unwrap();
    let after = h.rect("frame-preview").unwrap();
    assert_eq!((before.width, before.height), (after.width, after.height));
}

#[test]
fn hovering_the_label_marks_the_button_and_back() {
    let mut h = open_demo(Demo::Highlighting);
    let before = h.rect("hl-button-frame").unwrap();
    h.hover("hl-label").unwrap();
    h.assert_clean();
    h.hover("hl-button").unwrap();
    h.assert_clean();
    assert_eq!(before, h.rect("hl-button-frame").unwrap());
}

#[test]
fn the_text_layout_follows_its_alignment() {
    let mut h = open_demo(Demo::TextLayout);
    h.click("tl-align-2").unwrap();
    h.click("tl-text-1").unwrap();
    h.assert_clean();
}

#[test]
fn the_font_book_filters_and_picks_a_character() {
    let mut h = open_demo(Demo::FontBook);
    h.rect("fb-41").unwrap();
    h.type_text("fb-filter", "3b1").unwrap();
    h.rect("fb-3b1").unwrap();
    h.rect("fb-41").unwrap_err();
    h.click("fb-3b1").unwrap();
}

#[test]
fn the_strip_cells_take_their_sizes() {
    let mut h = open_demo(Demo::Strip);
    let gold = h.rect("strip-gold").unwrap();
    assert_eq!((gold.width, gold.height), (120.0, 60.0));
    let green = h.rect("strip-green").unwrap();
    assert_eq!(green.width, 70.0);
    let blue = h.rect("strip-blue").unwrap();
    assert_eq!(blue.height, 50.0);
}

#[test]
fn the_scene_zooms_and_resets() {
    let mut h = open_demo(Demo::Scene);
    h.click("scene-in").unwrap();
    assert_eq!(h.text("scene-value").unwrap(), "x2.00");
    h.click("scene-reset").unwrap();
    assert_eq!(h.text("scene-value").unwrap(), "x1.00");
}

#[test]
fn a_pinch_turns_and_scales_the_arrow() {
    let mut h = open_demo(Demo::MultiTouch);
    h.pinch_turn("mt-stage", 1.5, 0.5).unwrap();
    let values = h.text("mt-values").unwrap();
    assert!(values.starts_with("zoom 1.50"), "{values}");
    h.click("mt-reset").unwrap();
    assert!(h.text("mt-values").unwrap().starts_with("zoom 1.00"));
}

#[test]
fn the_misc_sections_open_and_their_widgets_work() {
    let mut h = open_demo(Demo::Misc);
    h.rect("misc-colored").unwrap();
    h.click("misc-sec-checkboxes-header").unwrap();
    h.click("misc-all").unwrap();
    h.rect("misc-item-2").unwrap();
    h.assert_clean();
}

#[test]
fn the_misc_tree_grows_and_shrinks() {
    let mut h = open_demo(Demo::Misc);
    h.click("misc-sec-tree-header").unwrap();
    h.click("misc-tree-add").unwrap();
    h.rect("misc-tree-2-header").unwrap();
    h.click("misc-tree-2-header").unwrap();
    h.click("misc-tree-2-delete").unwrap();
    h.rect("misc-tree-2-header").unwrap_err();
}

#[test]
fn the_last_column_deletes_itself() {
    let mut h = open_demo(Demo::Misc);
    h.click("misc-sec-columns-header").unwrap();
    h.click("misc-col-delete").unwrap();
    h.rect("misc-col-2-text").unwrap_err();
}

#[test]
fn the_cursor_test_lists_every_cursor_and_the_clipboard_test_is_clean() {
    let mut h = open_demo(Demo::CursorTest);
    for index in 0..zelazo_example_eguirs::demos::cursor_test::CURSORS.len() {
        h.rect(format!("cursor-{index}").as_str()).unwrap();
    }
    let rect = h.rect("cursor-3").unwrap();
    assert_eq!(h.cursor_at(rect.x + 5.0, rect.y + 5.0), zelazo_ir::Cursor::Move);
    let mut h = open_demo(Demo::ClipboardTest);
    h.click("cb-copy").unwrap();
    h.assert_clean();
}

#[test]
fn the_grid_aligns_its_columns_under_each_other() {
    let mut h = open_demo(Demo::GridTest);
    let (a, b) = (h.rect("gt-0-1").unwrap(), h.rect("gt-3-1").unwrap());
    assert_eq!(a.x, b.x);
}

#[test]
fn the_layout_test_follows_its_direction_and_wrap() {
    let mut h = open_demo(Demo::LayoutTest);
    let (text, button) = (h.rect("lt-text").unwrap(), h.rect("lt-button").unwrap());
    assert!(button.y > text.y, "top-down puts the button below the text");
    h.click("lt-preset-2").unwrap();
    let (text, button) = (h.rect("lt-text").unwrap(), h.rect("lt-button").unwrap());
    assert!(button.x > text.x || button.y > text.y);
    h.click("lt-direction-3").unwrap();
    let (text, button) = (h.rect("lt-text").unwrap(), h.rect("lt-button").unwrap());
    assert!(button.y < text.y || button.x < text.x, "{text:?} {button:?}");
}

#[test]
fn the_input_history_records_the_events_of_its_box() {
    let mut h = open_demo(Demo::InputHistory);
    h.click("ih-capture").unwrap();
    h.assert_clean();
    let tree = h.tree().unwrap();
    assert!(
        format!("{tree:?}").contains("PointerDown"),
        "no pointer-down in the history"
    );
    h.key(Key::Tab).unwrap();
    assert_ne!(
        h.runtime().ui().focus,
        Some("ih-capture".into()),
        "the keyboard gets out"
    );
    h.click("ih-clear").unwrap();
    assert!(!format!("{:?}", h.tree().unwrap()).contains("PointerDown Primary"));
}

#[test]
fn the_window_options_change_their_own_window() {
    let mut h = open_demo(Demo::WindowOptions);
    h.rect("windows-window-options-collapse").unwrap();
    h.click("wo-collapsible").unwrap();
    h.rect("windows-window-options-collapse").unwrap_err();
    h.click("wo-closable").unwrap();
    h.rect("windows-window-options-close").unwrap_err();
    h.click("wo-resizable").unwrap();
    h.rect("windows-window-options-resize-bottom-right").unwrap_err();
    h.click("wo-title-bar").unwrap();
    h.rect("windows-window-options-title").unwrap_err();
    h.assert_clean();
}

#[test]
fn a_window_is_resized_by_its_corner_and_folded_by_its_chevron() {
    let mut h = open_demo(Demo::Sliders);
    let before = h.rect("windows-sliders").unwrap();
    let corner = h.rect("windows-sliders-resize-bottom-right").unwrap();
    let (x, y) = (corner.x + 4.0, corner.y + 4.0);
    assert_eq!(h.cursor_at(x, y), zelazo_ir::Cursor::NwseResize);
    h.drag(Selector::Point(x, y), Selector::Point(x + 60.0, y - 40.0))
        .unwrap();
    let after = h.rect("windows-sliders").unwrap();
    assert!((after.width - before.width - 60.0).abs() < 2.0, "{before:?} {after:?}");
    assert!(after.height < before.height, "{before:?} {after:?}");
    h.click("windows-sliders-collapse").unwrap();
    assert!(h.rect("windows-sliders").unwrap().height < 60.0);
    h.rect("windows-sliders-body").unwrap_err();
}

#[test]
fn the_top_left_corner_of_a_window_resizes_it_and_its_other_corner_stays() {
    let mut h = open_demo(Demo::Sliders);
    let title = h.rect("windows-sliders-title-text").unwrap();
    let (x, y) = (title.x + 5.0, title.y + 5.0);
    h.drag(Selector::Point(x, y), Selector::Point(x + 80.0, y + 40.0))
        .unwrap();
    let before = h.rect("windows-sliders").unwrap();
    let (x, y) = (before.x + 2.0, before.y + 2.0);
    assert_eq!(h.cursor_at(x, y), zelazo_ir::Cursor::NwseResize);
    h.drag(Selector::Point(x, y), Selector::Point(x - 40.0, y + 25.0))
        .unwrap();
    let after = h.rect("windows-sliders").unwrap();
    assert_eq!((after.x, after.y), (before.x - 40.0, before.y + 25.0));
    assert!((after.right() - before.right()).abs() < 1.0, "{before:?} {after:?}");
    assert!((after.bottom() - before.bottom()).abs() < 1.0, "{before:?} {after:?}");
    h.assert_clean();
}

#[test]
fn an_anchored_window_stays_at_its_corner_when_the_app_window_changes_its_size() {
    let mut h = open_demo(Demo::WindowOptions);
    h.click("wo-corner-3").unwrap();
    let gaps = |h: &mut Harness<_>| {
        let (area, window) = (h.rect("windows").unwrap(), h.rect("windows-window-options").unwrap());
        (area.right() - window.right(), area.bottom() - window.bottom())
    };
    assert_eq!(gaps(&mut h), (12.0, 12.0));
    let before = h.rect("windows-window-options").unwrap();
    h.resize(1100, 700);
    assert_eq!(gaps(&mut h), (12.0, 12.0));
    assert_ne!(h.rect("windows-window-options").unwrap(), before);
    for held in ["resize-right", "resize-bottom", "resize-bottom-right"] {
        h.rect(format!("windows-window-options-{held}").as_str()).unwrap_err();
    }
    h.click("wo-anchored").unwrap();
    h.rect("windows-window-options-resize-right").unwrap();
    h.assert_clean();
}

#[test]
fn a_raised_window_keeps_the_scroll_of_its_content() {
    let mut h = open_demo(Demo::WidgetGallery);
    let corner = h.rect("windows-widget-gallery-resize-bottom-right").unwrap();
    let (x, y) = (corner.x + 4.0, corner.y + 4.0);
    h.drag(Selector::Point(x, y), Selector::Point(x, y - 200.0)).unwrap();
    h.scroll("windows-widget-gallery-body", 0.0, 60.0).unwrap();
    let scrolled = |h: &Harness<EguiRs>| {
        h.runtime()
            .ui()
            .scroll
            .get(&"windows-widget-gallery-body".into())
            .copied()
    };
    let before = scrolled(&h).unwrap();
    assert_eq!(before.y, 60.0);
    h.send(Msg::Windows(zelazo_widgets::WindowInput::Raise("sliders".to_owned())));
    h.send(Msg::Windows(zelazo_widgets::WindowInput::Raise(
        "widget-gallery".to_owned(),
    )));
    h.tree().unwrap();
    assert_eq!(scrolled(&h), Some(before));
}

#[test]
fn the_text_of_the_resize_demo_reflows_with_the_window() {
    let mut h = open_demo(Demo::WindowResize);
    let before = h.rect("wr-wrapped").unwrap();
    let corner = h.rect("windows-window-resize-resize-bottom-right").unwrap();
    let (x, y) = (corner.x + 4.0, corner.y + 4.0);
    h.drag(Selector::Point(x, y), Selector::Point(x + 120.0, y)).unwrap();
    let after = h.rect("wr-wrapped").unwrap();
    assert!(
        after.width > before.width && after.height < before.height,
        "{before:?} {after:?}"
    );
}

#[test]
fn a_narrow_window_wraps_its_buttons_instead_of_pushing_them_out() {
    let mut h = open_demo(Demo::ClipboardTest);
    let corner = h.rect("windows-clipboard-test-resize-bottom-right").unwrap();
    let (x, y) = (corner.x + 4.0, corner.y + 4.0);
    h.drag(Selector::Point(x, y), Selector::Point(x - 230.0, y)).unwrap();
    h.assert_clean();
    let window = h.rect("windows-clipboard-test").unwrap();
    for key in ["cb-copy", "cb-paste"] {
        let button = h.rect(key).unwrap();
        assert!(
            button.x + button.width <= window.x + window.width + 1.0,
            "{key} {button:?} outside {window:?}"
        );
        let label = h.rect(format!("{key}-label").as_str()).unwrap();
        assert!(label.width >= 30.0, "{key} label squeezed to {label:?}");
    }
}

#[test]
fn the_misc_boxes_follow_their_sliders_and_the_repaint_ticks_count() {
    let mut h = open_demo(Demo::Misc);
    h.click("misc-sec-boxes-header").unwrap();
    h.rect("misc-box-0").unwrap();
    h.click("misc-sec-repaint-header").unwrap();
    h.click("misc-continuous").unwrap();
    h.assert_clean();
    h.click("misc-sec-header-header").unwrap();
    h.click("misc-inner-header").unwrap();
    h.rect("misc-inner-text").unwrap();
}

fn fills_and_borders(h: &mut Harness<EguiRs>, key: &str) -> Vec<String> {
    let (list, _) = h.display_list().expect("a display list");
    list.commands
        .iter()
        .filter(|command| command.key.as_str() == key)
        .map(|command| format!("{:?}", command.op))
        .collect()
}

#[test]
fn hovering_a_text_area_or_an_editor_changes_nothing_and_a_field_changes_only_its_border() {
    let mut h = open_demo(Demo::CodeExample);
    let editor = h.rect("ce-editor").unwrap();
    let before = fills_and_borders(&mut h, "ce-editor");
    assert!(!before.is_empty());
    h.hover(Selector::Point(editor.x + 40.0, editor.y + 40.0)).unwrap();
    assert_eq!(
        before,
        fills_and_borders(&mut h, "ce-editor"),
        "the editor must look the same under the pointer"
    );

    let mut h = open_demo(Demo::Password);
    let field = h.rect("pw-field").unwrap();
    let before = fills_and_borders(&mut h, "pw-field");
    h.hover(Selector::Point(field.x + 10.0, field.y + 10.0)).unwrap();
    let after = fills_and_borders(&mut h, "pw-field");
    assert_ne!(before, after, "the border of a field lights under the pointer");
    let fill = |ops: &[String]| {
        ops.iter()
            .filter(|op| op.starts_with("Fill"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(fill(&before), fill(&after), "but not its fill");
}

#[test]
fn every_tab_stop_of_every_demo_hears_the_keyboard() {
    let mut deaf = std::collections::BTreeSet::new();
    for demo in Demo::ALL {
        let mut h = harness(Builtin::Dark);
        if !h.app().is_open(demo) {
            h.send(Msg::Toggle(demo));
        }
        let tree = h.tree().unwrap();
        deaf.extend(
            tree.deaf_tab_stops()
                .into_iter()
                .map(|node| format!("{} {:?}", node.key, node.listens)),
        );
    }
    assert!(deaf.is_empty(), "{deaf:#?}");
}

#[test]
fn the_misc_text_turns_and_its_box_follows_the_corner() {
    let mut h = open_demo(Demo::Misc);
    for section in ["layout", "rotation", "icons", "resize"] {
        h.click(format!("misc-sec-{section}-header").as_str()).unwrap();
        h.assert_clean();
    }
    h.focus("misc-rotation-angle").unwrap();
    h.key(Key::End).unwrap();
    assert_eq!(h.text("misc-rotation-value").as_deref(), Some("360\u{b0}"));
    let before = h.rect("misc-resize").unwrap();
    h.focus("misc-resize-grip").unwrap();
    h.key(Key::Down).unwrap();
    h.key(Key::Left).unwrap();
    let after = h.rect("misc-resize").unwrap();
    assert_eq!((after.width, after.height), (before.width - 10.0, before.height + 10.0));
    h.assert_clean();
}
