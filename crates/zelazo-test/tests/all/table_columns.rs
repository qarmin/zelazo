//! Columns of a table that are moved by dragging their headers and hidden by the application.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{TableColumn, TableInput, TableState, column, table};

struct Files(TableState);

#[derive(Clone, Debug)]
enum Msg {
    Table(TableInput),
    Hide(usize),
}

impl App for Files {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Table(input) => drop(self.0.apply(input)),
            Msg::Hide(column) => self.0.show(column, false),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let files = table(cx, "files", "Files", &self.0.columns, 50, 200.0)
            .order(&self.0.order)
            .reorderable(true)
            .sorted(self.0.sort)
            .build(|row, column| format!("{row}:{column}"), Msg::Table);
        column(cx, "page", Space::Md, [files])
    }
}

fn harness() -> Harness<Files> {
    let columns = vec![
        TableColumn::new("name", "Name", 160.0),
        TableColumn::new("size", "Size", 80.0),
        TableColumn::new("kind", "Kind", 100.0),
    ];
    Harness::new(Files(TableState::new(columns))).size(420, 260)
}

/// Left edge and middle of a node.
fn place(h: &mut Harness<Files>, key: &str) -> (f32, (f32, f32)) {
    let tree = h.tree().unwrap_or_else(|error| panic!("{error:?}"));
    let node = tree.nodes.iter().find(|node| node.key.as_str() == key);
    let rect = node.map_or_else(|| panic!("no node {key}"), |node| node.rect);
    (rect.x, (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0))
}

#[test]
fn a_dragged_header_takes_its_column_along_and_sorts_nothing() {
    let mut h = harness();
    let (left, (x, y)) = place(&mut h, "files-head-name");
    h.press_down((x, y)).unwrap();
    h.drag_to(x + 20.0, y).unwrap();
    assert_eq!(h.app().0.order, [0, 1, 2]);
    h.drag_to(left + 200.0, y).unwrap();
    assert_eq!(h.app().0.order, [1, 0, 2]);
    h.drag_to(left + 330.0, y).unwrap();
    assert_eq!(h.app().0.order, [1, 2, 0]);
    h.release((left + 330.0, y)).unwrap();
    assert_eq!(h.app().0.sort, None);
    let (head, _) = place(&mut h, "files-head-name");
    let (cell, _) = place(&mut h, "files-cell-0-name");
    assert_eq!((head - left, cell - left), (180.0, 180.0));
    let tree = h.tree().unwrap();
    let text = tree.nodes.iter().find(|n| n.key.as_str() == "files-cell-3-name-text");
    assert_eq!(
        text.and_then(|n| n.text.as_deref()),
        Some("3:0"),
        "cells keep the index of the column given"
    );
    h.assert_clean();
}

#[test]
fn a_press_on_a_header_that_can_move_still_sorts() {
    let mut h = harness();
    h.click("files-head-size").unwrap();
    assert_eq!(h.app().0.sort.map(|(column, _)| column), Some(1));
    let (_, (x, y)) = place(&mut h, "files-head-kind");
    h.press_down((x, y)).unwrap();
    h.drag_to(x + 1.0, y).unwrap();
    h.release((x + 1.0, y)).unwrap();
    assert_eq!(h.app().0.sort.map(|(column, _)| column), Some(2), "a jitter is a press");
}

#[test]
fn a_hidden_column_has_no_nodes_and_the_next_takes_its_place() {
    let mut h = harness();
    let (size, _) = place(&mut h, "files-head-size");
    h.send(Msg::Hide(1));
    let (kind, _) = place(&mut h, "files-head-kind");
    assert_eq!(kind, size);
    let tree = h.tree().unwrap();
    assert!(!tree.nodes.iter().any(|node| node.key.as_str().contains("-size")));
    h.click("files-head-kind").unwrap();
    assert_eq!(h.app().0.sort.map(|(column, _)| column), Some(2));
    h.assert_clean();
}

/// How far the head of a column is from the cells under it.
fn head_off_cells(h: &mut Harness<Files>, column: &str) -> f32 {
    let (head, _) = place(h, &format!("files-head-{column}"));
    let (cell, _) = place(h, &format!("files-cell-0-{column}"));
    (head - cell).abs()
}

#[test]
fn the_header_stays_over_its_cells_when_the_table_can_scroll_less_than_it_was() {
    let mut h = harness().size(220, 260);
    h.scroll("files-body", 500.0, 0.0).unwrap();
    h.advance(1000);
    assert!(head_off_cells(&mut h, "kind") < 1.0, "scrolled to the end");
    h.send(Msg::Hide(1));
    assert!(head_off_cells(&mut h, "kind") < 1.0, "a column went");
    h.resize(300, 260);
    assert!(head_off_cells(&mut h, "kind") < 1.0, "the window grew");
    h.assert_clean();
}

#[test]
fn a_header_dragged_away_where_its_column_cannot_go_sorts_nothing() {
    let mut h = harness();
    let (_, (x, y)) = place(&mut h, "files-head-kind");
    for to in [(x + 60.0, y), (x, y + 80.0)] {
        h.press_down((x, y)).unwrap();
        h.drag_to(to.0, to.1).unwrap();
        h.release(to).unwrap();
        assert_eq!((h.app().0.sort, h.app().0.order.as_slice()), (None, &[0, 1, 2][..]));
    }
    h.assert_clean();
}
