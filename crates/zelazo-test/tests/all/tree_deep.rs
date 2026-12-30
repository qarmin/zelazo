//! A tree narrower than its deepest rows and rows with an icon before the label.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_test::{Harness, TreeDump};
use zelazo_widgets::{TreeInput, TreeRow, column, tree_view};

const DEPTH: usize = 12;
const ICON: f32 = 16.0;
const TREE_WIDTH: f32 = 160.0;

struct Deep {
    rows: Vec<TreeRow>,
}

impl App for Deep {
    type Msg = TreeInput;

    fn update(&mut self, _: TreeInput) -> Task<TreeInput> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TreeInput> {
        let tree = tree_view(cx, "deep", "Deep", &self.rows).height(340.0).build_icons(
            |index, row| {
                (!row.has_children).then(|| {
                    Element::container(format!("deep-icon-{index}")).layout(LayoutStyle {
                        size: Size {
                            width: Dimension::Px(ICON),
                            height: Dimension::Px(ICON),
                        },
                        shrink: 0.0,
                        ..LayoutStyle::default()
                    })
                })
            },
            |input| input,
        );
        let side = Element::container("side")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(TREE_WIDTH),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            })
            .child(tree);
        column(cx, "page", Space::Md, [side])
    }
}

fn deep_rows() -> Vec<TreeRow> {
    (0..=DEPTH)
        .map(|depth| TreeRow {
            id: format!("level-{depth}"),
            label: format!("level {depth}"),
            depth,
            has_children: depth < DEPTH,
            expanded: depth < DEPTH,
        })
        .collect()
}

fn rect(tree: &TreeDump, key: &str) -> zelazo_layout::Rect {
    tree.nodes
        .iter()
        .find(|n| n.key.as_str() == key)
        .unwrap_or_else(|| panic!("no node {key}"))
        .rect
}

#[test]
fn deep_rows_line_up_inside_a_narrow_tree_and_keep_the_start_of_their_label() {
    let mut h = Harness::new(Deep { rows: deep_rows() }).size(320, 400);
    h.frame().unwrap();
    let tree = h.tree().unwrap();
    let frame = rect(&tree, "deep");
    let first = rect(&tree, "deep-row-1-label").x - rect(&tree, "deep-row-0-label").x;
    assert_eq!(
        first,
        zelazo_theme::ControlSizes::default().tree_indent,
        "shallow rows keep the indent"
    );
    let deepest = rect(&tree, &format!("deep-row-{DEPTH}-label"));
    assert!(
        deepest.x + 20.0 <= frame.x + frame.width,
        "label at {} in a tree ending at {}",
        deepest.x,
        frame.x + frame.width
    );
    let row = rect(&tree, &format!("deep-row-{DEPTH}"));
    assert!(
        row.x + row.width <= frame.x + frame.width + 0.5,
        "{row:?} sticks out of {frame:?}"
    );
    h.assert_clean();
}

#[test]
fn an_icon_sits_between_the_mark_and_the_label() {
    let mut h = Harness::new(Deep { rows: deep_rows() }).size(320, 400);
    let tree = h.tree().unwrap();
    let mark = rect(&tree, &format!("deep-row-{DEPTH}-mark"));
    let icon = rect(&tree, &format!("deep-icon-{DEPTH}"));
    let label = rect(&tree, &format!("deep-row-{DEPTH}-label"));
    assert!(
        mark.x + mark.width <= icon.x + 0.5 && icon.x + ICON <= label.x + 0.5,
        "{mark:?} {icon:?} {label:?}"
    );
    assert!(
        tree.nodes.iter().all(|n| n.key.as_str() != "deep-icon-0"),
        "only rows given an icon have one"
    );
}
