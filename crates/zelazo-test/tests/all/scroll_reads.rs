//! Scrolling moves laid out nodes without the application: only a view that asks where a node is scrolled to
//! (`ViewCx::scroll`, as a virtual list does) is built again when that node scrolls.

use std::sync::atomic::{AtomicUsize, Ordering};

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::Harness;

struct Rows {
    reads_offset: bool,
    builds: AtomicUsize,
}

fn sized<Msg>(element: Element<Msg>, height: f32) -> Element<Msg> {
    element.layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(200.0),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    })
}

impl App for Rows {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        self.builds.fetch_add(1, Ordering::Relaxed);
        let rows = (0..50).map(|index| sized(Element::text(format!("row-{index}"), format!("Row {index}")), 20.0));
        let list = sized(Element::container("list"), 100.0)
            .map_node(|mut node| {
                node.layout.direction = FlexDirection::Column;
                node.layout.overflow_y = Overflow::Scroll;
                node
            })
            .with_children(rows);
        let offset = self.reads_offset.then(|| {
            let at = cx.scroll("list").y;
            Element::text("offset", format!("at {at}"))
        });
        Element::container("page").child(list).with_children(offset)
    }
}

fn harness(reads_offset: bool) -> Harness<Rows> {
    Harness::new(Rows {
        reads_offset,
        builds: AtomicUsize::new(0),
    })
    .size(300, 300)
}

#[test]
fn scrolling_a_list_the_view_never_asks_about_moves_its_rows_without_building_the_view() {
    let mut h = harness(false);
    let top = h.rect("row-5").unwrap().y;
    let builds = h.app().builds.load(Ordering::Relaxed);
    h.scroll("list", 0.0, 40.0).unwrap();
    assert_eq!(h.rect("row-5").unwrap().y, top - 40.0, "the rows moved with the offset");
    assert_eq!(
        h.app().builds.load(Ordering::Relaxed),
        builds,
        "no build for a scroll nobody reads"
    );
}

#[test]
fn a_view_that_asks_where_a_list_is_scrolled_to_is_built_again_when_it_scrolls() {
    let mut h = harness(true);
    assert_eq!(h.text("offset").as_deref(), Some("at 0"));
    h.scroll("list", 0.0, 40.0).unwrap();
    assert_eq!(h.text("offset").as_deref(), Some("at 40"));
}
