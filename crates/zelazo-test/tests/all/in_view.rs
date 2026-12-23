//! `Element::on_in_view`: a node hears that it comes into view, some way ahead when it asks for that.

use zelazo_app::{App, Element, Runtime, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, RevealFocus, Size};
use zelazo_test::Harness;
use zelazo_widgets::label;

fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        direction: FlexDirection::Column,
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

fn page(key: &str, height: f32) -> Element<Msg> {
    Element::container(key)
        .role(zelazo_ir::Role::ScrollView)
        .layout(LayoutStyle {
            overflow_y: Overflow::Scroll,
            ..sized(300.0, height)
        })
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    More,
    Seen(&'static str, bool),
    Scrolled,
    Pressed,
}

const PAGE_ROWS: usize = 3;
const ROW: f32 = 20.0;

/// A feed that asks for its next rows when its end comes near.
struct Feed {
    pages: usize,
    last: usize,
    ahead: f32,
}

impl App for Feed {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        assert_eq!(msg, Msg::More);
        self.pages += 1;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        let rows = (0..self.pages * PAGE_ROWS).map(|i| Element::container(format!("row{i}")).layout(sized(300.0, ROW)));
        let end = (self.pages < self.last).then(|| {
            Element::container(format!("more-{}", self.pages))
                .on_in_view(self.ahead, |in_view| in_view.then_some(Msg::More))
        });
        page("feed", 200.0).with_children(rows.chain(end))
    }
}

fn feed(last: usize, ahead: f32) -> Harness<Feed> {
    Harness::new(Feed { pages: 0, last, ahead }).size(300, 200)
}

#[test]
fn a_feed_fills_its_view_within_a_frame_and_grows_when_its_end_is_scrolled_to() {
    let mut h = feed(100, 0.0);
    h.tree().unwrap();
    assert_eq!(h.app().pages, 4, "240 units of rows push the end out of 200");
    assert!(
        h.tree().unwrap().nodes.iter().any(|node| node.key == "row11".into()),
        "the frame shows what was added"
    );

    h.scroll("feed", 0.0, 30.0).unwrap();
    h.tree().unwrap();
    assert_eq!(h.app().pages, 4);
    h.scroll("feed", 0.0, 30.0).unwrap();
    h.tree().unwrap();
    assert_eq!(h.app().pages, 5);
}

#[test]
fn a_feed_asks_ahead_and_ends() {
    let mut h = feed(100, 200.0);
    h.tree().unwrap();
    assert_eq!(
        h.app().pages,
        7,
        "420 units of rows are the first past 200 and 200 more"
    );
    let mut h = feed(2, 200.0);
    h.tree().unwrap();
    assert_eq!(h.app().pages, 2);
}

#[test]
fn a_feed_that_needs_many_pages_goes_on_with_the_next_frames() {
    let mut h = Harness::new(Feed {
        pages: 0,
        last: 100,
        ahead: 1200.0,
    })
    .size(300, 200);
    for _ in 0..5 {
        h.take_damage().unwrap();
    }
    assert_eq!(h.app().pages, 24);
    assert!(!h.needs_frame());
}

#[test]
fn a_replay_does_not_say_again_what_its_log_holds() {
    let mut h = feed(100, 0.0);
    h.tree().unwrap();
    let replayed = Runtime::replay(
        Feed {
            pages: 0,
            last: 100,
            ahead: 0.0,
        },
        h.runtime().log(),
    );
    let mut again = Harness::with_runtime(replayed).size(300, 200);
    again.tree().unwrap();
    assert_eq!((again.app().pages, again.runtime().log().len()), (4, 4));
    again.scroll("feed", 0.0, 60.0).unwrap();
    again.tree().unwrap();
    assert_eq!(again.app().pages, 5, "and goes on from there");
}

/// Boxes on a page, each of which tells whether it is in view.
struct Boxes {
    build: fn() -> Element<Msg>,
    told: Vec<(&'static str, bool)>,
    scrolls: usize,
}

impl App for Boxes {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Seen(key, in_view) => self.told.push((key, in_view)),
            Msg::Scrolled => self.scrolls += 1,
            Msg::More | Msg::Pressed => {}
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        let scrolls = label("scrolls", format!("{} scrolls", self.scrolls));
        Element::container("root")
            .layout(sized(300.0, 200.0))
            .child((self.build)())
            .child(scrolls)
    }
}

fn boxes(build: fn() -> Element<Msg>) -> Harness<Boxes> {
    let mut h = Harness::new(Boxes {
        build,
        told: Vec::new(),
        scrolls: 0,
    })
    .size(300, 200);
    h.tree().expect("a frame");
    h
}

fn watched(key: &'static str, height: f32, ahead: f32) -> Element<Msg> {
    Element::container(key)
        .layout(sized(100.0, height))
        .on_in_view(ahead, move |in_view| Some(Msg::Seen(key, in_view)))
}

#[test]
fn a_node_hears_both_ways_once_and_one_out_of_view_from_the_start_hears_nothing() {
    let mut h = boxes(|| {
        page("page", 100.0).with_children([
            watched("top", 50.0, 0.0),
            Element::container("space").layout(sized(100.0, 50.0)),
            watched("below", 50.0, 0.0),
            watched("ahead", 50.0, 60.0),
            watched("far", 50.0, 0.0),
        ])
    });
    assert_eq!(
        h.app().told,
        [("top", true), ("ahead", true)],
        "a row that only touches the edge is not in view"
    );
    h.scroll("page", 0.0, 1.0).unwrap();
    h.tree().unwrap();
    h.tree().unwrap();
    assert_eq!(h.app().told[2..], [("below", true)]);
    h.scroll("page", 0.0, 49.0).unwrap();
    h.tree().unwrap();
    assert_eq!(h.app().told[3..], [("top", false)]);
}

#[test]
fn a_row_of_a_strip_that_is_itself_below_the_edge_is_asked_about_both() {
    let strip = || {
        let strip = Element::container("strip")
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                overflow_x: Overflow::Scroll,
                ..sized(300.0, 60.0)
            })
            .role(zelazo_ir::Role::ScrollView)
            .with_children([
                watched("first", 50.0, 40.0),
                Element::container("gap").layout(sized(230.0, 50.0)),
                watched("near", 50.0, 40.0),
                watched("away", 50.0, 40.0),
            ]);
        page("page", 100.0).with_children([Element::container("space").layout(sized(100.0, 120.0)), strip])
    };
    let mut h = boxes(strip);
    assert_eq!(h.app().told, [("first", true), ("near", true)]);
    h.scroll("strip", 120.0, 0.0).unwrap();
    h.tree().unwrap();
    assert_eq!(
        h.app().told[2..],
        [("away", true)],
        "`first` ends 20 units before the strip"
    );
}

#[test]
fn hidden_and_empty_nodes_and_odd_margins() {
    let mut h = boxes(|| {
        let mut hidden = watched("hidden", 50.0, 1000.0);
        let layout = LayoutStyle {
            display: zelazo_ir::Display::Hidden,
            ..hidden.node().layout.clone()
        };
        hidden = hidden.layout(layout);
        page("page", 100.0).with_children([
            hidden,
            watched("empty", 0.0, 0.0),
            Element::container("space").layout(sized(100.0, 150.0)),
            watched("nan", 50.0, f32::NAN),
            watched("negative", 50.0, -10.0),
            watched("anywhere", 50.0, f32::INFINITY),
        ])
    });
    assert_eq!(h.app().told, [("empty", true), ("anywhere", true)]);
    let node = h.runtime().node().find(&"anywhere".into()).unwrap();
    assert_eq!(node.view_margin, u16::MAX);
    h.scroll("page", 0.0, 150.0).unwrap();
    h.tree().unwrap();
    assert_eq!(h.app().told[2..], [("empty", false), ("nan", true), ("negative", true)]);
}

/// Shows its box only while that is not in view: there is no state in which it can rest.
#[derive(Default)]
struct Restless(bool, usize);

impl App for Restless {
    type Msg = bool;

    fn update(&mut self, in_view: bool) -> Task<bool> {
        (self.0, self.1) = (in_view, self.1 + 1);
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        let above = if self.0 { 300.0 } else { 0.0 };
        Element::container("root").layout(sized(300.0, 200.0)).with_children([
            Element::container("space").layout(sized(100.0, above)),
            Element::container("box")
                .layout(sized(100.0, 50.0))
                .on_in_view(0.0, Some),
        ])
    }
}

#[test]
fn a_view_that_never_comes_to_rest_does_not_hang_a_frame() {
    let mut h = Harness::new(Restless::default())
        .size(300, 200)
        .allow(zelazo_ir::Code::ContentOverflows);
    h.take_damage().unwrap();
    assert_eq!(h.app().1, 8);
    assert!(h.needs_frame(), "the next frame goes on");
}

#[test]
fn the_frame_shows_what_a_listener_of_a_reveal_did() {
    let mut h = boxes(|| {
        page("page", 100.0)
            .reveals_focus(RevealFocus::Nearest)
            .on_scroll(|_, _| Msg::Scrolled)
            .child(Element::container("space").layout(sized(100.0, 300.0)))
            .child(
                Element::new("below", zelazo_ir::Role::Button)
                    .named("Below")
                    .layout(sized(100.0, 30.0))
                    .on_press(Msg::Pressed),
            )
    });
    h.focus("below").unwrap();
    let (list, _) = h.display_list().unwrap();
    let painted = format!("{list:?}");
    assert!(painted.contains("1 scrolls"), "{painted}");
    assert_eq!(h.app().scrolls, 1);
}
