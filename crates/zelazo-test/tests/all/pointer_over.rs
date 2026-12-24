//! `ViewCx::pointer_over` of a node that is asked about only once the pointer is on it.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::Role;
use zelazo_test::Harness;
use zelazo_widgets::{column, label};

struct Map;

impl App for Map {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let shown = if cx.is_hovered("map") {
            format!("{:?}", cx.pointer_over("map"))
        } else {
            "outside".to_owned()
        };
        let map = Element::new("map", Role::Canvas)
            .named("Map")
            .width(100.0)
            .height(100.0)
            .on_press(());
        column(cx, "page", Space::Md, [map, label("shown", shown)])
    }
}

#[test]
fn a_view_that_asks_only_once_the_node_is_hovered_gets_the_place_at_once() {
    let mut h = Harness::new(Map).size(300, 300);
    h.assert_clean();
    h.hover((20.0, 30.0)).unwrap();
    assert_eq!(h.text("shown").as_deref(), Some("Some((20.0, 30.0))"));
    h.hover((21.0, 30.0)).unwrap();
    assert_eq!(h.text("shown").as_deref(), Some("Some((21.0, 30.0))"));
    h.pointer_leave();
    assert_eq!(h.text("shown").as_deref(), Some("outside"));
}
