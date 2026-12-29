//! Findings that name the box to blame: one that does not grow around a squeezed scroll box, and one that reaches out of
//! the window with all that is in it. The same screen put right stays silent.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::{DesignLint, DesignRules, Harness};
use zelazo_widgets::tabs;

struct Screen<F>(F);

impl<F: Fn(&ViewCx) -> Element<()> + 'static> App for Screen<F> {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        (self.0)(cx)
    }
}

fn faults(view: impl Fn(&ViewCx) -> Element<()> + 'static) -> Vec<DesignLint> {
    Harness::new(Screen(view))
        .size(300, 400)
        .design_lints(&DesignRules::desktop())
        .expect("the lints")
}

fn column(key: &str) -> Element<()> {
    Element::container(key).layout(LayoutStyle {
        direction: FlexDirection::Column,
        ..LayoutStyle::default()
    })
}

/// Rows of 30 units in a box that takes the room it is given and scrolls.
fn list(rows: usize) -> Element<()> {
    column("list")
        .takes_rest()
        .map_node(|mut node| {
            node.layout.overflow_y = Overflow::Scroll;
            node
        })
        .with_children((0..rows).map(|row| {
            Element::text(format!("row-{row}"), format!("Row {row}")).map_node(|mut node| {
                node.layout.shrink = 0.0;
                node.layout.size.height = Dimension::Px(30.0);
                node
            })
        }))
}

/// A page that is 120 high because nothing tells it to grow, with a list in it.
fn page() -> Element<()> {
    column("page")
        .map_node(|mut node| {
            node.layout.basis = Dimension::Px(120.0);
            node
        })
        .child(list(20))
}

#[test]
fn a_list_squeezed_beside_empty_room_names_the_box_that_does_not_grow() {
    let found = faults(|_| column("root").child(page()));
    let [
        DesignLint::SqueezedScroll {
            key,
            room,
            content,
            inside,
            empty,
            still,
        },
    ] = found.as_slice()
    else {
        panic!("{found:?}");
    };
    assert_eq!(
        (key.as_str(), inside.as_str(), still.as_str()),
        ("list", "root", "page")
    );
    assert_eq!((*room, *content, *empty), (120.0, 600.0, 280.0));
}

#[test]
fn a_list_that_is_short_on_purpose_or_has_all_the_room_is_silent() {
    assert_eq!(faults(|_| column("root").child(page().grow())), []);
    assert_eq!(faults(|_| column("root").child(page().height(120.0))), []);
    let most = |node: &mut zelazo_ir::Node| {
        node.layout.max_size = Size {
            width: Dimension::Auto,
            height: Dimension::Px(120.0),
        };
    };
    let limited = move |_: &ViewCx| {
        column("root").child(page().map_node(|mut node| {
            most(&mut node);
            node
        }))
    };
    assert_eq!(faults(limited), []);
    let fits = |_: &ViewCx| {
        column("root").child(
            column("page")
                .map_node(|mut node| {
                    node.layout.basis = Dimension::Px(120.0);
                    node
                })
                .child(list(4)),
        )
    };
    assert_eq!(faults(fits), []);
}

#[test]
fn the_panel_of_tabs_that_take_the_rest_has_it_all_and_scrolls_in_it() {
    let view = |cx: &ViewCx| {
        column("root").child(
            tabs(cx, "tabs", ["One", "Two"], 0)
                .on_select(list(40), |_| ())
                .takes_rest(),
        )
    };
    let mut ui = Harness::new(Screen(view)).size(300, 400);
    let tree = ui.tree().expect("a tree");
    let panel = tree
        .nodes
        .iter()
        .find(|node| node.key.as_str() == "tabs-panel")
        .expect("the panel")
        .rect;
    assert_eq!(panel.y + panel.height, 400.0, "{panel:?}");
    assert_eq!(ui.design_lints(&DesignRules::desktop()).expect("the lints"), []);
}

#[test]
fn many_texts_cut_with_the_box_around_them_are_one_finding_about_the_box() {
    let rows = |height: f32| {
        move |_: &ViewCx| {
            column("root").child(
                column("card")
                    .height(height)
                    .map_node(|mut node| {
                        node.layout.shrink = 0.0;
                        node
                    })
                    .with_children(["name", "size", "date", "owner"].map(|key| {
                        Element::text(key, key).map_node(move |mut node| {
                            node.layout.shrink = 0.0;
                            node.layout.size.height = Dimension::Px(height / 4.0);
                            node
                        })
                    })),
            )
        }
    };
    let found = faults(rows(4000.0));
    let [
        DesignLint::CutBox {
            key,
            lost,
            by: None,
            cut,
            first,
        },
    ] = found.as_slice()
    else {
        panic!("{found:?}");
    };
    assert_eq!((key.as_str(), *lost, *cut, first.as_str()), ("card", 3600.0, 3, "size"));
    assert_eq!(faults(rows(200.0)), []);
}

/// A title scrolled sideways to its first two units, with a focus ring over them: nobody reads it, so the ring is no
/// ground of its letters.
#[test]
fn a_sliver_of_a_text_at_the_edge_has_no_contrast_to_judge() {
    let at = |x: f32, width: f32| {
        move |mut node: zelazo_ir::Node| {
            node.layout.position = zelazo_ir::Position::Absolute;
            node.layout.inset.left = Some(x);
            node.layout.inset.top = Some(0.0);
            node.layout.size.width = Dimension::Px(width);
            node.layout.overflow_x = Overflow::Clip;
            node
        }
    };
    let faint = |seen: f32| {
        move |_: &ViewCx| {
            let title = Element::text("title", "Title of a column").map_node(at(0.0, 120.0));
            let ring = Element::container("ring")
                .height(20.0)
                .map_node(at(0.0, seen))
                .style(zelazo_ir::Style {
                    fill: Some("color.on_surface".into()),
                    ..zelazo_ir::Style::default()
                });
            Element::container("root").child(
                Element::container("header")
                    .height(20.0)
                    .map_node(at(10.0, seen))
                    .with_children([ring, title]),
            )
        }
    };
    let faint_titles = |lints: Vec<DesignLint>| {
        lints
            .iter()
            .filter(|lint| matches!(lint, DesignLint::LowContrast { key, .. } if key == "title"))
            .count()
    };
    assert_eq!(faint_titles(faults(faint(120.0))), 1);
    assert_eq!(faint_titles(faults(faint(2.0))), 0);
}
