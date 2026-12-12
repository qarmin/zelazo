use std::ops::Range;

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{column, label, virtual_list};

#[derive(Clone, Debug)]
enum Msg {
    Visible(Range<usize>),
    Toggle,
}

#[derive(Default)]
struct Thumbnails {
    told: Vec<Range<usize>>,
    hidden: bool,
}

impl App for Thumbnails {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Visible(rows) => self.told.push(rows),
            Msg::Toggle => self.hidden = !self.hidden,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        if self.hidden {
            return Element::container("empty");
        }
        let list = virtual_list(cx, "files", "Files", 1000, 20.0)
            .build(|i| label(&format!("name{i}"), format!("File {i}")))
            .on_visible(Msg::Visible);
        column(cx, "page", Space::Md, [list])
    }
}

#[test]
fn the_application_hears_the_rows_in_view_when_scrolled_and_resized_but_not_when_nothing_changed() {
    let mut h = Harness::new(Thumbnails::default()).size(300, 240);
    h.tree().unwrap();
    let first = h.app().told.clone();
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].start, 0);
    assert!((8..13).contains(&first[0].end), "{first:?}");

    h.tree().unwrap();
    assert_eq!(h.app().told, first);

    h.scroll("files", 0.0, 2000.0).unwrap();
    h.tree().unwrap();
    let scrolled = h.app().told.last().cloned().unwrap();
    assert_eq!(scrolled.start, 100);

    h.resize(300, 440);
    h.tree().unwrap();
    let taller = h.app().told.last().cloned().unwrap();
    assert_eq!(taller.start, 100);
    assert!(taller.end > scrolled.end + 5, "{scrolled:?} {taller:?}");
}

#[test]
fn a_list_that_comes_back_is_told_its_rows_again() {
    let mut h = Harness::new(Thumbnails::default()).size(300, 240);
    h.tree().unwrap();
    let before = h.app().told.len();
    h.runtime_mut().send(Msg::Toggle);
    h.tree().unwrap();
    h.runtime_mut().send(Msg::Toggle);
    h.tree().unwrap();
    assert_eq!(h.app().told.len(), before + 1, "{:?}", h.app().told);
}
