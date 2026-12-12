//! A disabled dropdown, tabs, table and tree send nothing for a press or a key.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, HarnessError};
use zelazo_widgets::{DropdownState, TableColumn, TreeRow, column, dropdown, table, tabs, tree_view};

#[derive(Default)]
struct Controls {
    disabled: bool,
    heard: Vec<&'static str>,
}

impl App for Controls {
    type Msg = &'static str;

    fn update(&mut self, msg: &'static str) -> Task<&'static str> {
        self.heard.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<&'static str> {
        let options = ["Small", "Large"].map(String::from);
        let state = DropdownState {
            selected: Some(0),
            disabled: self.disabled,
            ..DropdownState::default()
        };
        let columns = [TableColumn::new("name", "Name", 120.0)];
        let rows = ["a", "b", "c"].map(|id| TreeRow {
            id: id.to_owned(),
            label: id.to_owned(),
            depth: 0,
            has_children: false,
            expanded: false,
        });
        column(
            cx,
            "page",
            Space::Md,
            [
                dropdown(cx, "size", "Size", &options, state, 160.0, |_| "dropdown"),
                tabs(cx, "tabs", ["A", "B"], 0)
                    .disabled(self.disabled)
                    .on_select(Element::container("body"), |_| "tabs"),
                table(cx, "table", "Table", &columns, 3, 100.0)
                    .disabled(self.disabled)
                    .build(|row, _| format!("row {row}"), |_| "table"),
                tree_view(cx, "tree", "Tree", &rows, 60.0)
                    .disabled(self.disabled)
                    .build(|_| "tree"),
            ],
        )
    }
}

fn harness(disabled: bool) -> Harness<Controls> {
    Harness::new(Controls {
        disabled,
        heard: Vec::new(),
    })
    .size(400, 400)
}

fn press_all(h: &mut Harness<Controls>) -> Vec<bool> {
    ["size-trigger", "tabs-tab-1", "table", "tree"]
        .into_iter()
        .map(|key| match h.click(key) {
            Ok(_) => false,
            Err(HarnessError::Dispatch(_)) => true,
            Err(error) => panic!("{key}: {error:?}"),
        })
        .collect()
}

#[test]
fn enabled_controls_hear_presses() {
    let mut h = harness(false);
    assert_eq!(press_all(&mut h), [false; 4]);
    for control in ["dropdown", "tabs", "table", "tree"] {
        assert!(h.app().heard.contains(&control), "{control}: {:?}", h.app().heard);
    }
}

#[test]
fn disabled_controls_refuse_presses_and_keys() {
    let mut h = harness(true);
    assert_eq!(press_all(&mut h), [true; 4]);
    for key in ["size-trigger", "table", "tree"] {
        drop(h.focus(key));
        drop(h.press_key(Key::Down, Modifiers::NONE));
    }
    assert!(h.app().heard.is_empty(), "{:?}", h.app().heard);
    assert!(h.tree().unwrap().nodes.iter().all(|n| n.key.as_str() != "size-list"));
}
