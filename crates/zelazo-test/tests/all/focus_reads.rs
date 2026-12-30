//! A field in a view, or one asking for the focus of a node, has the view built again only when that node is concerned.

use std::sync::atomic::{AtomicUsize, Ordering};

use zelazo_app::{App, BuildCause, Element, Key, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{button, column, text_input};

struct Page {
    builds: AtomicUsize,
    /// The view asks which node has the focus.
    asks_which: bool,
}

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        self.builds.fetch_add(1, Ordering::Relaxed);
        let named = |key: &str| button(cx, key, key).on_press(());
        let asked = if cx.is_focused("asked") { "focused" } else { "asked" };
        let which = if self.asks_which { cx.focused() } else { None };
        let which = which.map_or("", |focused| focused.key);
        column(
            cx,
            "page",
            Space::Md,
            [
                text_input(cx, "field", "Name", "word").build().on_text(|_| ()),
                button(cx, "asked", asked).on_press(()),
                named("first"),
                named("second"),
                button(cx, "which", format!("which {which}")).on_press(()),
            ],
        )
    }
}

fn page(asks_which: bool) -> Harness<Page> {
    let builds = AtomicUsize::new(0);
    let mut h = Harness::new(Page { builds, asks_which }).size(300, 400);
    h.runtime_mut().check_views(false);
    h.focus("first").expect("a button");
    h.frame().expect("a frame");
    h
}

/// Why the view was built while `act` ran, and about which node.
fn builds(h: &mut Harness<Page>, act: impl FnOnce(&mut Harness<Page>)) -> Vec<(BuildCause, Option<String>)> {
    h.frame().expect("a frame");
    let before = h.app().builds.load(Ordering::Relaxed);
    act(h);
    let views = h.stats().expect("a frame").views;
    if h.app().builds.load(Ordering::Relaxed) == before {
        return Vec::new();
    }
    let named = views.into_iter();
    named
        .map(|build| (build.cause, build.key.map(|key| key.to_string())))
        .collect()
}

fn focus(key: &str) -> Vec<(BuildCause, Option<String>)> {
    vec![(BuildCause::Focus, Some(key.to_owned()))]
}

#[test]
fn the_focus_among_others_builds_no_view_for_a_field() {
    let mut h = page(false);
    assert_eq!(builds(&mut h, |h| h.focus("second").unwrap()), []);
    assert_eq!(builds(&mut h, |h| h.focus("asked").unwrap()), focus("asked"));
    assert_eq!(h.text("asked").as_deref(), Some("focused"));
    assert_eq!(builds(&mut h, |h| h.focus("first").unwrap()), focus("asked"), "it left");
    assert_eq!(h.text("asked").as_deref(), Some("asked"));
}

#[test]
fn the_field_with_the_focus_and_its_caret_build_it() {
    let mut h = page(false);
    // It measures itself for its caret once it has the focus, which is a build of its own.
    assert!(builds(&mut h, |h| h.focus("field").unwrap()).starts_with(&focus("field")));
    let left = |h: &mut Harness<Page>| drop(h.key(Key::Left).unwrap());
    assert_eq!(builds(&mut h, left), focus("field"));
    assert_eq!(
        builds(&mut h, |h| h.focus("second").unwrap()),
        focus("field"),
        "it left"
    );
}

#[test]
fn a_view_that_asks_which_node_has_it_is_built_for_each() {
    let mut h = page(true);
    assert_eq!(builds(&mut h, |h| h.focus("second").unwrap()), focus("second"));
    assert_eq!(h.text("which").as_deref(), Some("which second"));
}
