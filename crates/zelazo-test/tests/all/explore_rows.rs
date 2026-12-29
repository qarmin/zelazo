//! The explorer tells a fault of every row once, whatever the rows are keyed by and show.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Role, Size, Style, TextOverflow};
use zelazo_test::{DesignRules, Explore, Harness, Rule};
use zelazo_widgets::{button, column};

const PEOPLE: [&str; 6] = [
    "Adelaide",
    "Bernadette",
    "Christopher",
    "Dominique",
    "Evangeline",
    "Ferdinand",
];

/// Two of the people at a time; none of their names fits.
struct People {
    first: usize,
}

impl App for People {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.first = (self.first + 2) % PEOPLE.len();
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let narrow = LayoutStyle {
            size: Size {
                width: Dimension::Px(30.0),
                height: Dimension::Px(20.0),
            },
            ..LayoutStyle::default()
        };
        let rows = PEOPLE.iter().skip(self.first).take(2).map(|name| {
            let text = Element::text(format!("name-of-{name}"), *name)
                .layout(narrow.clone())
                .style(Style::default().text_overflow(TextOverflow::Clip));
            Element::new(format!("person-{name}"), Role::ListItem)
                .named(*name)
                .child(text)
        });
        let list = Element::new("people", Role::List)
            .named("People")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .with_children(rows);
        column(cx, "page", Space::Md, [button(cx, "next", "Next").on_press(()), list])
    }
}

#[test]
fn a_fault_of_rows_keyed_by_names_is_told_once_in_a_run() {
    let plan = Explore::new(1).steps(40).design(DesignRules::desktop());
    let report = Harness::new(People { first: 0 }).size(300, 200).explore(&plan).unwrap();
    let design: Vec<&str> = (report.problems.iter())
        .filter(|problem| problem.rule == Rule::Design)
        .map(|problem| problem.detail.as_str())
        .collect();
    assert_eq!(design.len(), 1, "{design:#?}");
    assert!(design[0].contains("and 1 more like it"), "{design:#?}");
}
