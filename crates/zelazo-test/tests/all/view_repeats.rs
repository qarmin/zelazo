//! The harness builds every view once more and says when it depends on something it must not depend on.

use std::{
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
};

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Code, Diagnostic};
use zelazo_test::{Harness, Raster};
use zelazo_widgets::{column, label};

#[derive(Clone, Copy, PartialEq)]
enum View {
    Honest,
    /// A memo that leaves the count out of its `deps`.
    ForgottenDep,
    /// The rows in the order of a `HashMap` made in the view.
    ByChance,
    /// What a view that caches something behind the application's back shows.
    BuildCounter,
}

struct Page {
    view: View,
    count: usize,
    builds: AtomicUsize,
}

fn page(view: View) -> Harness<Page> {
    let page = Page {
        view,
        count: 0,
        builds: AtomicUsize::new(0),
    };
    Harness::new(page).size(300, 400)
}

impl App for Page {
    type Msg = usize;

    fn update(&mut self, count: usize) -> Task<usize> {
        self.count = count;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<usize> {
        let builds = self.builds.fetch_add(1, Ordering::Relaxed);
        let deps = if self.view == View::ForgottenDep { 0 } else { self.count };
        let kept = cx.memo("total", &deps, || {
            column(cx, "box", Space::Sm, [label("sum", format!("Sum {}", self.count))])
        });
        let rows: Vec<usize> = if self.view == View::ByChance {
            let rows: HashMap<usize, ()> = (0..6).map(|row| (row, ())).collect();
            rows.into_keys().collect()
        } else {
            (0..6).collect()
        };
        let rows = rows
            .into_iter()
            .map(|row| label(&format!("row-{row}"), format!("Row {row}")));
        let footer = if self.view == View::BuildCounter { builds } else { 0 };
        let parts = [kept]
            .into_iter()
            .chain(rows)
            .chain([label("footer", format!("Built {footer}"))]);
        column(cx, "page", Space::Sm, parts)
    }
}

fn found(h: &mut Harness<Page>) -> Vec<Diagnostic> {
    h.tree().expect("a frame");
    h.failures().expect("a frame")
}

#[test]
fn a_memo_that_leaves_out_what_it_shows_is_named() {
    let mut h = page(View::ForgottenDep);
    assert!(found(&mut h).is_empty(), "nothing is stale before the count changes");
    h.send(5);
    found(&mut h);
    h.send(6);
    let failures = found(&mut h);
    let stale: Vec<&Diagnostic> = failures.iter().filter(|found| found.code == Code::StaleMemo).collect();
    assert_eq!(stale.len(), 2, "{failures:?}");
    let message = &stale[1].message;
    assert!(
        message.contains("\"total\"") && message.contains("`sum` (\"Sum 0\", then \"Sum 6\")"),
        "{message}"
    );
    found(&mut h);
    assert_eq!(h.failures().unwrap().len(), 2, "each is said once");
}

#[test]
fn a_view_that_two_builds_make_different_is_named() {
    for (view, wanted) in [(View::ByChance, "`row-"), (View::BuildCounter, "`footer` (\"Built")] {
        let mut h = page(view);
        let failures = found(&mut h);
        assert!(
            (failures.iter()).all(|found| found.code == Code::ViewNotRepeatable && found.message.contains(wanted)),
            "{failures:?}"
        );
        assert!(!failures.is_empty(), "{wanted}");
    }
}

#[test]
fn an_honest_view_passes_and_a_window_builds_no_view_to_check_it() {
    let mut h = page(View::Honest);
    h.send(3);
    assert!(found(&mut h).is_empty());

    h.set_raster(Raster::OnDemand);
    let before = h.app().builds.load(Ordering::Relaxed);
    h.send(4);
    h.tree().unwrap();
    assert_eq!(h.app().builds.load(Ordering::Relaxed) - before, 1);
}
