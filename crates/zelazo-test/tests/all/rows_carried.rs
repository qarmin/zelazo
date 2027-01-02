//! Rows of a table and a tree carried to folders, in the same widget and in another one.

use zelazo_app::{App, DRAG_REST_MS, Element, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Cursor, tokens::color};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{
    RowDrop, TableColumn, TableInput, TableOutcome, TableState, TreeInput, TreeOutcome, TreeRow, TreeState, row, table,
    tree_view,
};

const ROW: f32 = 20.0;
const HEIGHT: f32 = 160.0;
/// The folders among the files of the table.
const FOLDERS: [usize; 2] = [0, 5];

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Files(TableInput),
    Folders(TreeInput),
    Forget,
}

/// What was carried where.
#[derive(Clone, Debug, PartialEq)]
struct Moved {
    files: Vec<usize>,
    folders: Vec<String>,
    into: (&'static str, RowDrop),
}

struct Explorer {
    files: TableState,
    folders: TreeState,
    rows: Vec<TreeRow>,
    /// The table takes what none of its rows does.
    whole: bool,
    told: Option<Moved>,
}

impl Explorer {
    fn flatten(&mut self) {
        let open = |id: &str| self.folders.expanded.contains(id);
        let folder = |id: &str, depth, has_children| TreeRow {
            id: id.to_owned(),
            label: id.to_owned(),
            depth,
            has_children,
            expanded: open(id),
        };
        let mut rows = vec![folder("home", 0, true)];
        if open("home") {
            rows.extend([folder("music", 1, false), folder("films", 1, false)]);
        }
        rows.push(folder("bin", 0, false));
        self.rows = rows;
    }

    fn moved(&mut self, place: &'static str, drop: RowDrop) {
        let from_tree = drop.from.as_str() == "folders";
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        if from_tree {
            folders = self.folders.carried().into_iter().map(str::to_owned).collect();
        } else {
            files = self.files.carried().into_iter().flatten().collect();
        }
        let into = (place, drop);
        self.told = Some(Moved { files, folders, into });
    }
}

impl App for Explorer {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Files(input) => {
                if let TableOutcome::Dropped(drop) = self.files.apply(input) {
                    self.moved("files", drop);
                }
            }
            Msg::Folders(input) => {
                if let TreeOutcome::Dropped(drop) = self.folders.apply(input, &self.rows) {
                    self.moved("folders", drop);
                }
                self.flatten();
            }
            Msg::Forget => self.told = None,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let files = table(cx, "files", "Files", &self.files.columns, 40, HEIGHT)
            .row_height(ROW)
            .header_height(ROW)
            .selects_many(&self.files.chosen)
            .reveal_selected(self.files.reveal)
            .carries_rows()
            .takes_on_rows(|row, _| row.map_or(self.whole, |row| FOLDERS.contains(&row)))
            .build(|row, _| format!("file {row}"), Msg::Files);
        let folders = tree_view(cx, "folders", "Folders", &self.rows)
            .row_height(ROW)
            .height(HEIGHT)
            .selected(self.folders.selected_row(&self.rows))
            .selects_many(&self.folders.chosen)
            .carries_rows()
            .takes_on_rows(|row, _| row.is_some())
            .build(Msg::Folders);
        let pane = |key: &str, child| Element::container(key).width(200.0).child(child);
        row(cx, "panes", Space::Md, [pane("left", folders), pane("right", files)])
    }
}

fn explorer_of(whole: bool) -> Harness<Explorer> {
    let mut explorer = Explorer {
        files: TableState::new(vec![TableColumn::new("name", "Name", 150.0)]),
        folders: TreeState::default(),
        rows: Vec::new(),
        whole,
        told: None,
    };
    explorer.flatten();
    Harness::new(explorer).size(440, 200)
}

fn explorer() -> Harness<Explorer> {
    explorer_of(false)
}

fn middle(h: &mut Harness<Explorer>, key: &str) -> (f32, f32) {
    let center = h.rect(key).unwrap_or_else(|_| panic!("{key}")).center();
    (center.x, center.y)
}

fn carry(h: &mut Harness<Explorer>, from: &str, to: &str) {
    let (x, y) = middle(h, from);
    h.press_down(Selector::Point(x, y)).expect("the pointer");
    let (x, y) = middle(h, to);
    h.drag_to(x, y).expect("the pointer");
}

fn let_go(h: &mut Harness<Explorer>, over: &str) -> Option<Moved> {
    let (x, y) = middle(h, over);
    h.release(Selector::Point(x, y)).expect("the pointer");
    h.assert_clean();
    let told = h.app().told.clone();
    h.send(Msg::Forget);
    told
}

fn chosen(h: &Harness<Explorer>) -> Vec<usize> {
    h.app().files.chosen.ranges().iter().cloned().flatten().collect()
}

fn files(rows: impl IntoIterator<Item = usize>, into: (&'static str, Option<usize>)) -> Moved {
    Moved {
        files: rows.into_iter().collect(),
        folders: Vec::new(),
        into: (
            into.0,
            RowDrop {
                from: "files".into(),
                row: into.1,
                held: Modifiers::NONE,
            },
        ),
    }
}

/// The nodes of the two widgets with the frame of what would take the thing carried.
fn framed(h: &Harness<Explorer>) -> Vec<String> {
    let mut framed = Vec::new();
    h.runtime().node().visit(|node, _| {
        if node.style.border == Some(color::ACCENT.into()) {
            framed.push(node.key.as_str().to_owned());
        }
    });
    framed
}

#[test]
fn selected_rows_go_to_a_folder_of_the_tree_together() {
    let mut h = explorer();
    h.click("files-row-1").unwrap();
    h.click_with("files-row-3", Modifiers::SHIFT).unwrap();
    carry(&mut h, "files-row-2", "folders-row-1");
    assert_eq!(framed(&h), ["folders-row-1"]);
    assert_eq!(h.cursor(), Cursor::Grabbing);
    assert_eq!(let_go(&mut h, "folders-row-1"), Some(files(1..4, ("folders", Some(1)))));
    assert_eq!(framed(&h), [""; 0]);
    assert_eq!(chosen(&h), [1, 2, 3], "a drag is no click");
}

#[test]
fn a_press_on_one_of_several_lets_the_others_go_with_the_button() {
    let mut h = explorer();
    h.click("files-row-1").unwrap();
    h.click_with("files-row-3", Modifiers::SHIFT).unwrap();
    let (x, y) = middle(&mut h, "files-row-2");
    h.press_down(Selector::Point(x, y)).unwrap();
    assert_eq!(chosen(&h), [1, 2, 3]);
    h.release(Selector::Point(x, y)).unwrap();
    assert_eq!(chosen(&h), [2]);

    h.click("folders-row-0").unwrap();
    h.click_with("folders-row-1", Modifiers::CTRL).unwrap();
    assert_eq!(h.app().folders.chosen.len(), 2);
    h.click("folders-row-0").unwrap();
    assert_eq!(h.app().folders.carried(), ["home"]);
}

#[test]
fn ctrl_held_from_the_press_on_copies_all_the_selected_rows_and_a_click_takes_one_out() {
    let mut h = explorer();
    h.click("files-row-1").unwrap();
    h.click_with("files-row-3", Modifiers::SHIFT).unwrap();
    press_with_ctrl(&mut h, "files-row-2");
    assert_eq!(chosen(&h), [1, 2, 3]);
    carry_on(&mut h, "files-row-5");
    let mut copied = files(1..4, ("files", Some(5)));
    copied.into.1.held = Modifiers::CTRL;
    assert_eq!(let_go(&mut h, "files-row-5"), Some(copied));
    assert_eq!(chosen(&h), [1, 2, 3]);
    h.click_with("files-row-2", Modifiers::CTRL).unwrap();
    assert_eq!(chosen(&h), [1, 3]);

    h.click("folders-row-1").unwrap();
    press_with_ctrl(&mut h, "folders-row-1");
    carry_on(&mut h, "folders-row-0");
    carry_on(&mut h, "folders-row-1");
    assert_eq!(h.cursor(), Cursor::NotAllowed, "a folder is not put into itself");
    let_go(&mut h, "folders-row-1");
    assert_eq!(h.app().folders.chosen.len(), 1);
    h.click_with("folders-row-1", Modifiers::CTRL).unwrap();
    assert_eq!(h.app().folders.chosen.len(), 0);
}

fn press_with_ctrl(h: &mut Harness<Explorer>, key: &str) {
    let (x, y) = middle(h, key);
    h.press_at(Selector::Point(x, y), Modifiers::CTRL, 1)
        .expect("the pointer");
}

#[test]
fn a_row_goes_into_a_folder_of_its_own_table_and_into_nothing_else() {
    let mut h = explorer();
    carry(&mut h, "files-row-2", "files-row-5");
    assert_eq!(framed(&h), ["files-row-5"]);
    assert_eq!(let_go(&mut h, "files-row-5"), Some(files([2], ("files", Some(5)))));

    carry(&mut h, "files-row-2", "files-row-3");
    assert_eq!((framed(&h).len(), h.cursor()), (0, Cursor::NotAllowed));
    assert_eq!(let_go(&mut h, "files-row-3"), None);

    carry(&mut h, "files-row-5", "files-row-4");
    carry_on(&mut h, "files-row-5");
    assert_eq!(h.cursor(), Cursor::NotAllowed, "a folder is not put into itself");
    assert_eq!(let_go(&mut h, "files-row-5"), None);

    let mut h = explorer_of(true);
    carry(&mut h, "files-row-2", "files-row-3");
    assert_eq!(framed(&h), ["files"]);
    assert_eq!(let_go(&mut h, "files-row-3"), Some(files([2], ("files", None))));
}

fn carry_on(h: &mut Harness<Explorer>, to: &str) {
    let (x, y) = middle(h, to);
    h.drag_to(x, y).expect("the pointer");
}

#[test]
fn a_closed_branch_opens_under_a_row_of_the_same_tree() {
    let mut h = explorer();
    carry(&mut h, "folders-row-1", "folders-row-0");
    h.advance(DRAG_REST_MS);
    assert_eq!(h.app().rows.len(), 4);
    carry_on(&mut h, "folders-row-2");
    let moved = let_go(&mut h, "folders-row-2").unwrap();
    assert_eq!(moved.folders, ["bin"]);
    assert_eq!((moved.into.0, moved.into.1.row), ("folders", Some(2)));
}

#[test]
fn a_press_on_a_mark_or_beside_the_rows_carries_nothing() {
    let mut h = explorer();
    h.click("folders-row-1").unwrap();
    carry(&mut h, "folders-row-0-mark", "files-row-5");
    let moved = let_go(&mut h, "files-row-5").unwrap();
    assert_eq!(moved.folders, [""; 0], "and not the row selected before");

    let tree = h.rect("folders").unwrap();
    h.press_down(Selector::Point(tree.x + 50.0, tree.bottom() - 10.0))
        .unwrap();
    carry_on(&mut h, "files-row-5");
    assert_eq!(framed(&h), [""; 0]);
    assert_eq!(let_go(&mut h, "files-row-5"), None);
}

#[test]
fn escape_gives_the_drag_up_and_the_rows_stay_selected() {
    let mut h = explorer();
    h.click("files-row-1").unwrap();
    h.click_with("files-row-3", Modifiers::SHIFT).unwrap();
    carry(&mut h, "files-row-2", "folders-row-1");
    h.key(zelazo_app::Key::Escape).unwrap();
    assert_eq!(framed(&h), [""; 0]);
    assert_eq!(let_go(&mut h, "folders-row-1"), None);
    assert_eq!(chosen(&h), [1, 2, 3]);
}

#[test]
fn rows_held_at_the_edge_scroll_to_a_folder_further_down() {
    let mut h = explorer();
    carry(&mut h, "files-row-2", "files-row-3");
    let table = h.rect("files").unwrap();
    h.drag_to(table.x + 50.0, table.bottom() - 2.0).unwrap();
    h.advance(200);
    assert!(scrolled(&h) > 0.0);
    carry_on(&mut h, "files-row-5");
    assert_eq!(framed(&h), ["files-row-5"]);
    assert_eq!(let_go(&mut h, "files-row-5"), Some(files([2], ("files", Some(5)))));
}

#[test]
fn a_finger_scrolls_the_rows_it_would_carry_with_a_mouse() {
    let mut h = explorer();
    h.set_drag_scrolls(true);
    let (x, y) = middle(&mut h, "files-row-5");
    h.press_down(Selector::Point(x, y)).unwrap();
    for step in 1..=6 {
        h.drag_to(x, y - 10.0 * step as f32).unwrap();
    }
    h.release(Selector::Point(x, y - 60.0)).unwrap();
    assert!(scrolled(&h) > 0.0);
    assert_eq!(h.app().told, None);
}

fn scrolled(h: &Harness<Explorer>) -> f64 {
    let scroll = &h.runtime().ui().scroll;
    scroll.get(&"files-body".into()).map_or(0.0, |at| at.y)
}
