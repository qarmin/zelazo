//! The checks of a screen for what a user cannot read: each fault is found with its numbers, and the same
//! screen put right stays silent.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Position, Role, Size, Style, TextOverflow};
use zelazo_test::{DesignLint, DesignRules, Harness, LintGroup, LintLevel};

type View = fn() -> Element<()>;

pub(super) struct Screen<F>(pub(super) F);

impl<F: Fn() -> Element<()> + 'static> App for Screen<F> {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        (self.0)()
    }
}

const WINDOW: (u32, u32) = (300, 200);

pub(super) fn faults(view: impl Fn() -> Element<()> + 'static) -> Vec<DesignLint> {
    Harness::new(Screen(view))
        .size(WINDOW.0, WINDOW.1)
        .design_lints(&DesignRules::desktop())
        .expect("the lints")
}

pub(super) fn lints_of(view: View) -> Vec<DesignLint> {
    Harness::new(Screen(view))
        .size(WINDOW.0, WINDOW.1)
        .design_lints(&DesignRules::desktop().with_advice())
        .expect("the lints")
}

pub(super) fn groups_of(view: View) -> Vec<LintGroup> {
    Harness::new(Screen(view))
        .size(WINDOW.0, WINDOW.1)
        .grouped_design_lints(&DesignRules::desktop())
        .expect("the lints")
}

fn at_scale(view: View, scale: f32) -> Vec<DesignLint> {
    Harness::new(Screen(view))
        .size((WINDOW.0 as f32 * scale) as u32, (WINDOW.1 as f32 * scale) as u32)
        .scale(scale)
        .design_lints(&DesignRules::desktop().with_advice())
        .expect("the lints")
}

pub(super) fn px(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

pub(super) fn placed(x: f32, y: f32, layout: LayoutStyle) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(x),
            top: Some(y),
            right: None,
            bottom: None,
        },
        ..layout
    }
}

pub(super) fn button(key: impl Into<String>, layout: LayoutStyle) -> Element<()> {
    Element::new(key.into(), Role::Button)
        .named("Press")
        .on_press(())
        .layout(layout)
}

pub(super) fn line(key: &'static str, text: &'static str, overflow: TextOverflow) -> Element<()> {
    Element::text(key, text).style(Style::default().text_overflow(overflow))
}

pub(super) fn clipping(layout: LayoutStyle) -> LayoutStyle {
    LayoutStyle {
        overflow_x: Overflow::Clip,
        overflow_y: Overflow::Clip,
        ..layout
    }
}

const LONG: &str = "A sentence that is far longer than the box it was given";

#[test]
fn a_text_cut_by_its_own_box_or_one_above_it_is_reported_with_what_cuts_it() {
    let own =
        lints_of(|| Element::container("root").child(line("name", LONG, TextOverflow::Clip).layout(px(80.0, 20.0))));
    let [
        DesignLint::CutText {
            key, across, down, by, ..
        },
    ] = own.as_slice()
    else {
        panic!("{own:?}")
    };
    assert_eq!((key.as_str(), by.as_deref()), ("name", Some("name")));
    assert!(*across > 100.0 && *down < 1.0, "{own:?}");

    let above: View = || {
        Element::container("root").child(Element::container("card").layout(clipping(px(80.0, 40.0))).child(line(
            "name",
            LONG,
            TextOverflow::Visible,
        )))
    };
    let found = lints_of(above);
    assert!(
        matches!(found.as_slice(), [DesignLint::CutText { by: Some(by), .. }] if by == "card"),
        "{found:?}"
    );
    let doubled = at_scale(above, 2.0);
    let (DesignLint::CutText { across: once, .. }, DesignLint::CutText { across: twice, .. }) =
        (&found[0], &doubled[0])
    else {
        panic!("{doubled:?}")
    };
    assert!(
        (once - twice).abs() < 4.0,
        "in units of layout at every scale: {once} {twice}"
    );
}

#[test]
fn a_line_cut_through_its_letters_is_reported_and_one_with_room_or_that_scrolls_is_not() {
    let squeezed = lints_of(|| {
        Element::container("root").child(
            Element::container("row")
                .layout(clipping(px(200.0, 8.0)))
                .child(line("name", "Eggplant", TextOverflow::Clip).layout(px(200.0, 20.0))),
        )
    });
    assert!(
        matches!(squeezed.as_slice(), [DesignLint::CutText { down, across, .. }] if *down > 3.0 && *across < 1.0),
        "{squeezed:?}"
    );
    assert_eq!(
        lints_of(|| {
            Element::container("root").child(Element::container("row").layout(clipping(px(200.0, 24.0))).child(line(
                "name",
                "Eggplant",
                TextOverflow::Clip,
            )))
        }),
        []
    );
    assert_eq!(
        lints_of(|| {
            let scrolls = LayoutStyle {
                overflow_x: Overflow::Scroll,
                ..px(80.0, 40.0)
            };
            Element::container("root").child(Element::container("card").layout(scrolls).child(line(
                "name",
                LONG,
                TextOverflow::Visible,
            )))
        }),
        []
    );
}

#[test]
fn an_ellipsis_is_advice_until_nothing_is_left_and_a_tooltip_answers_it() {
    let squeezed = lints_of(|| {
        Element::container("root").child(line("name", LONG, TextOverflow::Ellipsis).layout(px(80.0, 20.0)))
    });
    let [lint @ DesignLint::ShortenedText { shown, whole, .. }] = squeezed.as_slice() else {
        panic!("{squeezed:?}")
    };
    assert!(*shown > 3 && *shown < 20 && *whole == LONG.len(), "{lint}");
    assert_eq!(lint.level(), LintLevel::Advice);
    let nothing = lints_of(|| {
        Element::container("root").child(line("name", LONG, TextOverflow::Ellipsis).layout(px(10.0, 20.0)))
    });
    assert_eq!(
        nothing.iter().map(DesignLint::level).collect::<Vec<_>>(),
        [LintLevel::Fault],
        "{nothing:?}"
    );
    assert_eq!(
        lints_of(|| {
            Element::container("root").child(
                line("name", LONG, TextOverflow::Ellipsis)
                    .layout(px(80.0, 20.0))
                    .map_node(|node| node.described(LONG)),
            )
        }),
        []
    );
}

#[test]
fn texts_over_each_other_are_reported_and_a_filled_badge_only_for_what_it_covers() {
    let found = lints_of(|| {
        Element::container("root").with_children([
            line("under", "Total amount", TextOverflow::Visible).layout(placed(10.0, 10.0, px(120.0, 20.0))),
            line("over", "12 345", TextOverflow::Visible).layout(placed(40.0, 12.0, px(120.0, 20.0))),
        ])
    });
    assert!(
        matches!(found.as_slice(), [DesignLint::OverlappingText { key, under, .. }] if key == "over" && under == "under"),
        "{found:?}"
    );
    let badge_at = |x: f32| {
        faults(move || {
            Element::container("root").with_children([
                line("under", "Total amount", TextOverflow::Visible).layout(placed(10.0, 10.0, px(120.0, 20.0))),
                Element::container("badge")
                    .style(Style {
                        fill: Some("#103050".into()),
                        ..Style::default()
                    })
                    .layout(placed(x, 8.0, px(80.0, 26.0)))
                    .child(line("over", "12 345", TextOverflow::Visible)),
            ])
        })
    };
    let covers = badge_at(40.0);
    assert!(
        matches!(covers.as_slice(), [DesignLint::CoveredText { key, by, .. }] if key == "under" && by == "badge"),
        "{covers:?}"
    );
    assert_eq!(badge_at(110.0), []);
}

#[test]
fn a_column_so_narrow_that_words_break_is_reported_and_a_long_address_is_not() {
    let column = |width: f32, text: &'static str| {
        move || {
            Element::container("root").child(
                Element::container("column").layout(px(width, 180.0)).child(
                    Element::text("said", text)
                        .layout(LayoutStyle {
                            min_size: Size {
                                width: Dimension::Px(0.0),
                                height: Dimension::Auto,
                            },
                            ..LayoutStyle::default()
                        })
                        .style(Style::default().text_overflow(TextOverflow::BreakWords)),
                ),
            )
        }
    };
    let found = faults(column(40.0, "Yes, elsewhere"));
    assert!(
        matches!(found.as_slice(), [DesignLint::BrokenWord { key, word, room }] if key == "said" && word == "elsewhere" && *room <= 40.0),
        "{found:?}"
    );
    assert_eq!(faults(column(90.0, "Yes, elsewhere")), []);
    assert_eq!(
        faults(column(90.0, "https://example.org/averylongaddress/withoutaspace")),
        []
    );
}

#[test]
fn a_text_wholly_out_of_sight_is_reported_like_one_cut_through() {
    let found = faults(|| {
        Element::container("root").child(
            Element::container("card")
                .layout(clipping(LayoutStyle {
                    direction: FlexDirection::Column,
                    ..px(200.0, 100.0)
                }))
                .with_children([
                    button(
                        "top",
                        LayoutStyle {
                            shrink: 0.0,
                            ..px(80.0, 120.0)
                        },
                    ),
                    Element::text("status", "Connected"),
                ]),
        )
    });
    assert!(
        found
            .iter()
            .any(|lint| matches!(lint, DesignLint::CutText { key, .. } if key == "status")),
        "{found:?}"
    );
}
