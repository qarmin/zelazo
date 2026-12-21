//! A pressed node that leaves the tree during its drag (a row a virtual list scrolled away) hands the press to its
//! nearest ancestor that listens, so a rubber band drawn by the list keeps following the pointer and ends.
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{column, label};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    RowDragged,
    RowDropped,
    PaneDragged(f32),
    PaneReleased,
    HideRow,
}

#[derive(Default)]
struct Band {
    seen: Vec<Msg>,
    row_gone: bool,
}

impl App for Band {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if msg == Msg::HideRow {
            self.row_gone = true;
        } else {
            self.seen.push(msg);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let row = label("row", "A row to press")
            .on_drag(|_| Msg::RowDragged)
            .on_drop(|_| Msg::RowDropped);
        let rows = column(cx, "rows", Space::Sm, (!self.row_gone).then_some(row));
        column(cx, "pane", Space::Md, [rows])
            .on_drag(|d| Msg::PaneDragged(d.y))
            .on_pointer_up(Msg::PaneReleased)
    }
}

#[test]
fn the_nearest_listening_ancestor_takes_the_drag_and_the_release_of_a_vanished_node() {
    let mut ui = Harness::new(Band::default()).size(320, 240);
    let row = ui.rect("row").unwrap();
    ui.press_down("row").unwrap();
    ui.drag_to(row.x + 5.0, row.y + 20.0).unwrap();
    assert_eq!(ui.app().seen, [Msg::RowDragged]);

    ui.send(Msg::HideRow);
    ui.drag_to(row.x + 5.0, row.y + 60.0).unwrap();
    assert!(
        matches!(ui.app().seen.last(), Some(Msg::PaneDragged(_))),
        "the pane drags on: {:?}",
        ui.app().seen
    );
    ui.release(Selector::Point(row.x + 5.0, row.y + 60.0)).unwrap();
    assert_eq!(ui.app().seen.last(), Some(&Msg::PaneReleased));
    assert!(!ui.app().seen.contains(&Msg::RowDropped));
    ui.assert_clean();
}

#[test]
fn a_node_still_in_the_tree_keeps_its_press() {
    let mut ui = Harness::new(Band::default()).size(320, 240);
    let row = ui.rect("row").unwrap();
    ui.press_down("row").unwrap();
    ui.drag_to(row.x + 5.0, row.y + 60.0).unwrap();
    ui.release(Selector::Point(row.x + 5.0, row.y + 60.0)).unwrap();
    assert_eq!(ui.app().seen, [Msg::RowDragged, Msg::RowDropped]);
}
