//! What says something only by being seen and has no width or no height.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::Role;
use zelazo_test::{DesignLint, DesignRules, Harness};
use zelazo_widgets::{TableColumn, column, progress_bar, table};

/// A progress bar in every row: as it is, which leaves a cell empty, or told to fill the cell.
struct Copying {
    fills: bool,
}

impl App for Copying {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let columns = [TableColumn::new("done", "Done", 120.0)];
        let files = table(cx, "files", "Files", &columns, 2, 120.0).build_cells(
            |row, _| {
                let bar = progress_bar(&format!("done-{row}"), "Done", 0.5);
                if self.fills { bar.grow() } else { bar }
            },
            |_| (),
        );
        column(cx, "page", Space::Md, [progress_bar("all", "All of them", 0.0), files])
    }
}

#[test]
fn a_progress_bar_that_no_one_sees_is_reported() {
    let lints = |fills| {
        let mut h = Harness::new(Copying { fills }).size(300, 200);
        h.design_lints(&DesignRules::desktop()).expect("looked at")
    };
    let found = lints(false);
    let told = found.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(
        matches!(&found[0], DesignLint::NoSize { key, role: Role::ProgressBar, control: false, .. } if key == "done-0")
    );
    assert!(told[0].starts_with("the progress_bar done-0 is 0 x "), "{told:?}");
    assert_eq!(lints(true), []);
}
