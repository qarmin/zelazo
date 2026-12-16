use zelazo_app::{App, Element, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Code, Role};
use zelazo_test::Harness;
use zelazo_widgets::{TableColumn, TableInput, column, row, table};

struct Picker {
    columns: Vec<TableColumn>,
    chosen: Vec<usize>,
}

impl App for Picker {
    type Msg = TableInput;

    fn update(&mut self, input: TableInput) -> Task<TableInput> {
        if let TableInput::Select { row, modifiers } = input {
            if modifiers.ctrl {
                self.chosen.push(row);
            } else {
                self.chosen = vec![row];
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        let chosen = self.chosen.clone();
        let files = table(cx, "files", "Files", &self.columns, 50, 240.0)
            .selection(move |row| chosen.contains(&row))
            .build_cells(
                |row_index, column| {
                    let key = format!("files-content-{row_index}-{}", column.key);
                    if column.index == 0 {
                        row(
                            cx,
                            &format!("{key}-name"),
                            Space::Sm,
                            [
                                Element::image(format!("{key}-icon"), "folder.png")
                                    .width(16.0)
                                    .height(16.0),
                                Element::text(format!("{key}-text"), format!("dir {row_index}")),
                            ],
                        )
                    } else {
                        Element::text(key, format!("{row_index} items"))
                    }
                },
                |input| input,
            );
        column(cx, "page", Space::Md, [files])
    }
}

fn harness() -> Harness<Picker> {
    Harness::new(Picker {
        columns: vec![
            TableColumn::new("name", "Name", 160.0),
            TableColumn::new("count", "Count", 90.0),
        ],
        chosen: Vec::new(),
    })
    .size(400, 300)
}

#[test]
fn a_cell_can_hold_any_element_and_several_rows_can_be_selected() {
    let mut h = harness();
    let tree = h.tree().unwrap();
    let problems: Vec<_> = tree
        .diagnostics
        .iter()
        .filter(|d| d.code != Code::MissingAsset)
        .collect();
    assert!(problems.is_empty(), "{problems:?}");
    assert!(tree.nodes.iter().any(|n| n.key.as_str() == "files-content-0-name-icon"));
    h.click("files-row-1").unwrap();
    h.click_with(
        "files-row-3",
        Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        },
    )
    .unwrap();
    let tree = h.tree().unwrap();
    let selected: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|n| n.role == Role::Row && n.state.selected)
        .map(|n| n.key.as_str())
        .collect();
    assert_eq!(selected, ["files-row-1", "files-row-3"]);
}

struct Cards;

impl App for Cards {
    type Msg = TableInput;

    fn update(&mut self, _: TableInput) -> Task<TableInput> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        let columns = [TableColumn::new("name", "Name", 300.0)];
        table(cx, "cards", "Cards", &columns, 1000, 240.0).build_rows(
            |index| {
                row(
                    cx,
                    &format!("card-{index}"),
                    Space::Sm,
                    [
                        Element::text(format!("card-{index}-title"), format!("Card {index}")),
                        Element::text(format!("card-{index}-note"), "note"),
                    ],
                )
            },
            |input| input,
        )
    }
}

#[test]
fn a_whole_row_can_be_the_applications_own_and_stays_virtualized() {
    let mut h = Harness::new(Cards).size(400, 300);
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let keys: Vec<&str> = tree.nodes.iter().map(|n| n.key.as_str()).collect();
    assert!(keys.contains(&"card-0-title") && keys.contains(&"card-0-note"));
    assert!(!keys.contains(&"card-900-title"));
    h.click("cards-row-2").unwrap();
    let tree = h.tree().unwrap();
    let selected = tree
        .nodes
        .iter()
        .filter(|n| n.role == Role::Row && n.state.selected)
        .count();
    assert_eq!(selected, 0, "no selection state was set by the application");
}
