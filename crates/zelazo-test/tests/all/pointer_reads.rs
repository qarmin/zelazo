//! A view that asks about the pointer is built again when the answer changes, and `FrameStats::views` says why.

use std::sync::atomic::{AtomicUsize, Ordering};

use zelazo_app::{App, BuildCause, Element, Space, TOOLTIP_DELAY_MS, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{button, column, with_tooltip};

const FIELD: &str = "field";

#[derive(Default)]
struct Page {
    builds: AtomicUsize,
}

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        self.builds.fetch_add(1, Ordering::Relaxed);
        let named = |key: &str| button(cx, key, key).on_press(());
        let asked = if cx.is_pressed("asked") {
            "pressed"
        } else if cx.is_hovered("asked") {
            "hovered"
        } else {
            "asked"
        };
        // Asks for the focus, which the pointer does not change.
        let field = if cx.focused().is_some() { "focused" } else { "not" };
        column(
            cx,
            "page",
            Space::Md,
            [
                button(cx, "asked", asked).on_press(()),
                named("other"),
                named("third"),
                button(cx, FIELD, field).on_press(()),
                with_tooltip(cx, "hinted", named("hinted"), "Hint"),
            ],
        )
    }
}

fn page() -> Harness<Page> {
    let mut h = Harness::new(Page::default()).size(300, 300);
    h.runtime_mut().check_views(false);
    h.focus(FIELD).expect("the field");
    h.frame().expect("a frame");
    h
}

/// Why the view was built while `act` ran, and about which node.
fn builds(h: &mut Harness<Page>, act: impl FnOnce(&mut Harness<Page>)) -> Vec<(BuildCause, Option<String>)> {
    h.frame().expect("a frame");
    let before = h.app().builds.load(Ordering::Relaxed);
    act(h);
    let views = h.stats().expect("a frame").views;
    let made = h.app().builds.load(Ordering::Relaxed) - before;
    if made == 0 {
        return Vec::new();
    }
    let named = views.into_iter();
    named
        .map(|build| (build.cause, build.key.map(|key| key.to_string())))
        .collect()
}

#[test]
fn only_the_node_asked_about_builds_the_view_and_is_named() {
    let mut h = page();
    let pointer = |key: &str| vec![(BuildCause::Pointer, Some(key.to_owned()))];
    assert_eq!(builds(&mut h, |h| h.hover("asked").unwrap()), pointer("asked"));
    assert_eq!(h.text("asked").as_deref(), Some("hovered"));
    assert_eq!(
        builds(&mut h, |h| h.hover("other").unwrap()),
        pointer("asked"),
        "it left"
    );
    assert_eq!(builds(&mut h, |h| h.hover("third").unwrap()), []);
    assert_eq!(builds(&mut h, |h| h.hover("other").unwrap()), []);
    assert_eq!(builds(&mut h, |h| h.hover("asked").unwrap()), pointer("asked"));
    assert_eq!(h.text("asked").as_deref(), Some("hovered"));
}

#[test]
fn a_tooltip_that_comes_is_a_hint_and_no_focus() {
    let mut h = page();
    assert_eq!(builds(&mut h, |h| h.hover("hinted").unwrap()), []);
    let hint = [(BuildCause::Hint, Some("hinted".to_owned()))];
    let shown = builds(&mut h, |h| {
        h.advance(TOOLTIP_DELAY_MS);
    });
    h.rect("hinted-tooltip").unwrap();
    assert_eq!(shown, hint);
    assert_eq!(builds(&mut h, |h| h.hover("other").unwrap()), hint);
}
