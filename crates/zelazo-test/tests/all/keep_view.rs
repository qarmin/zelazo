use std::{
    ops::Range,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::Code;
use zelazo_test::{Harness, Raster};
use zelazo_widgets::{column, label, virtual_list};

#[derive(Clone, Debug)]
enum Msg {
    Visible(Range<usize>),
    Arm,
    Tick,
}

/// Loads what the rows in view show, like a file manager's thumbnails; `honest` says whether the view really does not
/// read what the updates change.
struct Loader {
    in_view: Range<usize>,
    ticks: usize,
    honest: bool,
    builds: AtomicUsize,
}

impl Loader {
    fn new(honest: bool) -> Self {
        Self {
            in_view: 0..0,
            ticks: 0,
            honest,
            builds: AtomicUsize::new(0),
        }
    }

    fn builds(&self) -> usize {
        self.builds.load(Ordering::Relaxed)
    }
}

impl App for Loader {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Visible(rows) => self.in_view = rows,
            Msg::Arm => return Task::after(Duration::from_millis(10), Msg::Tick),
            Msg::Tick => self.ticks += 1,
        }
        Task::keep_view()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        self.builds.fetch_add(1, Ordering::Relaxed);
        let list = virtual_list(cx, "files", "Files", 1000, 20.0)
            .build(|i| label(&format!("name{i}"), format!("File {i}")))
            .on_visible(Msg::Visible);
        let status = if self.honest {
            "Files".to_owned()
        } else {
            format!("Rows from {} on, {} ticks", self.in_view.start, self.ticks)
        };
        column(cx, "page", Space::Md, [label("status", status), list])
    }
}

#[test]
fn rows_coming_into_view_and_timers_that_keep_the_view_build_it_once() {
    let mut h = Harness::new(Loader::new(true)).size(300, 240);
    h.tree().unwrap();
    h.runtime_mut().check_views(false);
    let before = h.app().builds();
    h.scroll("files", 0.0, 2000.0).unwrap();
    h.tree().unwrap();
    assert_eq!(h.app().in_view.start, 100, "the application heard the rows");
    assert_eq!(
        h.app().builds() - before,
        1,
        "one build for the scroll, none for the rows it heard"
    );

    h.send(Msg::Arm);
    h.tree().unwrap();
    let before = h.app().builds();
    h.advance(20);
    h.tree().unwrap();
    assert_eq!(h.app().ticks, 1);
    assert_eq!(h.app().builds(), before, "a timer that keeps the view builds nothing");
    assert!(h.failures().unwrap().is_empty());
}

#[test]
fn the_harness_reports_an_update_that_keeps_a_view_it_changed() {
    let mut h = Harness::new(Loader::new(false)).size(300, 240);
    h.tree().unwrap();
    h.scroll("files", 0.0, 2000.0).unwrap();
    h.tree().unwrap();
    let failures = h.failures().unwrap();
    assert!(
        failures
            .iter()
            .any(|found| found.code == Code::KeptViewChanged && found.message.contains("Visible(100..")),
        "{failures:?}"
    );
    let tree = h.tree().unwrap();
    let status = tree.nodes.iter().find(|node| node.key.as_str() == "status").unwrap();
    let shown = status.text.clone().or_else(|| status.name.clone()).unwrap_or_default();
    assert!(
        shown.contains("100"),
        "the view is built anyway, so the screen is right: {shown}"
    );
}

#[test]
fn a_window_does_not_build_a_kept_view_to_check_it() {
    let mut h = Harness::new(Loader::new(true)).size(300, 240);
    h.set_raster(Raster::OnDemand);
    h.check_memory(false);
    h.tree().unwrap();
    let before = h.app().builds();
    h.scroll("files", 0.0, 2000.0).unwrap();
    h.tree().unwrap();
    assert_eq!(h.app().in_view.start, 100, "the application heard the rows");
    assert_eq!(h.app().builds() - before, 1);
}
