//! The explorer names the controls whose key is made of what they show.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::{Explore, Harness, Rule};
use zelazo_widgets::{ElementExt as _, button, column, label, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Name(String),
    More,
    Next,
    Remove(u32),
}

struct Form {
    /// Keys that change with the value, or none that do.
    unstable: bool,
    name: String,
    count: u32,
    page: u32,
    rows: Vec<u32>,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(name) => self.name = name,
            Msg::More => self.count += 1,
            Msg::Next => self.page += 1,
            Msg::Remove(row) => self.rows.retain(|kept| *kept != row),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let (name, more) = if self.unstable {
            (format!("name-{}", self.name.len()), format!("more-{}", self.count))
        } else {
            ("name".to_owned(), "more".to_owned())
        };
        let page = self.page;
        let fixed = [
            text_input(cx, &name, "Name", self.name.clone())
                .build()
                .on_input(Msg::Name),
            button(cx, more, "More").on_press(Msg::More),
            // The next page of a wizard and the row that moves up are other controls at the same place.
            label(&format!("page-{page}"), format!("Page {page}")),
            button(cx, format!("next-{page}"), "Next").on_press(Msg::Next),
        ];
        let rows = self
            .rows
            .iter()
            .map(|row| button(cx, format!("remove-{row}"), "Remove").on_press(Msg::Remove(*row)));
        column(cx, "form", Space::Md, fixed.into_iter().chain(rows))
    }
}

fn unstable(unstable: bool) -> Vec<String> {
    let form = Form {
        unstable,
        name: "Ann".to_owned(),
        count: 0,
        page: 0,
        rows: (0..4).collect(),
    };
    let mut h = Harness::new(form).size(400, 600);
    let report = h
        .explore(&Explore::new(1).steps(200).blind_percent(0))
        .expect("explored");
    assert!(report.passed(), "{}", report.summary());
    let warnings = report.warnings().filter(|warning| warning.rule == Rule::UnstableKey);
    let keys = warnings.filter_map(|warning| warning.node.as_ref());
    let mut names: Vec<String> = keys
        .map(|key| key.as_str().split('-').next().unwrap_or_default().to_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_control_whose_key_changes_with_its_value_is_a_warning_once() {
    assert_eq!(unstable(true), ["more", "name"]);
}

#[test]
fn a_page_turned_and_a_row_removed_under_the_pointer_are_no_unstable_keys() {
    assert_eq!(unstable(false), [""; 0]);
}
