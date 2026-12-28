use zelazo_example_eguirs::{EguiRs, Msg, demos::Demo};
use zelazo_test::{Harness, Selector};
use zelazo_theme::Builtin;

use super::{harness, open_demo};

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
