//! `keep_rows_in_view` with `scroll_place`: a row that both contents have does not move the one that opens.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::Harness;
use zelazo_widgets::{column, virtual_list};

/// Lines 0 to 999 in one folder, 5 to 1004 in the other.
struct Folders {
    second: bool,
}

impl App for Folders {
    type Msg = bool;

    fn update(&mut self, second: bool) -> Task<bool> {
        self.second = second;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<bool> {
        cx.scroll_place("files", if self.second { "b" } else { "a" });
        let first = if self.second { 5 } else { 0 };
        let list = virtual_list(cx, "files", "Files", 1000, 20.0)
            .height(200.0)
            .keep_rows_in_view()
            .build_keyed(
                |row| row + first,
                |row| Element::text(format!("line-{row}"), row.to_string()),
            );
        column(cx, "root", Space::Md, [list])
    }
}

#[test]
fn each_folder_opens_at_its_own_place() {
    let mut h = Harness::new(Folders { second: false }).size(300, 400);
    let place = |second: Option<bool>, h: &mut Harness<Folders>| {
        if let Some(second) = second {
            h.send(second);
        } else {
            h.scroll("files", 0.0, 2000.0).unwrap();
        }
        h.frame().unwrap();
        let scroll = &h.runtime().ui().scroll;
        scroll.get(&NodeKey::new("files")).map_or(0.0, |offset| offset.y)
    };
    assert_eq!(place(None, &mut h), 2000.0);
    assert_eq!(place(Some(true), &mut h), 0.0);
    assert_eq!(place(Some(false), &mut h), 2000.0);
}
