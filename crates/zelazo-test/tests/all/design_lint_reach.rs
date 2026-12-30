//! Controls, dialogs and lists a user cannot reach: out of the window, without a size, under something else.

use zelazo_app::Element;
use zelazo_ir::{Dimension, FlexDirection, Layer, LayoutStyle, Overflow, Role, Size, Style, TextOverflow};
use zelazo_test::{DesignLint, DesignRules, Harness};

use super::design_lint_sight::{Screen, button, clipping, faults, groups_of, line, lints_of, placed, px};

#[test]
fn a_control_outside_the_window_is_out_of_reach_unless_something_scrolls_to_it() {
    let found = lints_of(|| {
        Element::container("root").with_children([
            button("gone", placed(20.0, 260.0, px(80.0, 30.0))),
            button("half", placed(280.0, 20.0, px(80.0, 30.0))),
            button("whole", placed(20.0, 20.0, px(80.0, 30.0))),
        ])
    });
    let told: Vec<_> = found
        .iter()
        .map(|lint| match lint {
            DesignLint::OutOfReach { key, seen, by } => (key.as_str(), (seen * 100.0).round() as i32, by.as_deref()),
            other => panic!("{other}"),
        })
        .collect();
    assert_eq!(told, [("gone", 0, None), ("half", 25, None)]);
    assert_eq!(
        lints_of(|| {
            Element::container("root").child(
                Element::container("page")
                    .layout(LayoutStyle {
                        direction: FlexDirection::Column,
                        overflow_y: Overflow::Scroll,
                        ..px(300.0, 200.0)
                    })
                    .with_children((0..20).map(|row| button(format!("row-{row}"), px(80.0, 30.0)))),
            )
        }),
        []
    );
}

#[test]
fn what_is_in_a_folded_section_is_hidden_on_purpose() {
    assert_eq!(
        lints_of(|| {
            Element::container("root").child(
                Element::container("section")
                    .layout(clipping(px(200.0, 0.0)))
                    .child(button("inside", px(80.0, 30.0)))
                    .child(line("text", "Inside", TextOverflow::Visible)),
            )
        }),
        []
    );
}

#[test]
fn a_control_without_a_size_or_under_another_is_reported() {
    let found = lints_of(|| {
        Element::container("root").with_children([
            button("empty", px(0.0, 30.0)),
            button("under", placed(20.0, 50.0, px(80.0, 30.0))),
            button("over", placed(10.0, 40.0, px(120.0, 60.0))),
        ])
    });
    assert!(
        matches!(
            found.as_slice(),
            [DesignLint::NoSize { key: empty, .. }, DesignLint::CoveredControl { key, by }]
                if empty == "empty" && key == "under" && by == "over"
        ),
        "{found:?}"
    );
}

#[test]
fn what_a_dialog_covers_is_not_reported_and_a_dialog_larger_than_the_window_is() {
    let dialog = |height: f32| {
        Element::container("root").with_children([
            button("page", placed(20.0, 20.0, px(80.0, 30.0))),
            Element::container("dialog")
                .layer(Layer::Modal)
                .style(Style {
                    fill: Some("#103050".into()),
                    ..Style::default()
                })
                .layout(placed(0.0, 0.0, px(300.0, height)))
                .child(button("ok", px(80.0, 30.0))),
        ])
    };
    let fits = faults(move || dialog(200.0));
    assert_eq!(fits, []);
    let tall = faults(move || dialog(320.0));
    assert!(
        matches!(tall.as_slice(), [DesignLint::LargerThanWindow { key, .. }] if key == "dialog"),
        "{tall:?}"
    );
}

#[test]
fn a_dialog_that_asks_over_another_dialog_does_not_cover_controls_by_mistake() {
    let sheet = |key: &'static str, control: Element<()>| {
        Element::container(key)
            .layer(Layer::Modal)
            .style(Style {
                fill: Some("#00000080".into()),
                ..Style::default()
            })
            .layout(placed(0.0, 0.0, px(300.0, 200.0)))
            .on_press(())
            .role(Role::Dialog)
            .named(key)
            .child(control)
    };
    let found = faults(move || {
        Element::container("root").with_children([
            sheet("form", button("send", placed(20.0, 20.0, px(80.0, 30.0)))),
            sheet("question", button("yes", placed(120.0, 100.0, px(80.0, 30.0)))),
        ])
    });
    assert_eq!(found, []);
}

#[test]
fn a_page_under_an_opaque_sheet_is_work_for_nothing_and_under_a_dimmed_backdrop_it_is_seen() {
    let covered = |fill: &'static str| {
        let page = (0..10).map(|n| button(format!("button-{n}"), placed(10.0, n as f32 * 12.0, px(80.0, 10.0))));
        let sheet = Element::container("sheet")
            .layer(Layer::Modal)
            .style(Style {
                fill: Some(fill.into()),
                ..Style::default()
            })
            .layout(placed(0.0, 0.0, px(300.0, 200.0)));
        Element::container("root").with_children(page.chain([sheet]))
    };
    let solid = faults(move || covered("#103050"));
    assert!(
        matches!(solid.as_slice(), [DesignLint::HiddenWork { cover, .. }] if cover == "sheet"),
        "{solid:?}"
    );
    assert_eq!(faults(move || covered("#10305080")), []);
}

#[test]
fn a_page_whose_key_begins_the_key_of_the_sheet_is_not_taken_for_what_holds_it() {
    let view = || {
        let button = |n: usize| button(format!("button-{n}"), placed(10.0, n as f32 * 12.0, px(80.0, 10.0)));
        let page = Element::container("page").with_children((0..10).map(button));
        let sheet = Element::container("page-sheet")
            .layer(Layer::Modal)
            .style(Style {
                fill: Some("#103050".into()),
                ..Style::default()
            })
            .layout(placed(0.0, 0.0, px(300.0, 200.0)));
        Element::container("root").with_children([page, sheet])
    };
    let found = faults(view);
    assert!(
        matches!(found.as_slice(), [DesignLint::HiddenWork { first, .. }] if first == "page"),
        "{found:?}"
    );
}

fn rows(count: usize) -> impl Iterator<Item = Element<()>> {
    (0..count).map(|row| button(format!("row-{row}"), px(80.0, 30.0)))
}

#[test]
fn a_list_that_should_scroll_but_has_no_limit_is_reported_once_and_not_row_by_row() {
    let list = |height: Dimension| {
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .child(
                Element::container("list")
                    .layout(LayoutStyle {
                        direction: FlexDirection::Column,
                        overflow_y: Overflow::Scroll,
                        shrink: 0.0,
                        size: Size {
                            width: Dimension::Px(200.0),
                            height,
                        },
                        ..LayoutStyle::default()
                    })
                    .with_children(rows(20)),
            )
    };
    let found = faults(move || list(Dimension::Auto));
    assert!(
        matches!(found.as_slice(), [DesignLint::UnboundedScroll { key, length, lost, .. }] if key == "list" && (*length - *lost - 200.0).abs() < 1.0),
        "{found:?}"
    );
    let bounded = faults(move || list(Dimension::Px(150.0)));
    assert_eq!(bounded, []);
}

#[test]
fn a_long_list_built_whole_and_a_scroll_in_a_scroll_are_reported() {
    let scrolls = |width: f32, height: f32| LayoutStyle {
        direction: FlexDirection::Column,
        overflow_y: Overflow::Scroll,
        ..px(width, height)
    };
    let long = move || {
        Element::container("root").child(
            Element::container("list")
                .layout(scrolls(200.0, 150.0))
                .with_children(rows(400)),
        )
    };
    let found = faults(long);
    assert!(
        matches!(found.as_slice(), [DesignLint::UnseenChildren { key, children: 400, in_sight: 5 }] if key == "list"),
        "{found:?}"
    );
    let nested = move || {
        Element::container("root").child(
            Element::container("page").layout(scrolls(250.0, 150.0)).with_children([
                Element::container("list")
                    .layout(scrolls(200.0, 100.0))
                    .with_children(rows(6)),
                Element::container("rest").layout(px(100.0, 200.0)),
            ]),
        )
    };
    let rules = DesignRules::desktop();
    let mut h = Harness::new(Screen(nested)).size(300, 200);
    assert_eq!(h.design_lints(&rules).unwrap(), []);
    let found = h.design_lints(&rules.with_advice()).unwrap();
    assert!(
        matches!(found.as_slice(), [DesignLint::NestedScroll { key, inside }] if key == "list" && inside == "page"),
        "{found:?}"
    );
}

#[test]
fn the_same_fault_of_every_row_is_one_group_that_names_the_others() {
    let groups = groups_of(|| {
        Element::container("root").with_children((0..4).map(|row| {
            button(
                format!("row-{row}-delete"),
                placed(400.0, 40.0 * row as f32, px(30.0, 30.0)),
            )
        }))
    });
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].also, ["row-1-delete", "row-2-delete", "row-3-delete"]);
    assert_eq!(
        groups[0].to_string(),
        "the control row-0-delete cannot be brought into sight, the window cuts it off (and 3 more like it, up to row-3-delete); \
         let the box that cuts it scroll (`Overflow::Scroll`), let its row wrap, or leave it out of the view"
    );
}

#[test]
fn the_same_fault_of_rows_keyed_by_what_is_in_them_is_one_group_for_each_place_in_the_row() {
    let groups = groups_of(|| {
        let rows = ["anna", "berta", "celina"].iter().enumerate().map(|(index, name)| {
            Element::new(format!("person-{name}"), Role::ListItem)
                .named(*name)
                .layout(placed(0.0, 40.0 * index as f32, px(300.0, 30.0)))
                .with_children([
                    button(format!("{name}-edit"), placed(400.0, 0.0, px(30.0, 30.0))),
                    button(format!("{name}-delete"), placed(440.0, 0.0, px(30.0, 30.0))),
                ])
        });
        let list = Element::new("people", Role::List).named("People");
        list.layout(placed(0.0, 0.0, px(300.0, 200.0))).with_children(rows)
    });
    let told: Vec<(&str, &[String])> = groups
        .iter()
        .map(|group| (group.lint.key(), group.also.as_slice()))
        .collect();
    let others = |what: &str| [format!("berta-{what}"), format!("celina-{what}")];
    assert_eq!(
        told,
        [
            ("anna-edit", others("edit").as_slice()),
            ("anna-delete", others("delete").as_slice())
        ]
    );
}

#[test]
fn a_window_the_user_drags_about_may_cover_and_leave_what_it_likes() {
    let found = lints_of(|| {
        let floating = |key: &'static str, x: f32| {
            Element::container(key)
                .layout(placed(x, 20.0, px(160.0, 100.0)))
                .with_children([
                    Element::container(format!("{key}-title"))
                        .layout(px(160.0, 20.0))
                        .on_drag(|_| ())
                        .keeps_focus(),
                    button(format!("{key}-close"), placed(100.0, 30.0, px(50.0, 30.0))),
                ])
        };
        Element::container("root").with_children([
            floating("one", 20.0),
            floating("two", 20.0),
            floating("three", 280.0),
        ])
    });
    assert_eq!(found, []);
}

#[test]
fn what_a_list_without_a_limit_pushes_out_is_counted_with_it_and_the_boxes_to_mend_are_named() {
    let page = |min_height: Dimension| {
        let grows = LayoutStyle {
            direction: FlexDirection::Column,
            grow: 1.0,
            basis: Dimension::Px(0.0),
            min_size: Size {
                width: Dimension::Auto,
                height: min_height,
            },
            ..LayoutStyle::default()
        };
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .child(
                Element::container("page").layout(grows.clone()).with_children([
                    Element::container("middle").layout(grows).child(
                        Element::container("list")
                            .layout(LayoutStyle {
                                direction: FlexDirection::Column,
                                overflow_y: Overflow::Scroll,
                                shrink: 0.0,
                                size: Size {
                                    width: Dimension::Auto,
                                    height: if min_height == Dimension::Auto {
                                        Dimension::Auto
                                    } else {
                                        Dimension::Percent(100.0)
                                    },
                                },
                                ..LayoutStyle::default()
                            })
                            .with_children(rows(20)),
                    ),
                    button("send", px(80.0, 30.0)),
                    Element::text("status", "Connected"),
                ]),
            )
    };
    let found = faults(move || page(Dimension::Auto));
    let [
        DesignLint::UnboundedScroll {
            key, grown, pushed_out, ..
        },
    ] = found.as_slice()
    else {
        panic!("{found:?}");
    };
    assert_eq!((key.as_str(), *pushed_out), ("list", 2), "{found:?}");
    assert_eq!(grown, &["page", "middle"]);
    assert_eq!(faults(move || page(Dimension::Px(0.0))), []);
}
