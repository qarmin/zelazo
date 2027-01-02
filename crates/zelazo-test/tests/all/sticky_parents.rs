//! The open parents of a tree, and of a table whose rows are one, that stay at the top while their rows go by.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{
    TableColumn, TableInput, TableState, TreeInput, TreeRow, TreeTableState, column, flatten_tree, table, tree_view,
};

const ROW: f32 = 20.0;
const HEADER: f32 = 30.0;
const BORDER: f32 = 1.0;
/// What the rows have to show in.
const VIEW: f32 = 200.0;
/// A folder and its files.
const FOLDER: usize = 31;
/// A disk, its folders and their files.
const DISK: usize = 1 + 5 * FOLDER;
/// Where a press on any row lands beside its mark.
const LABEL: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Tree,
    TreeOfMany,
    Table,
    TableOfMany,
}

const KINDS: [Kind; 4] = [Kind::Tree, Kind::TreeOfMany, Kind::Table, Kind::TableOfMany];

struct Folder {
    id: String,
    inside: Vec<Self>,
}

fn folder(id: String, count: usize, inside: impl Fn(String) -> Folder) -> Folder {
    let inside = (0..count).map(|at| inside(format!("{id}.{at}"))).collect();
    Folder { id, inside }
}

#[derive(Clone, Debug)]
enum Msg {
    Tree(TreeInput),
    Table(TableInput),
}

struct Disks {
    kind: Kind,
    disks: Vec<Folder>,
    rows: Vec<TreeRow>,
    state: TreeTableState,
    direction: WritingDirection,
}

impl Disks {
    fn flatten(&mut self) {
        self.rows = flatten_tree(
            &self.disks,
            |folder| &folder.inside,
            |folder| folder.id.clone(),
            |folder| folder.id.clone(),
            &self.state.tree.expanded,
        );
    }
}

impl App for Disks {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Tree(input) => drop(self.state.tree.apply(input, &self.rows)),
            Msg::Table(input) => drop(self.state.apply(input, &self.rows)),
        }
        self.flatten();
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let (rows, state) = (&self.rows, &self.state.tree);
        cx.directed(self.direction, |cx| {
            let files = match self.kind {
                Kind::Tree | Kind::TreeOfMany => {
                    let tree = tree_view(cx, "files", "Files", rows)
                        .height(VIEW + 2.0 * BORDER)
                        .row_height(ROW)
                        .selected(state.selected_row(rows))
                        .reveal_selected(state.reveal)
                        .sticky_parents(true);
                    let tree = if self.kind == Kind::TreeOfMany {
                        tree.selects_many(&state.chosen)
                    } else {
                        tree
                    };
                    tree.build(Msg::Tree)
                }
                Kind::Table | Kind::TableOfMany => {
                    let height = HEADER + VIEW + 2.0 * BORDER;
                    let files = table(cx, "files", "Files", &self.state.table.columns, 0, height)
                        .header_height(HEADER)
                        .row_height(ROW);
                    let files = if self.kind == Kind::TableOfMany {
                        files.tree_of_many(rows, state)
                    } else {
                        files.tree(rows, state)
                    };
                    files.sticky_parents(true).build(
                        |row, _| rows.get(row).map_or_else(String::new, |row| row.label.clone()),
                        Msg::Table,
                    )
                }
            };
            column(cx, "page", Space::Md, [files])
        })
    }
}

fn harness_in(kind: Kind, direction: WritingDirection) -> Harness<Disks> {
    let file = |id| folder(id, 0, |id| folder(id, 0, |_| unreachable!()));
    let disks: Vec<Folder> = (0..3)
        .map(|disk| folder(disk.to_string(), 5, |id| folder(id, FOLDER - 1, file)))
        .collect();
    let columns = vec![TableColumn::new("name", "Name", 280.0)];
    let mut app = Disks {
        kind,
        disks,
        rows: Vec::new(),
        state: TreeTableState::new(TableState::new(columns)),
        direction,
    };
    for disk in &app.disks {
        let folders = disk.inside.iter().map(|folder| folder.id.clone());
        app.state.tree.expanded.extend(folders.chain([disk.id.clone()]));
    }
    app.flatten();
    let mut h = Harness::new(app).size(320, 300);
    h.settle();
    h
}

fn harness(kind: Kind) -> Harness<Disks> {
    harness_in(kind, WritingDirection::Ltr)
}

/// Where the rows begin, from the top of the widget.
fn head(h: &Harness<Disks>) -> f32 {
    match h.app().kind {
        Kind::Tree | Kind::TreeOfMany => BORDER,
        Kind::Table | Kind::TableOfMany => BORDER + HEADER,
    }
}

/// Where row `row` stands from the top of the rows in sight; `None` when it is not built.
fn top(h: &mut Harness<Disks>, row: usize) -> Option<f32> {
    let start = h.rect("files").expect("the files").y + head(h);
    let rect = h.rect(format!("files-row-{row}").as_str()).ok()?;
    Some(rect.y - start)
}

fn click(h: &mut Harness<Disks>, x: f32, y: f32) {
    let y = y + head(h);
    h.click(Selector::at("files", x, y)).expect("a click");
}

fn scroll(h: &mut Harness<Disks>, by: f32) {
    let key = match h.app().kind {
        Kind::Tree | Kind::TreeOfMany => "files",
        Kind::Table | Kind::TableOfMany => "files-body",
    };
    h.scroll(key, 0.0, by).expect("a scroll");
}

fn selected(h: &Harness<Disks>) -> Option<&str> {
    h.app().state.tree.selected.as_deref()
}

#[test]
fn the_way_to_the_rows_in_sight_stays_over_them() {
    for kind in KINDS {
        let mut h = harness(kind);
        scroll(&mut h, 7.0);
        assert_eq!((top(&mut h, 0), top(&mut h, 1)), (Some(0.0), Some(ROW)), "{kind:?}");
        scroll(&mut h, 93.0);
        assert_eq!((top(&mut h, 0), top(&mut h, 1)), (Some(0.0), Some(ROW)), "{kind:?}");
        assert_eq!(top(&mut h, 7), Some(2.0 * ROW), "{kind:?}");

        // The next folder comes up to the place of this one and pushes it under the disk.
        let second = (1 + FOLDER) as f32 * ROW;
        scroll(&mut h, second - 100.0 - 32.0);
        assert_eq!(top(&mut h, 1 + FOLDER), Some(32.0), "{kind:?}");
        assert_eq!((top(&mut h, 0), top(&mut h, 1)), (Some(0.0), Some(12.0)), "{kind:?}");
        click(&mut h, LABEL, 15.0);
        assert_eq!(selected(&h), Some("0"), "{kind:?}: the disk lies over its folder");

        // The next disk pushes this one out.
        scroll(&mut h, DISK as f32 * ROW - 5.0);
        assert_eq!(top(&mut h, DISK), Some(5.0), "{kind:?}");
        assert_eq!(top(&mut h, 0), Some(5.0 - ROW), "{kind:?}");
        h.assert_clean();
    }
}

#[test]
fn a_press_on_a_parent_at_the_top_goes_to_it() {
    for kind in KINDS {
        let mut h = harness(kind);
        scroll(&mut h, 300.0);
        click(&mut h, LABEL, ROW + 5.0);
        assert_eq!(selected(&h), Some("0.0"), "{kind:?}");
        h.settle();
        assert_eq!(
            [0, 1, 2].map(|row| top(&mut h, row)),
            [0.0, ROW, 2.0 * ROW].map(Some),
            "{kind:?}: it stands where it was pressed, its rows under it"
        );
        h.assert_clean();
    }
}

#[test]
fn the_mark_of_a_parent_at_the_top_closes_it_and_shows_it() {
    for (kind, direction) in KINDS
        .into_iter()
        .flat_map(|kind| [(kind, WritingDirection::Ltr), (kind, WritingDirection::Rtl)])
    {
        let mut h = harness_in(kind, direction);
        scroll(&mut h, (DISK + 40) as f32 * ROW);
        assert_eq!(top(&mut h, DISK), Some(0.0), "{kind:?}");
        let mark = h.rect(format!("files-row-{DISK}-mark").as_str()).expect("the mark");
        h.click(Selector::Point(mark.x + 4.0, mark.y + 4.0)).expect("a click");
        h.settle();
        assert!(!h.app().state.tree.expanded.contains("1"), "{kind:?} {direction:?}");
        assert_eq!(selected(&h), Some("1"), "{kind:?}");
        assert_eq!(h.app().rows.len(), 2 * DISK + 1, "{kind:?}");
        assert_eq!(top(&mut h, DISK), Some(0.0), "{kind:?}");
        h.assert_clean();
    }
}

#[test]
fn the_keys_reach_no_row_under_a_parent() {
    for kind in KINDS {
        let mut h = harness(kind);
        h.focus("files").expect("the focus");
        scroll(&mut h, 300.0);
        click(&mut h, LABEL, 3.0 * ROW + 5.0);
        let row = h.app().state.tree.selected_row(&h.app().rows).expect("a row");
        for up in 1..=8 {
            h.press_key(Key::Up, Modifiers::NONE).expect("a key");
            h.settle();
            assert_eq!(h.app().state.tree.selected_row(&h.app().rows), Some(row - up));
            assert!(top(&mut h, row - up) >= Some(2.0 * ROW), "{kind:?}: {up}");
        }
        // A page goes on with the last row that was seen.
        h.press_key(Key::PageDown, Modifiers::NONE).expect("a key");
        let before = h.app().state.tree.selected_row(&h.app().rows);
        h.press_key(Key::PageDown, Modifiers::NONE).expect("a key");
        h.settle();
        let after = h.app().state.tree.selected_row(&h.app().rows);
        assert_eq!(after, before.map(|row| row + 8), "{kind:?}");
        h.assert_clean();
    }
}

/// The color of row `row` away from its text.
fn fill(h: &mut Harness<Disks>, row: usize) -> [u8; 4] {
    let rect = h.rect(format!("files-row-{row}").as_str()).expect("the row");
    let at = (rect.x + LABEL, rect.y + 2.0);
    let frame = h.frame().expect("a frame");
    frame.pixel(at.0 as u32, at.1 as u32).expect("a pixel in the window")
}

#[test]
fn the_row_under_the_pointer_is_the_parent_that_is_seen() {
    for kind in KINDS {
        let mut h = harness(kind);
        scroll(&mut h, 300.0);
        let rest = [0, 1, 17].map(|row| fill(&mut h, row));
        assert_eq!(
            rest, [rest[0]; 3],
            "{kind:?}: the rows under a parent do not show through"
        );
        let y = head(&h) + ROW + 5.0;
        h.hover(Selector::at("files", LABEL, y)).expect("a move");
        let hovered = [0, 1, 17].map(|row| fill(&mut h, row) != rest[0]);
        assert_eq!(hovered, [false, true, false], "{kind:?}");
    }
}
