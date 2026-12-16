use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Code, Dimension, Edges, LayoutStyle, Position, Size, Style};
use zelazo_test::{Harness, TreeDump, TreeNode};

fn node<'a>(tree: &'a TreeDump, key: &str) -> &'a TreeNode {
    tree.nodes
        .iter()
        .find(|n| n.key.as_str() == key)
        .unwrap_or_else(|| panic!("no node {key}"))
}

#[test]
fn covered_by_names_what_hides_a_node() {
    struct Overlap;
    impl App for Overlap {
        type Msg = u8;

        fn update(&mut self, _: u8) -> Task<u8> {
            Task::none()
        }

        fn view(&self, _cx: &ViewCx) -> Element<u8> {
            let at = |key: &str, x: f32, y: f32| {
                Element::container(key)
                    .layout(LayoutStyle {
                        position: Position::Absolute,
                        inset: Edges {
                            left: Some(x),
                            top: Some(y),
                            ..Edges::default()
                        },
                        size: Size {
                            width: Dimension::Px(80.0),
                            height: Dimension::Px(80.0),
                        },
                        ..LayoutStyle::default()
                    })
                    .style(Style {
                        fill: Some("color.surface".into()),
                        ..Style::default()
                    })
            };
            Element::container("root").with_children([at("under", 10.0, 10.0), at("over", 50.0, 50.0)])
        }
    }
    let mut h = Harness::new(Overlap).size(200, 200);
    let tree = h.tree().unwrap();
    assert_eq!(
        node(&tree, "under").covered_by.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("over")
    );
    assert_eq!(node(&tree, "over").covered_by, None);
    assert!(node(&tree, "over").z > node(&tree, "under").z);
}

struct Bad;

impl App for Bad {
    type Msg = u8;

    fn update(&mut self, _: u8) -> Task<u8> {
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<u8> {
        Element::container("root").child(Element::text("label", "x").on_press(1))
    }
}

#[test]
#[should_panic(expected = "W-APP-002")]
fn a_warning_fails_the_test_by_default() {
    Harness::new(Bad).assert_clean();
}

#[test]
fn a_listed_exception_or_a_looser_minimum_lets_it_pass() {
    Harness::new(Bad).allow(Code::EventNotSupportedByRole).assert_clean();
    Harness::new(Bad).fail_from(zelazo_ir::Severity::Error).assert_clean();
    let mut h = Harness::new(Bad);
    assert_eq!(h.failures().unwrap().len(), 1);
}
