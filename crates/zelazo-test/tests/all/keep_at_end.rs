//! Scrolling nodes a view keeps at their end while they grow (`ViewCx::keep_at_end`, `VirtualList::keep_at_end`).
use std::sync::atomic::{AtomicUsize, Ordering};

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::Harness;
use zelazo_widgets::virtual_list;

const ROW: f32 = 20.0;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    Virtual,
    /// Shows a tall extra row only at the end, so leaving the end takes the row away and is at the end again.
    Restless,
}

struct Log {
    kind: Kind,
    lines: usize,
    request: u64,
    builds: AtomicUsize,
}

#[derive(Clone, Debug)]
enum Msg {
    Lines(usize),
    Newest,
}

impl Log {
    fn rows(&self, at_end: bool) -> Element<Msg> {
        let row = |i: usize, height: f32| {
            Element::text(format!("line-{i}"), format!("Line {i}")).layout(LayoutStyle {
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(height),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
        };
        let extra = (self.kind == Kind::Restless && at_end).then(|| row(usize::MAX, 500.0));
        Element::container("log")
            .named("Log")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                grow: 1.0,
                ..LayoutStyle::default()
            })
            .with_children((0..self.lines).map(|i| row(i, ROW)).chain(extra))
    }
}

impl App for Log {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Lines(lines) => self.lines = lines,
            Msg::Newest => self.request += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        self.builds.fetch_add(1, Ordering::Relaxed);
        let at_end = cx.keep_at_end_on_request("log", self.request);
        let log = match self.kind {
            Kind::Virtual => virtual_list(cx, "log", "Log", self.lines, ROW)
                .keep_at_end(self.request)
                .build(|i| Element::text(format!("line-{i}"), format!("Line {i}"))),
            _ => self.rows(at_end),
        };
        Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Percent(100.0),
                },
                ..LayoutStyle::default()
            })
            .with_children([log, Element::text("where", if at_end { "newest" } else { "older" })])
    }
}

fn log(kind: Kind, lines: usize) -> Harness<Log> {
    let app = Log {
        kind,
        lines,
        request: 0,
        builds: AtomicUsize::new(0),
    };
    Harness::new(app).size(300, 200)
}

fn told(h: &mut Harness<Log>) -> String {
    let tree = h.tree().expect("a frame");
    let node = tree.nodes.iter().find(|node| node.key.as_str() == "where");
    node.and_then(|node| node.text.clone()).expect("the text")
}

/// The last line whose whole box shows.
fn last_line(h: &mut Harness<Log>) -> usize {
    let tree = h.tree().expect("a frame");
    let port = tree
        .nodes
        .iter()
        .find(|node| node.key.as_str() == "log")
        .expect("the log")
        .rect;
    let shown = tree
        .nodes
        .iter()
        .filter(|node| node.rect.bottom() <= port.bottom() + 0.5);
    shown
        .filter_map(|node| node.key.as_str().strip_prefix("line-")?.parse().ok())
        .max()
        .expect("a line in view")
}

#[test]
fn it_starts_at_the_end_and_follows_until_the_user_scrolls_away() {
    for kind in [Kind::Plain, Kind::Virtual] {
        let mut h = log(kind, 50);
        assert_eq!((last_line(&mut h), told(&mut h).as_str()), (49, "newest"));
        h.send(Msg::Lines(80));
        assert_eq!((last_line(&mut h), told(&mut h).as_str()), (79, "newest"));

        h.scroll("log", 0.0, -200.0).unwrap();
        assert_eq!((last_line(&mut h), told(&mut h).as_str()), (69, "older"));
        h.send(Msg::Lines(120));
        assert_eq!(last_line(&mut h), 69, "the lines being read stay");

        h.scroll("log", 0.0, 100_000.0).unwrap();
        assert_eq!((last_line(&mut h), told(&mut h).as_str()), (119, "newest"));
        h.send(Msg::Lines(121));
        assert_eq!(last_line(&mut h), 120, "and it follows again");
        h.assert_clean();
    }
}

#[test]
fn a_new_request_brings_it_back() {
    for kind in [Kind::Plain, Kind::Virtual] {
        let mut h = log(kind, 50);
        h.scroll("log", 0.0, -300.0).unwrap();
        h.send(Msg::Newest);
        assert_eq!((last_line(&mut h), told(&mut h).as_str()), (49, "newest"));
        h.scroll("log", 0.0, -300.0).unwrap();
        assert_eq!(told(&mut h), "older", "the same request does not hold it");
    }
}

#[test]
fn the_smallest_step_away_lets_go() {
    let mut h = log(Kind::Plain, 50);
    h.frame().unwrap();
    for _ in 0..10 {
        h.scroll("log", 0.0, -0.3).unwrap();
        h.frame().unwrap();
    }
    assert_eq!(told(&mut h), "older");
    h.send(Msg::Lines(60));
    assert_eq!(last_line(&mut h), 48);
}

#[test]
fn a_log_that_was_cleared_or_a_window_that_changed_its_size_is_at_the_end() {
    for kind in [Kind::Plain, Kind::Virtual] {
        let mut h = log(kind, 50);
        h.scroll("log", 0.0, -300.0).unwrap();
        h.send(Msg::Lines(0));
        assert_eq!(told(&mut h), "newest", "nothing is below an empty log");
        h.send(Msg::Lines(60));
        assert_eq!(last_line(&mut h), 59);
        h.resize(300, 120);
        assert_eq!((last_line(&mut h), told(&mut h).as_str()), (59, "newest"));
        h.resize(300, 400);
        assert_eq!((last_line(&mut h), told(&mut h).as_str()), (59, "newest"));
        h.assert_clean();
    }
}

#[test]
fn a_virtual_list_builds_the_view_once_for_a_new_line() {
    let mut h = log(Kind::Virtual, 1_000);
    h.runtime_mut().check_views(false);
    h.frame().unwrap();
    let before = h.app().builds.load(Ordering::Relaxed);
    h.send(Msg::Lines(1_001));
    h.frame().unwrap();
    assert_eq!(h.app().builds.load(Ordering::Relaxed) - before, 1);
    assert_eq!(last_line(&mut h), 1_000);
}

#[test]
fn a_view_that_changes_its_length_with_the_answer_still_gets_its_frame() {
    let mut h = log(Kind::Restless, 50);
    h.frame().unwrap();
    h.scroll("log", 0.0, -200.0).unwrap();
    h.frame().unwrap();
    h.send(Msg::Lines(60));
    h.frame().unwrap();
}
