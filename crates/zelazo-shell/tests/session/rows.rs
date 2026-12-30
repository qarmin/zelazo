//! The rows of a table, a tree or a list under the pointer: the view is built when it comes to another one, not on every move.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;
use zelazo_widgets::{ListState, TableColumn, TreeRow, column, label, table, tree_view, virtual_list};

struct Rows {
    builds: Arc<AtomicUsize>,
    columns: Vec<TableColumn>,
    branches: Vec<TreeRow>,
    list: ListState,
}

impl App for Rows {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        self.builds.fetch_add(1, Ordering::Relaxed);
        let table = table(cx, "table", "Table", &self.columns, 20, 150.0).build(|row, _| row.to_string(), |_| ());
        let tree = tree_view(cx, "tree", "Tree", &self.branches)
            .height(100.0)
            .build(|_| ());
        let list = virtual_list(cx, "list", "List", 20, 24.0).height(100.0).build_many(
            &self.list,
            |row| label(&format!("item-{row}"), row.to_string()),
            |_| (),
        );
        column(cx, "page", Space::Md, [table, tree, list])
    }
}

#[test]
fn a_pointer_moving_within_a_row_builds_no_view() {
    let builds = Arc::new(AtomicUsize::new(0));
    let rows = Rows {
        builds: Arc::clone(&builds),
        columns: vec![TableColumn::new("number", "Number", 200.0)],
        branches: (0..20)
            .map(|index| TreeRow {
                id: index.to_string(),
                label: index.to_string(),
                depth: 0,
                has_children: false,
                expanded: false,
            })
            .collect(),
        list: ListState::default(),
    };
    let mut h = Harness::new(rows).size(300, 500).incremental();
    h.runtime_mut().check_views(false);
    let mut session = Session::new(Server::new(h));
    session.paint().unwrap();
    for (first, second) in [
        ("table-row-1", "table-row-2"),
        ("tree-row-1", "tree-row-2"),
        ("list-row-1", "list-row-2"),
    ] {
        let row = session.harness_mut().rect(first).unwrap();
        let next = session.harness_mut().rect(second).unwrap();
        session.pointer_moved(row.x + 10.0, row.y + 5.0);
        session.paint().unwrap();
        let before = builds.load(Ordering::Relaxed);
        for step in 1..20_u8 {
            session.pointer_moved(row.x + 10.0 + f32::from(step), row.y + 5.0 + f32::from(step % 5));
            assert!(!session.needs_frame(), "{first}: a move costs no frame");
        }
        assert_eq!(builds.load(Ordering::Relaxed), before, "{first}");
        session.pointer_moved(next.x + 10.0, next.y + 5.0);
        assert!(session.needs_frame(), "{second} looks hovered now");
        session.paint().unwrap();
        assert_eq!(builds.load(Ordering::Relaxed), before + 1, "{second}");
    }
}
