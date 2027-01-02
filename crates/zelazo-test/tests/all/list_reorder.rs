//! Rows of a long list put in another order by a drag, a finger or the keys, and things dropped between them.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{
    ListInput, ListOutcome, ListState, button, column, drag_picture, label, row, row_grip, virtual_list,
};

const ROW: f32 = 24.0;

#[derive(Clone, Debug)]
enum Msg {
    List(ListInput),
    Nothing,
}

struct Queue {
    items: Vec<usize>,
    list: ListState,
    clicks: usize,
}

impl App for Queue {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::List(input) => match self.list.apply(input) {
                ListOutcome::Moved(moved) => moved.apply(&mut self.items),
                ListOutcome::Dropped { before, .. } => {
                    self.items.insert(before, 1000);
                    self.list.items_moved(|row| Some(row + usize::from(row >= before)));
                }
                ListOutcome::Changed | ListOutcome::Activated(_) | ListOutcome::Menu(_) | ListOutcome::DroppedOn(_) => {
                }
            },
            Msg::Nothing => self.clicks += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let list = virtual_list(cx, "queue", "Queue", self.items.len(), ROW)
            .height(242.0)
            .reorderable(true)
            .takes_dropped(|key| key.as_str() == "new")
            .build_keyed_many(
                &self.list,
                |at| self.items.get(at).copied().unwrap_or_default(),
                |at| {
                    let item = self.items.get(at).copied().unwrap_or_default();
                    row(
                        cx,
                        &format!("line-{item}"),
                        Space::Sm,
                        [
                            row_grip(format!("grip-{item}")),
                            label(&format!("name-{item}"), format!("Track {item}")),
                        ],
                    )
                },
                Msg::List,
            );
        let thing = |key: &str| button(cx, key, key).on_press(Msg::Nothing).carries();
        column(cx, "page", Space::Md, [list, thing("new"), thing("other")]).with_children(drag_picture(
            cx,
            "picture",
            |_| {
                let carried: usize = self.list.carried().iter().map(ExactSizeIterator::len).sum();
                (carried > 0).then(|| label("picture-text", format!("{carried} tracks")))
            },
        ))
    }
}

fn queue(count: usize) -> Harness<Queue> {
    let queue = Queue {
        items: (0..count).collect(),
        list: ListState::default(),
        clicks: 0,
    };
    let mut h = Harness::new(queue).size(300, 400);
    h.settle();
    h
}

fn at(h: &mut Harness<Queue>, row: usize) -> (f32, f32) {
    let list = h.rect("queue").expect("the queue is shown");
    (list.x + 100.0, list.y + 1.0 + ROW * (row as f32 + 0.5))
}

/// Takes the row at place `from` and holds it over the line above place `gap`.
fn carry(h: &mut Harness<Queue>, from: usize, gap: usize) -> Selector {
    let (x, y) = at(h, from);
    let to = at(h, gap).1 - ROW / 2.0 + 2.0;
    h.press_down(Selector::Point(x, y)).expect("a press on a row");
    h.drag_to(x, f32::midpoint(y, to)).expect("half the way");
    h.drag_to(x, to).expect("the rest of the way");
    Selector::Point(x, to)
}

fn first(h: &Harness<Queue>, count: usize) -> Vec<usize> {
    h.app().items.iter().copied().take(count).collect()
}

#[test]
fn a_dragged_row_lands_where_the_line_is_and_stays_selected() {
    let mut h = queue(1000);
    let end = carry(&mut h, 1, 5);
    let line = h.rect("queue-gap").unwrap();
    assert_eq!(line.y, h.rect("queue-row-5").unwrap().y);
    h.rect("picture").unwrap();
    assert_eq!(first(&h, 3), [0, 1, 2], "nothing moves before the button is up");
    h.release(end).unwrap();
    assert_eq!(first(&h, 6), [0, 2, 3, 4, 1, 5]);
    assert_eq!(h.app().list.chosen.rows().collect::<Vec<_>>(), [4]);
    assert!(h.rect("queue-gap").is_err() && h.rect("picture").is_err());
    h.assert_clean();
}

#[test]
fn a_drag_of_one_of_the_selected_rows_takes_them_all_and_a_click_selects_it_alone() {
    let mut h = queue(1000);
    h.click("queue-row-1").unwrap();
    h.click_with("queue-row-3", Modifiers::CTRL).unwrap();
    let end = carry(&mut h, 3, 7);
    h.release(end).unwrap();
    assert_eq!(first(&h, 8), [0, 2, 4, 5, 6, 1, 3, 7]);
    assert_eq!(h.app().list.chosen.rows().collect::<Vec<_>>(), [5, 6]);
    h.click("queue-row-3").unwrap();
    assert_eq!(h.app().list.chosen.rows().collect::<Vec<_>>(), [6]);
}

#[test]
fn escape_and_a_place_far_from_the_list_leave_the_order() {
    let mut h = queue(1000);
    carry(&mut h, 1, 5);
    h.key(Key::Escape).unwrap();
    h.rect("queue-gap").unwrap_err();
    let (x, y) = at(&mut h, 5);
    h.release(Selector::Point(x, y)).unwrap();
    assert_eq!(first(&h, 6), [0, 1, 2, 3, 4, 5]);
    carry(&mut h, 1, 5);
    h.drag_to(x, 390.0).unwrap();
    h.rect("queue-gap").unwrap_err();
    h.release(Selector::Point(x, 390.0)).unwrap();
    assert_eq!(first(&h, 6), [0, 1, 2, 3, 4, 5]);
}

#[test]
fn a_row_held_at_the_edge_goes_to_a_place_that_was_not_in_sight() {
    let mut h = queue(1000);
    let (x, y) = at(&mut h, 1);
    let bottom = h.rect("queue").unwrap().bottom() - 3.0;
    h.press_down(Selector::Point(x, y)).unwrap();
    h.drag_to(x, bottom).unwrap();
    h.advance(4000);
    h.release(Selector::Point(x, bottom)).unwrap();
    let place = h.app().items.iter().position(|&item| item == 1).unwrap();
    assert!(place > 15, "{place}");
    assert_eq!(h.app().list.chosen.rows().collect::<Vec<_>>(), [place]);
}

#[test]
fn alt_with_an_arrow_moves_the_selected_rows_and_keeps_them_in_sight() {
    let mut h = queue(1000);
    h.click("queue-row-1").unwrap();
    for _ in 0..20 {
        h.press_key(Key::Down, Modifiers::ALT).unwrap();
    }
    assert_eq!(h.app().items[21], 1);
    let (row, list) = (h.rect("queue-row-1").unwrap(), h.rect("queue").unwrap());
    assert!(row.y >= list.y && row.bottom() <= list.bottom());
    for _ in 0..30 {
        h.press_key(Key::Up, Modifiers::ALT).unwrap();
    }
    assert_eq!(first(&h, 3), [1, 0, 2]);
}

#[test]
fn a_finger_scrolls_the_list_and_takes_a_row_by_its_grip() {
    let mut h = queue(1000);
    h.set_drag_scrolls(true);
    let (x, y) = at(&mut h, 6);
    h.press_down(Selector::Point(x, y)).unwrap();
    for step in 1..=6 {
        h.drag_to(x, y - 20.0 * step as f32).unwrap();
    }
    h.advance(100);
    h.release(Selector::Point(x, y - 120.0)).unwrap();
    assert_eq!(first(&h, 8), [0, 1, 2, 3, 4, 5, 6, 7]);
    h.advance(3000);
    let scrolled = h.runtime().ui().scroll.get(&"queue".into()).map_or(0.0, |at| at.y);
    assert!(scrolled > 50.0, "{scrolled}");

    let mut h = queue(1000);
    h.set_drag_scrolls(true);
    let grip = h.rect("grip-1").unwrap().center();
    h.press_down(Selector::Point(grip.x, grip.y)).unwrap();
    for step in 1..=5 {
        h.drag_to(grip.x, grip.y + ROW * step as f32).unwrap();
    }
    h.release(Selector::Point(grip.x, grip.y + ROW * 5.0)).unwrap();
    assert_eq!(h.app().items.iter().position(|&item| item == 1), Some(6));
}

#[test]
fn what_the_list_takes_is_dropped_between_its_rows() {
    let mut h = queue(1000);
    let (x, y) = at(&mut h, 3);
    let over = |h: &mut Harness<Queue>, key: &str| {
        let from = h.rect(key).unwrap().center();
        h.press_down(Selector::Point(from.x, from.y)).unwrap();
        h.drag_to(x, y - ROW / 2.0 + 1.0).unwrap();
        h.rect("queue-gap").is_ok()
    };
    assert!(!over(&mut h, "other"));
    h.release(Selector::Point(x, y - ROW / 2.0 + 1.0)).unwrap();
    assert!(over(&mut h, "new"));
    h.release(Selector::Point(x, y - ROW / 2.0 + 1.0)).unwrap();
    assert_eq!(first(&h, 5), [0, 1, 2, 1000, 3]);
    h.rect("queue-gap").unwrap_err();
    h.assert_clean();
}
