//! A place a view asked for (`scroll_to`) and the list it was asked for, which goes and comes back.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::Harness;
use zelazo_widgets::{column, label, virtual_list};

const ROW: f32 = 20.0;
const HEIGHT: f32 = 102.0;
const LIST: &str = "list";

struct Pages {
    on_list: bool,
    keeps_place: bool,
}

impl App for Pages {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.on_list = !self.on_list;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        if !self.on_list {
            return label("other", "Another page");
        }
        if self.keeps_place {
            cx.scroll_place(LIST, "all");
        }
        let list = virtual_list(cx, LIST, "List", 100, ROW)
            .height(HEIGHT)
            .scroll_to_row(1, 50)
            .build(|row| label(&format!("text-{row}"), format!("Row {row}")));
        column(cx, "page", Space::Md, [list])
    }
}

fn left_and_back(keeps_place: bool) -> (f64, f64) {
    let page = Pages {
        on_list: true,
        keeps_place,
    };
    let mut h = Harness::new(page).size(300, 200);
    let offset = |h: &Harness<Pages>| h.runtime().ui().scroll.get(&NodeKey::new(LIST)).map_or(0.0, |at| at.y);
    h.frame().expect("a frame");
    let asked = offset(&h);
    h.scroll_at(20.0, 40.0, 0.0, -300.0).expect("a list under the pointer");
    for _ in 0..2 {
        h.send(());
        h.frame().expect("a frame");
    }
    h.assert_clean();
    (asked, offset(&h))
}

#[test]
fn a_list_that_comes_back_without_its_place_goes_where_the_view_asks() {
    let (asked, back) = left_and_back(false);
    assert_eq!((asked, back), (920.0, 920.0));
}

#[test]
fn a_list_that_comes_back_to_its_place_was_sent_there_already() {
    let (asked, back) = left_and_back(true);
    assert_eq!((asked, back), (920.0, 620.0));
}
