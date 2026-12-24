//! The tree as lines to read: what a node's line says and which nodes have none.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::State;
use zelazo_test::Harness;
use zelazo_widgets::{
    ElementExt, TableColumn, button, checkbox, column, progress_bar, row, table, text_input, virtual_list,
};

struct Panel;

impl App for Panel {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let locked = button(cx, "locked", "Locked").on_press(()).state(State {
            disabled: true,
            ..State::default()
        });
        let list = virtual_list(cx, "rows", "Rows", 1000, 20.0)
            .build(|row| Element::text(format!("line-{row}"), format!("row {row}")));
        column(
            cx,
            "page",
            Space::Md,
            [
                row(cx, "bar", Space::Md, [button(cx, "save", "Save").on_press(()), locked]),
                checkbox(cx, "on", "On", true).on_toggle(|_| ()),
                text_input(cx, "name", "Name", "Ann").build().on_input(|_| ()),
                progress_bar("done", "Done", 0.25),
                list,
            ],
        )
    }
}

fn outline(size: (u32, u32)) -> Vec<String> {
    let mut h = Harness::new(Panel).size(size.0, size.1);
    h.tree().expect("a tree").outline()
}

fn line<'a>(lines: &'a [String], key: &str) -> &'a str {
    let key = format!("({key})");
    lines
        .iter()
        .find(|line| line.contains(&key))
        .unwrap_or_else(|| panic!("no line for {key} in {lines:#?}"))
}

#[test]
fn a_line_says_role_name_key_state_and_place() {
    let lines = outline((300, 300));
    assert!(line(&lines, "save").starts_with(r#"button "Save" (save) "#));
    assert!(line(&lines, "locked").contains(" disabled "));
    assert!(line(&lines, "on").starts_with(r#"checkbox "On" (on) checked "#));
    assert!(line(&lines, "name").starts_with(r#"text_input "Name" (name) = "Ann" "#));
    assert!(line(&lines, "done").contains(" = 0.25 "), "{}", line(&lines, "done"));
    let rows = line(&lines, "rows");
    assert!(
        rows.contains("of 1000 items") && rows.contains("scrolled y 0/"),
        "{rows}"
    );
    assert!(
        line(&lines, "line-0").starts_with(r#"  label "row 0" (line-0) "#),
        "inside the list"
    );
}

struct Files;

impl App for Files {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let columns = [
            TableColumn::new("name", "Name", 100.0),
            TableColumn::new("size", "Size", 60.0),
        ];
        table(cx, "files", "Files", &columns, 2, 120.0).build(|row, column| format!("{row}/{column}"), |_| ())
    }
}

#[test]
fn a_cell_says_the_label_it_holds() {
    let lines = Harness::new(Files).size(300, 200).tree().unwrap().outline();
    let cell = line(&lines, "files-cell-1-size");
    assert!(
        cell.trim_start().starts_with(r#"cell "1/1" (files-cell-1-size) "#),
        "{cell}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("(files-cell-1-size-text)")),
        "{lines:#?}"
    );
}

#[test]
fn boxes_that_arrange_and_labels_that_repeat_their_control_have_no_line() {
    let lines = outline((300, 300));
    for silent in [
        "(page)",
        "(bar)",
        "(save-label)",
        "(on-mark)",
        "(name-text)",
        "(rows-content)",
    ] {
        assert!(
            !lines.iter().any(|line| line.contains(silent)),
            "{silent} in {lines:#?}"
        );
    }
}
