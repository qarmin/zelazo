//! What is carried and held at the edge of a box scrolls the box it is over, when that takes it, and not the one it came
//! from.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::Harness;
use zelazo_widgets::{ListInput, ListState, label, row, virtual_list};

const COUNT: usize = 100;
const LISTS: [&str; 3] = ["from", "takes", "refuses"];

#[derive(Default)]
struct Board([ListState; 3]);

impl App for Board {
    type Msg = (usize, ListInput);

    fn update(&mut self, (at, input): Self::Msg) -> Task<Self::Msg> {
        if let Some(list) = self.0.get_mut(at) {
            list.apply(input);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Self::Msg> {
        let lists = LISTS.iter().zip(&self.0).enumerate().map(|(at, (&key, state))| {
            virtual_list(cx, key, key, COUNT, 24.0)
                .height(200.0)
                .reorderable(true)
                .takes_dropped(move |from| at == 1 && from.as_str() == LISTS[0])
                .build_many(
                    state,
                    |place| label(&format!("{key}-{place}"), format!("Row {place}")),
                    move |input| (at, input),
                )
                .width(140.0)
        });
        row(cx, "lists", Space::Md, lists)
    }
}

/// How far each of the lists scrolls while the first row is held near the bottom of this one.
fn held_over(list: &str) -> [bool; 3] {
    let mut h = Harness::new(Board::default()).size(480, 260);
    let to = h.rect(list).expect("the list");
    h.press_down("from-row-0").expect("a row");
    h.drag_to(to.center().x, to.bottom() - 6.0).expect("a drag");
    h.advance(1000);
    let scrolled = LISTS.map(|key| {
        let at = h.runtime().ui().scroll.get(&NodeKey::new(key)).copied();
        at.unwrap_or_default().y > 50.0
    });
    h.assert_clean();
    scrolled
}

#[test]
fn the_list_under_what_is_carried_scrolls_when_it_takes_it() {
    assert_eq!(held_over("from"), [true, false, false]);
    assert_eq!(held_over("takes"), [false, true, false]);
    assert_eq!(held_over("refuses"), [false, false, false]);
}
