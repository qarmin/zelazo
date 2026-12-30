//! A tree takes the room of its parent, and the icons of its rows keep their size beside a long label.

use zelazo_app::{App, Element, TOOLTIP_DELAY_MS, Task, ViewCx};
use zelazo_ir::{FlexDirection, LayoutStyle};
use zelazo_test::{DesignRules, Harness};
use zelazo_widgets::{TreeInput, TreeRow, tree_view};

struct Page(Vec<TreeRow>);

impl App for Page {
    type Msg = TreeInput;

    fn update(&mut self, _: TreeInput) -> Task<TreeInput> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TreeInput> {
        let tree = tree_view(cx, "tree", "Tree", &self.0).build_icons(
            |index, _| {
                Some(
                    Element::container(format!("icon-{index}"))
                        .height(16.0)
                        .child(Element::container(format!("in-{index}")).width(16.0)),
                )
            },
            |input| input,
        );
        Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .fill()
            .child(tree)
    }
}

fn harness(rows: usize) -> Harness<Page> {
    let rows = (0..rows).map(|index| TreeRow {
        id: index.to_string(),
        label: format!("A label of row {index} that is much longer than the tree is wide"),
        depth: 0,
        has_children: false,
        expanded: false,
    });
    let mut h = Harness::new(Page(rows.collect())).size(200, 300);
    h.settle();
    h
}

#[test]
fn a_tree_without_a_height_fills_its_parent_and_builds_the_rows_it_shows() {
    let mut h = harness(1000);
    assert_eq!(h.rect("tree").unwrap().height, 300.0);
    let tree = h.tree().unwrap();
    assert!(tree.node("tree-row-12").is_some());
    assert!(tree.node("tree-row-40").is_none());
    h.resize(200, 1200);
    h.settle();
    assert!(h.tree().unwrap().node("tree-row-45").is_some());
    h.assert_clean();
}

#[test]
fn an_icon_keeps_its_size_and_a_distance_to_a_long_label() {
    let mut h = harness(3);
    let (icon, label) = (h.rect("icon-0").unwrap(), h.rect("tree-row-0-label").unwrap());
    assert_eq!(icon.width, 16.0);
    assert!(label.x - icon.right() >= 4.0, "{icon:?} {label:?}");
}

#[test]
fn a_label_the_tree_is_too_narrow_for_has_a_hint_of_the_whole() {
    let mut h = harness(3);
    let whole = h.text("tree-row-1-label").unwrap();
    assert_eq!(h.design_lints(&DesignRules::desktop().with_advice()).unwrap(), []);
    let narrow = h.rect("tree-row-1-label").unwrap();
    assert!(narrow.right() <= 200.0, "{narrow:?}");
    h.hover((60.0, narrow.y + 10.0)).unwrap();
    h.advance(TOOLTIP_DELAY_MS);
    assert!(
        h.rect("tree-row-1-label-tooltip").is_ok(),
        "the frame tells what is cut"
    );
    assert_eq!(h.text("tree-row-1-label-tooltip-text").unwrap(), whole);
    h.resize(900, 300);
    let below = h.rect("tree-row-2-label").unwrap().y + 10.0;
    h.hover((60.0, below)).unwrap();
    h.advance(TOOLTIP_DELAY_MS);
    assert!(h.rect("tree-row-2-label-tooltip").is_err(), "all of it is shown");
    assert!(h.rect("tree-row-2-label").unwrap().width > narrow.width);
    h.assert_clean();
}
