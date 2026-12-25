//! A rubber band dragged over the rows of a table.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_test::{Explore, Harness, Selector};
use zelazo_widgets::{TableColumn, TableInput, TableOutcome, TableState, column, table};

const HEADER: f32 = 30.0;
const ROW: f32 = 20.0;
const HEIGHT: f32 = 242.0;

struct Files {
    table: TableState,
    direction: WritingDirection,
    rows: usize,
    sorts: usize,
}

impl App for Files {
    type Msg = TableInput;

    fn update(&mut self, input: TableInput) -> Task<TableInput> {
        if let TableOutcome::Sorted { .. } = self.table.apply(input) {
            self.sorts += 1;
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        cx.directed(self.direction, |cx| {
            let files = table(cx, "files", "Files", &self.table.columns, self.rows, HEIGHT)
                .header_height(HEADER)
                .row_height(ROW)
                .selects_many(&self.table.chosen)
                .rubber_band(self.table.band())
                .reveal_selected(self.table.reveal)
                .build(|row, _| format!("file {row}"), |input| input);
            column(cx, "page", Space::Md, [files])
        })
    }
}

fn harness_from(rows: usize, columns: usize, direction: WritingDirection) -> Harness<Files> {
    let columns = (0..columns).map(|at| TableColumn::new(format!("c{at}"), format!("C{at}"), 200.0));
    let files = Files {
        table: TableState::new(columns.collect()),
        direction,
        rows,
        sorts: 0,
    };
    let mut h = Harness::new(files).size(302, 300);
    h.settle();
    h
}

fn harness(rows: usize, columns: usize) -> Harness<Files> {
    harness_from(rows, columns, WritingDirection::Ltr)
}

fn chosen(h: &Harness<Files>) -> Vec<usize> {
    h.app().table.chosen.rows().collect()
}

fn scrolled(h: &Harness<Files>) -> (f64, f64) {
    let at = h.runtime().ui().scroll.get(&"files-body".into());
    at.map_or((0.0, 0.0), |at| (at.x, at.y))
}

/// Drags between points given from the top left corner of the first row, and leaves the button down.
fn drag(h: &mut Harness<Files>, from: (f32, f32), to: (f32, f32), modifiers: Modifiers) {
    let place = |(x, y): (f32, f32)| (x + 1.0, y + HEADER + 1.0);
    let from = place(from);
    h.press_at(Selector::Point(from.0, from.1), modifiers, 1)
        .expect("the table is there");
    let to = place(to);
    h.drag_to(to.0, to.1).expect("a drag");
}

#[test]
fn a_band_selects_the_rows_it_touches_and_escape_brings_the_selection_back() {
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        let mut h = harness_from(1000, 1, direction);
        drag(&mut h, (50.0, 25.0), (120.0, 61.0), Modifiers::NONE);
        assert_eq!(chosen(&h), [1, 2, 3], "{direction:?}");
        let band = h.rect("files-band").unwrap();
        assert_eq!(
            (band.x, band.y, band.width, band.height),
            (51.0, HEADER + 26.0, 70.0, 36.0),
            "{direction:?}"
        );
        h.drag_to(120.0, HEADER + 46.0).unwrap();
        assert_eq!(chosen(&h), [1, 2]);
        h.release((120.0, HEADER + 46.0)).unwrap();
        h.rect("files-band").unwrap_err();

        drag(&mut h, (40.0, 105.0), (50.0, 125.0), Modifiers::CTRL);
        assert_eq!(chosen(&h), [1, 2, 5, 6], "Ctrl adds");
        h.press_key(Key::Escape, Modifiers::NONE).unwrap();
        h.rect("files-band").unwrap_err();
        assert_eq!(chosen(&h), [1, 2, 5], "as after the press");
        h.release((20.0, 150.0)).unwrap();
        assert_eq!((chosen(&h), h.app().sorts), (vec![1, 2, 5], 0));
        h.assert_clean();
    }
}

#[test]
fn a_band_begins_below_the_rows_and_a_press_there_selects_nothing() {
    let mut h = harness(4, 1);
    drag(&mut h, (100.0, 150.0), (60.0, 50.0), Modifiers::NONE);
    assert_eq!(chosen(&h), [2, 3]);
    h.release((60.0, HEADER + 51.0)).unwrap();
    assert_eq!(chosen(&h), [2, 3]);
    h.click_with(Selector::Point(100.0, 200.0), Modifiers::CTRL).unwrap();
    assert_eq!(chosen(&h), [2, 3]);
    h.click(Selector::Point(100.0, 200.0)).unwrap();
    assert!(chosen(&h).is_empty());
    h.assert_clean();
}

#[test]
fn a_band_at_the_edges_scrolls_both_ways_and_one_from_the_header_is_none() {
    let mut h = harness(1000, 4);
    drag(&mut h, (50.0, 30.0), (310.0, 260.0), Modifiers::NONE);
    h.advance(1000);
    h.settle();
    let (x, y) = scrolled(&h);
    assert!(x > 100.0 && y > 100.0, "{x} {y}");
    let last = ((y + 260.0) / f64::from(ROW)).ceil() as usize;
    assert_eq!(chosen(&h), (1..last).collect::<Vec<_>>());
    h.release((311.0, HEADER + 261.0)).unwrap();

    let mut h = harness(1000, 4);
    drag(&mut h, (50.0, -20.0), (60.0, 260.0), Modifiers::NONE);
    h.advance(1000);
    h.settle();
    h.rect("files-band").unwrap_err();
    assert_eq!((chosen(&h), scrolled(&h), h.app().sorts), (vec![], (0.0, 0.0), 1));
    h.release((60.0, HEADER + 261.0)).unwrap();
    h.assert_clean();
}

#[test]
fn a_finger_scrolls_the_table_instead() {
    let mut h = harness(1000, 1).drag_scrolls(true);
    h.flick(Selector::Point(100.0, 200.0), Selector::Point(105.0, 60.0), 200)
        .unwrap();
    assert!(scrolled(&h).1 > 100.0);
    assert!(chosen(&h).is_empty());
}

#[test]
fn random_input_finds_no_problem() {
    for (rows, columns) in [(200, 1), (5, 4)] {
        let report = harness(rows, columns).explore(&Explore::new(1).steps(120)).unwrap();
        assert!(report.passed(), "{}", report.summary());
        assert_eq!(harness(rows, columns).monkey(2, 150), Ok(()));
    }
}
