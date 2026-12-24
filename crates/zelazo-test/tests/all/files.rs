//! Files dragged from another application: the drop zone under the pointer hears them come, go and land.

use std::path::PathBuf;

use zelazo_app::{App, Element, FileDrop, Space, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_test::Harness;
use zelazo_widgets::{button, column};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Files(&'static str, FileDrop),
    Press,
}

#[derive(Default)]
struct Zones {
    /// The zones answer only files let go over them.
    only_drops: bool,
    heard: Vec<(&'static str, FileDrop)>,
}

impl App for Zones {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Files(zone, drop) = msg {
            self.heard.push((zone, drop));
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let only_drops = self.only_drops;
        let zone = |key: &'static str| {
            Element::container(key)
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(120.0),
                        height: Dimension::Px(60.0),
                    },
                    ..LayoutStyle::default()
                })
                .child(Element::text(format!("{key}-label"), key))
                .on_files(move |drop| {
                    let wanted = !only_drops || matches!(drop, FileDrop::Dropped(_));
                    wanted.then(|| Msg::Files(key, drop.clone()))
                })
        };
        column(
            cx,
            "page",
            Space::Sm,
            [
                zone("first"),
                zone("second"),
                button(cx, "other", "Other").on_press(Msg::Press),
            ],
        )
    }
}

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

#[test]
fn the_zone_under_the_pointer_hears_files_come_move_on_and_land() {
    let mut h = Harness::new(Zones::default()).size(300, 300);
    let both = paths(&["/tmp/a.txt", "/tmp/b.png"]);
    assert_eq!(
        h.hover_files("first-label", both.clone())
            .unwrap()
            .as_ref()
            .map(zelazo_ir::NodeKey::as_str),
        Some("first")
    );
    assert_eq!(
        h.hover_files("second", both.clone())
            .unwrap()
            .as_ref()
            .map(zelazo_ir::NodeKey::as_str),
        Some("second")
    );
    assert_eq!(
        h.drop_files("second", both.clone())
            .unwrap()
            .as_ref()
            .map(zelazo_ir::NodeKey::as_str),
        Some("second")
    );
    assert_eq!(
        h.app().heard,
        [
            ("first", FileDrop::Hovered(both.clone())),
            ("first", FileDrop::Left),
            ("second", FileDrop::Hovered(both.clone())),
            ("second", FileDrop::Dropped(both.clone())),
        ]
    );
    h.hover_files("first", both).unwrap();
    h.files_at_pointer(FileDrop::Left).unwrap();
    assert_eq!(h.app().heard.last(), Some(&("first", FileDrop::Left)), "taken away");
    let one = paths(&["/tmp/c.pdf"]);
    assert_eq!(
        h.drop_files("other", one)
            .unwrap()
            .as_ref()
            .map(zelazo_ir::NodeKey::as_str),
        Some("first"),
        "nowhere under the pointer: the first zone"
    );
    h.assert_clean();
}

#[test]
fn a_zone_may_answer_only_the_files_dropped_on_it() {
    let app = Zones {
        only_drops: true,
        ..Zones::default()
    };
    let mut h = Harness::new(app).size(300, 300);
    let one = paths(&["/tmp/a.txt"]);
    h.hover_files("first", one.clone()).unwrap();
    h.hover_files("second", one.clone()).unwrap();
    h.drop_files("second", one.clone()).unwrap();
    assert_eq!(h.app().heard, [("second", FileDrop::Dropped(one))]);
}
