//! Items of a grid and rows of a list let go on folders among them.

use zelazo_app::{App, Element, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Cursor, tokens::color};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{ListInput, ListOutcome, ListState, RowDrop, label, row, virtual_grid, virtual_list};

const HEIGHT: f32 = 160.0;
/// The folders are in front, as in a file manager.
const FOLDERS: usize = 2;

#[derive(Clone, Debug)]
enum Msg {
    Icons(ListInput),
    Places(ListInput),
}

#[derive(Default)]
struct Desk {
    icons: ListState,
    places: ListState,
    told: Vec<(&'static str, Vec<usize>, RowDrop)>,
}

impl App for Desk {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let (on, outcome) = match msg {
            Msg::Icons(input) => ("icons", self.icons.apply(input)),
            Msg::Places(input) => ("places", self.places.apply(input)),
        };
        if let ListOutcome::DroppedOn(drop) = outcome {
            let from = if drop.from.as_str() == "icons" {
                &self.icons
            } else {
                &self.places
            };
            self.told
                .push((on, from.carried().into_iter().flatten().collect(), drop));
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let icons = virtual_grid(cx, "icons", "Icons", 40, 60.0, 50.0)
            .height(HEIGHT)
            .carries_cells()
            .takes_on_cells(|cell, _| cell.is_some_and(|cell| cell < FOLDERS))
            .build_many(
                &self.icons,
                |index| label(&format!("icon-{index}"), format!("{index}")),
                Msg::Icons,
            );
        let places = virtual_list(cx, "places", "Places", 3, 24.0)
            .height(HEIGHT)
            .takes_on_items(|_, from| from.as_str() == "icons")
            .build_many(
                &self.places,
                |index| label(&format!("place-{index}"), format!("Place {index}")),
                Msg::Places,
            );
        let pane = |key: &str, child| Element::container(key).width(200.0).child(child);
        row(cx, "panes", Space::Md, [pane("left", places), pane("right", icons)])
    }
}

fn desk() -> Harness<Desk> {
    Harness::new(Desk::default()).size(440, 200)
}

fn drag_to(h: &mut Harness<Desk>, to: &str) -> (f32, f32) {
    let to = h.rect(to).expect("a place").center();
    h.drag_to(to.x, to.y).expect("the pointer");
    (to.x, to.y)
}

fn carry(h: &mut Harness<Desk>, from: &str, to: &str) -> (f32, f32) {
    let from = h.rect(from).expect("an item").center();
    h.press_down(Selector::Point(from.x, from.y)).expect("the pointer");
    drag_to(h, to)
}

fn let_go(h: &mut Harness<Desk>, (x, y): (f32, f32)) {
    h.release(Selector::Point(x, y)).expect("the pointer");
    h.assert_clean();
}

fn framed(h: &Harness<Desk>) -> Vec<String> {
    let mut framed = Vec::new();
    h.runtime().node().visit(|node, _| {
        if node.style.border == Some(color::ACCENT.into()) {
            framed.push(node.key.as_str().to_owned());
        }
    });
    framed
}

fn drop_on(row: Option<usize>, held: Modifiers) -> RowDrop {
    RowDrop {
        from: "icons".into(),
        row,
        held,
    }
}

#[test]
fn selected_cells_go_into_a_folder_of_their_grid() {
    let mut h = desk();
    h.click("icons-cell-4").unwrap();
    h.click_with("icons-cell-7", Modifiers::CTRL).unwrap();
    let at = carry(&mut h, "icons-cell-4", "icons-cell-5");
    assert_eq!((framed(&h).len(), h.cursor()), (0, Cursor::NotAllowed));
    let_go(&mut h, at);
    assert_eq!(h.app().told, []);
    assert_eq!(h.app().icons.chosen.ranges(), [4..5, 7..8]);

    let at = carry(&mut h, "icons-cell-4", "icons-cell-1");
    assert_eq!(framed(&h), ["icons-cell-1"]);
    h.set_modifiers(Modifiers::CTRL);
    let_go(&mut h, at);
    let into = drop_on(Some(1), Modifiers::CTRL);
    assert_eq!(h.app().told, [("icons", vec![4, 7], into)]);
    assert_eq!(framed(&h), [""; 0]);
}

#[test]
fn ctrl_held_from_the_press_on_takes_all_the_selected_cells() {
    let mut h = desk();
    h.click("icons-cell-4").unwrap();
    h.click_with("icons-cell-7", Modifiers::CTRL).unwrap();
    let from = h.rect("icons-cell-7").unwrap().center();
    h.press_at(Selector::Point(from.x, from.y), Modifiers::CTRL, 1).unwrap();
    let at = drag_to(&mut h, "icons-cell-1");
    let_go(&mut h, at);
    assert_eq!(h.app().told, [("icons", vec![4, 7], drop_on(Some(1), Modifiers::CTRL))]);
    assert_eq!(h.app().icons.chosen.ranges(), [4..5, 7..8]);
    h.click_with("icons-cell-7", Modifiers::CTRL).unwrap();
    assert_eq!(h.app().icons.chosen.rows().collect::<Vec<_>>(), [4]);
}

#[test]
fn a_folder_does_not_go_into_itself() {
    let mut h = desk();
    carry(&mut h, "icons-cell-0", "icons-cell-5");
    let at = drag_to(&mut h, "icons-cell-0");
    assert_eq!(h.cursor(), Cursor::NotAllowed);
    let_go(&mut h, at);
    let at = carry(&mut h, "icons-cell-0", "icons-cell-1");
    let_go(&mut h, at);
    assert_eq!(h.app().told, [("icons", vec![0], drop_on(Some(1), Modifiers::NONE))]);
}

#[test]
fn a_list_takes_cells_on_its_rows_and_beside_them() {
    let mut h = desk();
    let at = carry(&mut h, "icons-cell-5", "places-row-2");
    assert_eq!(framed(&h), ["places-row-2"]);
    let_go(&mut h, at);
    let places = h.rect("places").unwrap();
    carry(&mut h, "icons-cell-5", "places-row-2");
    let beside = (places.x + 20.0, places.bottom() - 10.0);
    h.drag_to(beside.0, beside.1).unwrap();
    assert_eq!(framed(&h), ["places"]);
    let_go(&mut h, beside);
    let told = |row| ("places", vec![5], drop_on(row, Modifiers::NONE));
    assert_eq!(h.app().told, [told(Some(2)), told(None)]);
}
