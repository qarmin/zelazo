//! A table where any number of rows can be selected, by the pointer and by the keys as in a file manager.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_behavior::SelectStep;
use zelazo_ir::Role;
use zelazo_test::Harness;
use zelazo_widgets::{TableColumn, TableInput, TableOutcome, TableState, column, table};

const ROWS: usize = 1000;

struct Files {
    table: TableState,
    rows: usize,
    opened: Option<usize>,
}

impl App for Files {
    type Msg = TableInput;

    fn update(&mut self, input: TableInput) -> Task<TableInput> {
        if let TableOutcome::Activated(row) = self.table.apply(input) {
            self.opened = Some(row);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        let files = table(cx, "files", "Files", &self.table.columns, self.rows, 240.0)
            .selects_many(&self.table.chosen)
            .reveal_selected(self.table.reveal)
            .build(|row, _| format!("file {row}"), |input| input);
        column(cx, "page", Space::Md, [files])
    }
}

const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::CTRL
};

fn harness() -> Harness<Files> {
    let files = Files {
        table: TableState::new(vec![TableColumn::new("name", "Name", 200.0)]),
        rows: ROWS,
        opened: None,
    };
    Harness::new(files).size(320, 300)
}

fn chosen(h: &Harness<Files>) -> Vec<usize> {
    h.app().table.chosen.rows().collect()
}

#[test]
fn presses_select_one_row_a_range_or_change_one() {
    let mut h = harness();
    h.click("files-row-2").unwrap();
    h.click_with("files-row-5", Modifiers::SHIFT).unwrap();
    assert_eq!(chosen(&h), [2, 3, 4, 5]);
    h.click_with("files-row-3", Modifiers::CTRL).unwrap();
    assert_eq!(chosen(&h), [2, 4, 5]);
    h.click_with("files-row-0", Modifiers::CTRL).unwrap();
    h.click_with("files-row-1", CTRL_SHIFT).unwrap();
    assert_eq!(chosen(&h), [0, 1, 2, 4, 5]);
    let tree = h.tree().unwrap();
    let shown: Vec<&str> = (tree.nodes.iter())
        .filter(|node| node.role == Role::Row && node.state.selected)
        .map(|node| node.key.as_str())
        .collect();
    let keys = [0, 1, 2, 4, 5].map(|row| format!("files-row-{row}"));
    assert_eq!(shown, keys);
    h.click("files-row-4").unwrap();
    assert_eq!(chosen(&h), [4]);
    h.assert_clean();
}

#[test]
fn keys_grow_a_range_move_the_cursor_alone_and_select_everything() {
    let mut h = harness();
    h.click("files-row-1").unwrap();
    for _ in 0..3 {
        h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    }
    h.press_key(Key::Up, Modifiers::SHIFT).unwrap();
    assert_eq!(chosen(&h), [1, 2, 3]);
    h.press_key(Key::Down, Modifiers::CTRL).unwrap();
    h.press_key(Key::Down, Modifiers::CTRL).unwrap();
    assert_eq!(chosen(&h), [1, 2, 3], "only the cursor moved");
    h.press_key(Key::Space, Modifiers::CTRL).unwrap();
    assert_eq!(chosen(&h), [1, 2, 3, 5]);
    h.press_key(Key::Space, Modifiers::NONE).unwrap();
    assert_eq!(chosen(&h), [5]);
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(h.app().opened, Some(5));
    h.press_key(Key::End, Modifiers::SHIFT).unwrap();
    assert_eq!(chosen(&h), (5..ROWS).collect::<Vec<_>>());
    let last = format!("files-row-{}", ROWS - 1);
    assert!(h.rect(&*last).is_ok(), "the cursor is scrolled into view");
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().table.chosen.len(), ROWS);
    h.press_key(Key::Char('A'), CTRL_SHIFT).unwrap();
    assert!(h.app().table.chosen.is_empty());
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    assert_eq!(chosen(&h), [ROWS - 2], "the cursor stayed at the end");
    h.assert_clean();
}

#[test]
fn a_double_click_opens_a_row_and_a_second_press_with_ctrl_takes_it_out() {
    let mut h = harness();
    h.click_with("files-row-2", Modifiers::CTRL).unwrap();
    h.click_with("files-row-2", Modifiers::CTRL).unwrap();
    assert_eq!((h.app().opened, chosen(&h)), (None, vec![]));
    h.double_click("files-row-3").unwrap();
    assert_eq!((h.app().opened, chosen(&h)), (Some(3), vec![3]));
}

#[test]
fn the_row_the_keys_go_on_from_is_marked_when_the_selection_does_not_tell() {
    let mut h = harness();
    let outlined = |h: &Harness<Files>, row: usize| {
        let key = format!("files-row-{row}").into();
        h.runtime()
            .node()
            .find(&key)
            .is_some_and(|node| node.style.border.is_some())
    };
    h.click("files-row-1").unwrap();
    assert!(!outlined(&h, 1), "selected alone");
    h.press_key(Key::Down, Modifiers::CTRL).unwrap();
    assert!(outlined(&h, 2));
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    assert!(outlined(&h, 3) && !outlined(&h, 2));
    h.assert_clean();
}

#[test]
fn keys_name_no_row_past_the_end_of_a_table_that_got_shorter() {
    let mut table = TableState::new(vec![TableColumn::new("name", "Name", 200.0)]);
    table.apply(TableInput::Choose(SelectStep::Only(7)));
    let files = Files {
        table,
        rows: 3,
        opened: None,
    };
    let mut h = Harness::new(files).size(320, 300);
    h.focus("files").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(h.app().opened, None, "row 7 is gone");
    h.press_key(Key::Space, Modifiers::CTRL).unwrap();
    assert_eq!(chosen(&h), [7], "left as the application has it");
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    assert_eq!(chosen(&h), [1]);
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(h.app().opened, Some(1));
}
