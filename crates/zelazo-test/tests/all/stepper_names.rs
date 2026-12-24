//! The names of the steps go when there is no room for them and come back with it, also where nothing stretches the row.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{row, stepper};

struct Order;

impl App for Order {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let titles = ["Address of delivery", "Payment method", "Confirmation"];
        row(cx, "row", Space::Md, [stepper(cx, "steps", "Steps", titles, 0, |_| ())])
    }
}

fn shown(h: &mut Harness<Order>) -> Vec<String> {
    let tree = h.tree().expect("the tree");
    tree.nodes.into_iter().filter_map(|node| node.text).collect()
}

#[test]
fn the_names_come_back_with_the_room() {
    let mut h = Harness::new(Order).size(800, 200);
    h.frame().unwrap();
    let wide = shown(&mut h);
    h.resize(200, 200);
    h.frame().unwrap();
    assert!(shown(&mut h).len() < wide.len());
    h.resize(800, 200);
    h.frame().unwrap();
    assert_eq!(shown(&mut h), wide);
}
