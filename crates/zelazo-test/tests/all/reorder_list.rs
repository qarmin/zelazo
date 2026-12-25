//! `reorder_list`: rows dragged by their grips or moved with keys, each keeping its key wherever it goes.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_theme::TextScale;
use zelazo_widgets::{ReorderInput, ReorderRow, ReorderState, label, reorder_list};

const ROW: f32 = 40.0;

struct Layers {
    names: Vec<&'static str>,
    order: ReorderState,
    moves: usize,
    /// Goes away while a row is dragged.
    leaves: Option<&'static str>,
}

impl App for Layers {
    type Msg = ReorderInput;

    fn update(&mut self, input: ReorderInput) -> Task<ReorderInput> {
        if let Some(moved) = self.order.apply(input, self.names.len()) {
            moved.apply(&mut self.names);
            self.moves += 1;
        }
        if self.order.is_dragging()
            && let Some(gone) = self.leaves.take()
        {
            self.names.retain(|name| *name != gone);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<ReorderInput> {
        let rows = self.names.iter().map(|name| ReorderRow {
            id: (*name).to_owned(),
            name: (*name).to_owned(),
            content: label(&format!("{name}-text"), *name),
        });
        reorder_list(cx, "layers", "Layers", cx.line_box(ROW), rows, &self.order, |input| {
            input
        })
    }
}

fn layers() -> Harness<Layers> {
    layers_without(None)
}

fn layers_without(leaves: Option<&'static str>) -> Harness<Layers> {
    let mut h = Harness::new(Layers {
        names: vec!["sky", "hills", "trees", "house"],
        order: ReorderState::default(),
        moves: 0,
        leaves,
    })
    .size(300, 300);
    h.settle();
    h
}

fn top(h: &mut Harness<Layers>, name: &str) -> f32 {
    let row = h.rect(format!("layers-row-{name}").as_str());
    row.expect("a row by its name").y
}

fn grip(h: &mut Harness<Layers>, name: &str) -> (f32, f32) {
    let rect = h.rect(format!("layers-grip-{name}").as_str());
    let rect = rect.expect("a grip by its name");
    (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

#[test]
fn a_dragged_row_goes_with_the_pointer_and_the_others_make_room() {
    let mut h = layers();
    let (x, y) = grip(&mut h, "sky");
    h.press_down("layers-grip-sky").unwrap();
    h.drag_to(x, y + 30.0).unwrap();
    h.frame().unwrap();
    assert_eq!(top(&mut h, "hills"), 0.0, "it went up into the place left");
    assert_eq!(top(&mut h, "sky"), ROW, "laid out in the place it would take");
    assert_eq!(h.app().names[0], "sky", "nothing is changed before the drop");

    h.drag_to(x, y + 85.0).unwrap();
    h.drag_to(x, y + 78.0).unwrap();
    h.frame().unwrap();
    h.release((x, y + 78.0)).unwrap();
    h.frame().unwrap();
    assert_eq!(h.app().names, ["hills", "trees", "sky", "house"]);
    assert_eq!(h.app().moves, 1);
    assert_eq!(top(&mut h, "sky"), 2.0 * ROW);
}

#[test]
fn a_click_on_a_grip_moves_nothing() {
    let mut h = layers();
    h.click("layers-grip-trees").unwrap();
    assert_eq!(h.app().moves, 0);
    assert!(!h.app().order.is_dragging());
}

#[test]
fn escape_gives_a_drag_up() {
    let mut h = layers();
    let (x, y) = grip(&mut h, "house");
    h.press_down("layers-grip-house").unwrap();
    h.drag_to(x, y - 90.0).unwrap();
    h.frame().unwrap();
    assert_eq!(top(&mut h, "house"), ROW);
    h.key(Key::Escape).unwrap();
    h.frame().unwrap();
    assert_eq!(top(&mut h, "house"), 3.0 * ROW);
    h.drag_to(x, y - 80.0).unwrap();
    h.release((x, y - 80.0)).unwrap();
    assert_eq!(h.app().names, ["sky", "hills", "trees", "house"]);
}

#[test]
fn a_dragged_row_that_goes_away_leaves_none_in_the_air() {
    let mut h = layers_without(Some("hills"));
    let (x, y) = grip(&mut h, "hills");
    h.press_down("layers-grip-hills").unwrap();
    h.drag_to(x, y + 30.0).unwrap();
    h.frame().unwrap();
    assert_eq!(top(&mut h, "sky"), 0.0);
    assert_eq!(
        top(&mut h, "trees"),
        ROW,
        "it has the place of the dragged one, not its drag"
    );
    assert_eq!(top(&mut h, "house"), 2.0 * ROW);
    h.release((x, y + 30.0)).unwrap();
    assert_eq!(h.app().names, ["sky", "trees", "house"]);
}

#[test]
fn keys_carry_the_row_and_the_focus_stays_on_its_grip() {
    let mut h = layers();
    h.focus("layers-grip-sky").unwrap();
    for _ in 0..5 {
        h.key(Key::Down).unwrap();
        h.frame().unwrap();
    }
    assert_eq!(h.app().names, ["hills", "trees", "house", "sky"]);
    assert_eq!(h.app().moves, 3, "it stops at the end");
    h.key(Key::Up).unwrap();
    assert_eq!(h.app().names, ["hills", "trees", "sky", "house"]);
    h.press_key(Key::Up, Modifiers::ALT).unwrap();
    assert_eq!(h.app().moves, 4, "a chord belongs to the application");
}

#[test]
fn a_row_of_a_larger_system_text_takes_the_place_it_is_dragged_over() {
    let mut h = layers();
    h.set_text_scale(TextScale::new(2.0).expect("a scale"));
    h.assert_clean();
    let row = top(&mut h, "hills") - top(&mut h, "sky");
    assert!(row > ROW + 10.0, "the rows grew: {row}");
    let (x, y) = grip(&mut h, "sky");
    h.press_down("layers-grip-sky").unwrap();
    h.drag_to(x, y + 0.4 * row).unwrap();
    h.release((x, y + 0.4 * row)).unwrap();
    assert_eq!(h.app().names[0], "sky", "not half way");
    h.press_down("layers-grip-sky").unwrap();
    h.drag_to(x, y + 2.0 * row).unwrap();
    h.release((x, y + 2.0 * row)).unwrap();
    assert_eq!(h.app().names, ["hills", "trees", "sky", "house"]);
}
