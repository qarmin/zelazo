//! A right-to-left subtree: its rows start at the right and its text takes the direction.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Align, Dimension, FlexDirection, LayoutStyle, Room, Size, Token, WritingDirection};
use zelazo_scene::Op;
use zelazo_test::Harness;
use zelazo_text::TextEngine;
use zelazo_theme::Theme;
use zelazo_widgets::{column, row};

struct Badges;

impl App for Badges {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let badges = |cx: &ViewCx, key: &str| {
            row(
                cx,
                key,
                Space::Sm,
                [
                    Element::text(format!("{key}-name"), "Inbox"),
                    Element::text(format!("{key}-count"), "999+"),
                ],
            )
        };
        column(
            cx,
            "page",
            Space::Md,
            [
                badges(cx, "ltr"),
                cx.directed(WritingDirection::Rtl, |cx| badges(cx, "rtl")),
            ],
        )
    }
}

#[test]
fn a_right_to_left_subtree_starts_its_rows_at_the_right_and_sets_its_text_so() {
    let mut h = Harness::new(Badges).size(300, 200);
    assert!(h.rect("ltr-name").unwrap().x < h.rect("ltr-count").unwrap().x);
    assert!(
        h.rect("rtl-name").unwrap().x > h.rect("rtl-count").unwrap().x,
        "the first child at the right"
    );
    let (list, _) = h.display_list().unwrap();
    let direction = |key: &str| {
        list.commands.iter().find_map(|command| match &command.op {
            Op::Text { placement, .. } if command.key.as_str() == key => Some(placement.direction),
            _ => None,
        })
    };
    assert_eq!(direction("rtl-count"), Some(Some(WritingDirection::Rtl)));
    assert_eq!(direction("ltr-count"), Some(None));
    h.assert_clean();
}

const KERNED: &str = "Model P.";

/// A label in a right-to-left column beside a bar as long as the view measured the label.
struct Measured;

impl App for Measured {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        cx.directed(WritingDirection::Rtl, |cx| {
            let label = Element::text("label", KERNED);
            let width = cx.measure(&label, Room::Unlimited).map_or(0.0, |size| size.width);
            let bar = Element::container("bar").layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(width),
                    height: Dimension::Px(4.0),
                },
                ..LayoutStyle::default()
            });
            row(cx, "row", Space::Sm, [label, bar])
        })
    }
}

#[test]
fn a_label_is_as_wide_as_it_is_painted_from_the_right_and_as_a_view_measures_it() {
    let mut h = Harness::new(Measured).size(300, 200);
    let label = h.rect("label").unwrap();
    assert_eq!(h.rect("bar").unwrap().width, label.width);
    let body = Theme::dark().typography(&Token::from("type.body")).unwrap();
    let painted = TextEngine::new().shape_rtl(KERNED, &body, None).width;
    assert!(label.width >= painted, "{} for {painted}", label.width);
}

/// Boxes narrower than the column they are in, one of them asking for the end of it.
struct Boxes;

impl App for Boxes {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let narrow = |key: &str| {
            Element::container(key).layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(80.0),
                    height: Dimension::Px(20.0),
                },
                ..LayoutStyle::default()
            })
        };
        let list = Element::container("inner").layout(LayoutStyle {
            direction: FlexDirection::Column,
            ..LayoutStyle::default()
        });
        column(
            cx,
            "page",
            Space::Sm,
            [
                narrow("first"),
                narrow("last").align_self(Align::End),
                list.child(narrow("deep")),
            ],
        )
    }
}

#[test]
fn a_column_starts_what_is_narrower_than_it_where_the_text_begins() {
    let mut h = Harness::new(Boxes).size(300, 200);
    let lefts = |h: &mut Harness<Boxes>| ["first", "last", "deep"].map(|key| h.rect(key).unwrap().x);
    assert_eq!(lefts(&mut h), [0.0, 220.0, 0.0]);
    h.set_direction(WritingDirection::Rtl);
    assert_eq!(
        lefts(&mut h),
        [220.0, 0.0, 220.0],
        "in a column under the one that turned too"
    );
    h.set_direction(WritingDirection::Ltr);
    assert_eq!(lefts(&mut h), [0.0, 220.0, 0.0]);
    h.assert_clean();
}

/// A text that says nothing of its direction, or in an area that says it runs from the left.
struct Said(bool);

impl App for Said {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.0 = true;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let page = |_: &ViewCx| Element::container("page").child(Element::text("name", "Inbox"));
        if self.0 {
            cx.directed(WritingDirection::Ltr, page)
        } else {
            page(cx)
        }
    }
}

#[test]
fn an_area_that_says_it_runs_from_the_left_paints_what_it_did() {
    let mut h = Harness::new(Said(false)).size(300, 200);
    let before = h.png().unwrap();
    h.send(());
    assert_eq!(h.png().unwrap(), before);
    h.assert_clean();
}
