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
