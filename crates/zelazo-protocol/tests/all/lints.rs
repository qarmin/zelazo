//! `lints`: the faults of the screen as it is, with their nodes and numbers.

use serde_json::json;
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Position, Role, Size};
use zelazo_protocol::Server;
use zelazo_test::Harness;

use crate::common::{result, rpc};

struct Rows;

impl App for Rows {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        Element::container("root").with_children((0..3).map(|row| {
            Element::new(format!("row-{row}-delete"), Role::Button)
                .named("Delete")
                .on_press(())
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges {
                        left: Some(400.0),
                        top: Some(40.0 * row as f32),
                        right: None,
                        bottom: None,
                    },
                    size: Size {
                        width: Dimension::Px(30.0),
                        height: Dimension::Px(30.0),
                    },
                    ..LayoutStyle::default()
                })
        }))
    }
}

#[test]
fn lints_name_the_node_the_numbers_and_the_other_rows_with_the_same_fault() {
    let mut server = Server::new(Harness::new(Rows).size(300, 200));
    let told = result(&mut server, "lints", json!({}));
    assert_eq!(told["faults"], json!(1), "{told}");
    let lint = &told["lints"][0];
    assert_eq!(lint["kind"], json!("out_of_reach"));
    assert_eq!(lint["level"], json!("fault"));
    assert_eq!(lint["key"], json!("row-0-delete"));
    assert_eq!(lint["seen"], json!(0.0));
    assert_eq!(lint["also"], json!(["row-1-delete", "row-2-delete"]));
    assert!(lint["hint"].as_str().unwrap().contains("scroll"), "{told}");
    let refused = rpc(&mut server, "lints", json!({"rules": "watch"}));
    assert!(refused["error"].is_object(), "{refused}");
}

#[test]
fn with_fit_each_fault_of_another_size_names_its_case() {
    let mut server = Server::new(Harness::new(Rows).size(500, 200));
    assert_eq!(result(&mut server, "lints", json!({}))["faults"], json!(0));
    let told = result(&mut server, "lints", json!({"fit": true}));
    assert_eq!(told["faults"], json!(1), "{told}");
    let lint = &told["lints"][0];
    assert_eq!(
        lint["case"],
        json!({"change": "window", "width": 375.0, "height": 200.0})
    );
    assert_eq!(lint["key"], json!("row-0-delete"));
    assert_eq!(lint["also"], json!(["row-1-delete", "row-2-delete"]));
}
