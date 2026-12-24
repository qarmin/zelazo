//! A list that shows one content after another keeps the place of each (`ViewCx::scroll_place`).

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::Harness;
use zelazo_widgets::{button, column, virtual_list};

const ROW: f32 = 20.0;
const LIST: &str = "files";

#[derive(Clone, Debug)]
enum Msg {
    Open(&'static str),
    Listed(usize),
    Hide(bool),
}

struct Files {
    folder: &'static str,
    rows: usize,
    hidden: bool,
    kept_at_end: bool,
    remembered: bool,
}

impl App for Files {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open(folder) => self.folder = folder,
            Msg::Listed(rows) => self.rows = rows,
            Msg::Hide(hidden) => self.hidden = hidden,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let list = |cx: &ViewCx| {
            cx.scroll_place(LIST, self.folder);
            let list = virtual_list(cx, LIST, "Files", self.rows, ROW).height(200.0);
            let list = if self.kept_at_end { list.keep_at_end(0) } else { list };
            let name = |index| Element::text(format!("row-{index}"), format!("{} {index}", self.folder));
            list.build(name).drag_scrolls(None)
        };
        let list = |cx: &ViewCx| {
            if self.remembered {
                cx.memo("list", &(self.folder, self.rows), || list(cx))
            } else {
                list(cx)
            }
        };
        column(cx, "root", Space::Md, (!self.hidden).then(|| list(cx)))
            .child(button(cx, "other", "Other").on_press(Msg::Open("b")))
    }
}

fn files() -> Files {
    Files {
        folder: "a",
        rows: 1000,
        hidden: false,
        kept_at_end: false,
        remembered: false,
    }
}

fn open(app: Files) -> Harness<Files> {
    let mut h = Harness::new(app).size(300, 400);
    h.frame().expect("the first frame");
    h
}

fn send(h: &mut Harness<Files>, msg: Msg) {
    h.send(msg);
    h.frame().expect("a frame");
}

fn offset(h: &Harness<Files>) -> f64 {
    let scroll = &h.runtime().ui().scroll;
    scroll.get(&NodeKey::new(LIST)).map_or(0.0, |offset| offset.y)
}

#[track_caller]
fn assert_at(h: &Harness<Files>, y: f64) {
    assert!((offset(h) - y).abs() < 0.01, "at {}, not {y}", offset(h));
}

#[test]
fn a_folder_come_back_to_is_where_it_was_left() {
    for remembered in [false, true] {
        let mut h = open(Files { remembered, ..files() });
        h.scroll(LIST, 0.0, 4000.0).unwrap();
        send(&mut h, Msg::Open("b"));
        assert_at(&h, 0.0);
        assert_eq!(h.text("row-0").as_deref(), Some("b 0"));
        h.scroll(LIST, 0.0, 600.0).unwrap();
        send(&mut h, Msg::Open("a"));
        assert_at(&h, 4000.0);
        assert_eq!(
            h.text("row-200").as_deref(),
            Some("a 200"),
            "the rows of that place are built"
        );
        send(&mut h, Msg::Hide(true));
        send(&mut h, Msg::Hide(false));
        assert_at(&h, 4000.0);
        send(&mut h, Msg::Open("b"));
        assert_at(&h, 600.0);
        h.assert_clean();
    }
}

#[test]
fn a_listing_that_comes_in_parts_goes_on_to_its_place_unless_the_user_scrolls() {
    for scrolls in [false, true] {
        let mut h = open(files());
        h.scroll(LIST, 0.0, 4000.0).unwrap();
        send(&mut h, Msg::Open("b"));
        send(&mut h, Msg::Listed(0));
        send(&mut h, Msg::Open("a"));
        assert_at(&h, 0.0);
        send(&mut h, Msg::Listed(100));
        let end = offset(&h);
        assert!(end > 1000.0 && end < 2000.0, "at the end of what there is: {end}");
        if scrolls {
            h.scroll(LIST, 0.0, -100.0).unwrap();
        }
        send(&mut h, Msg::Listed(1000));
        assert_at(&h, if scrolls { end - 100.0 } else { 4000.0 });
        let row = if scrolls { "row-90" } else { "row-200" };
        assert!(h.text(row).is_some(), "{row} is built");
        h.assert_clean();
    }
}

#[test]
fn a_list_kept_at_its_end_starts_there_and_comes_back_to_where_it_was() {
    let mut h = open(Files {
        kept_at_end: true,
        ..files()
    });
    let end = offset(&h);
    assert!(end > 19_000.0, "at the end: {end}");
    send(&mut h, Msg::Open("b"));
    assert_at(&h, end);
    h.scroll(LIST, 0.0, -500.0).unwrap();
    send(&mut h, Msg::Listed(1100));
    assert_at(&h, end - 500.0);
    send(&mut h, Msg::Open("a"));
    assert_at(&h, end + 100.0 * f64::from(ROW));
    send(&mut h, Msg::Open("b"));
    assert_at(&h, end - 500.0);
    h.assert_clean();
}

#[test]
fn a_glide_ends_with_the_content_it_moved() {
    let mut h = open(files());
    h.flick((100.0, 180.0), (100.0, 40.0), 50).unwrap();
    h.advance(50);
    let moved = offset(&h);
    assert!(moved > 0.0);
    send(&mut h, Msg::Open("b"));
    h.advance(200);
    assert_at(&h, 0.0);
    send(&mut h, Msg::Open("a"));
    h.advance(200);
    assert!(offset(&h) >= moved);
    h.assert_clean();
}
