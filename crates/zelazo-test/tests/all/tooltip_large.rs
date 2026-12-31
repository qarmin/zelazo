//! On an element that is wide or high the tooltip stands by the pointer, not at the edge of the element.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, Justify, LayoutStyle, Overflow, Size, WritingDirection};
use zelazo_layout::Rect;
use zelazo_test::Harness;
use zelazo_widgets::{column, with_tooltip};

const WINDOW: (u32, u32) = (600, 380);

struct Page {
    direction: WritingDirection,
}

fn sized(key: &str, width: f32, height: f32) -> Element<()> {
    Element::container(key).on_press(()).named(key).layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    })
}

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        cx.directed(self.direction, |cx| {
            column(
                cx,
                "page",
                Space::Sm,
                [
                    with_tooltip(cx, "small", sized("small", 100.0, 30.0), "Saves"),
                    with_tooltip(cx, "row", sized("row", 580.0, 30.0), "A row"),
                    with_tooltip(cx, "picture", sized("picture", 580.0, 280.0), "A picture"),
                ],
            )
        })
    }
}

fn page(direction: WritingDirection) -> Harness<Page> {
    Harness::new(Page { direction }).size(WINDOW.0, WINDOW.1)
}

/// The rectangles of the element and of its tooltip after the pointer rested `x`, `y` from its corner.
fn rested(h: &mut Harness<Page>, key: &str, x: f32, y: f32) -> (Rect, Rect) {
    let element = h.rect(key).expect("the element");
    h.hover((element.x + x, element.y + y)).expect("hovered");
    h.advance(500);
    let hint = h.rect(format!("{key}-tooltip").as_str()).expect("the tooltip");
    h.assert_clean();
    (element, hint)
}

#[test]
fn under_a_small_element_it_begins_where_the_element_does() {
    let (small, hint) = rested(&mut page(WritingDirection::Ltr), "small", 90.0, 10.0);
    assert_eq!((hint.x, hint.y), (small.x, small.bottom() + 4.0));
}

#[test]
fn under_a_wide_row_it_begins_near_the_pointer() {
    let (row, hint) = rested(&mut page(WritingDirection::Ltr), "row", 400.0, 10.0);
    assert_eq!((hint.x, hint.y), (row.x + 368.0, row.bottom() + 4.0));
}

#[test]
fn on_a_high_element_it_stands_below_the_pointer_or_above_it_near_the_bottom() {
    let (picture, hint) = rested(&mut page(WritingDirection::Ltr), "picture", 300.0, 60.0);
    assert_eq!((hint.x, hint.y), (picture.x + 268.0, picture.y + 84.0));
    let (picture, hint) = rested(&mut page(WritingDirection::Ltr), "picture", 10.0, 270.0);
    assert_eq!((hint.x, hint.bottom()), (picture.x, picture.y + 266.0));
}

#[test]
fn it_stays_where_it_came_while_the_pointer_goes_on() {
    let mut h = page(WritingDirection::Ltr);
    let (row, came) = rested(&mut h, "row", 400.0, 10.0);
    h.hover((row.x + 100.0, row.y + 10.0)).unwrap();
    assert_eq!(h.rect("row-tooltip").unwrap(), came);
}

#[test]
fn from_the_right_it_ends_where_a_small_element_does() {
    let (small, hint) = rested(&mut page(WritingDirection::Rtl), "small", 90.0, 10.0);
    assert_eq!((small.right(), hint.right()), (WINDOW.0 as f32, small.right()));
}

#[test]
fn from_the_right_it_ends_near_the_pointer() {
    let mut h = page(WritingDirection::Rtl);
    let (row, hint) = rested(&mut h, "row", 200.0, 10.0);
    assert_eq!(hint.right(), row.x + 232.0);
}

#[test]
fn for_the_keyboard_it_stands_at_the_element() {
    let mut h = page(WritingDirection::Ltr);
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    let (row, hint) = (h.rect("row").unwrap(), h.rect("row-tooltip").unwrap());
    assert_eq!((hint.x, hint.y), (row.x, row.bottom() + 4.0));
}

/// A button at the right end of a row in a narrow list that scrolls up and down only.
struct Narrow;

impl App for Narrow {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let act = with_tooltip(cx, "act", sized("act", 40.0, 30.0), "What pressing this would do");
        let row = Element::container("row").layout(LayoutStyle {
            justify: Justify::End,
            ..LayoutStyle::default()
        });
        let list = Element::container("list").layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(120.0),
                height: Dimension::Px(200.0),
            },
            direction: FlexDirection::Column,
            overflow_y: Overflow::Scroll,
            ..LayoutStyle::default()
        });
        Element::container("root").child(list.child(row.child(act)))
    }
}

#[test]
fn reaching_out_of_a_list_that_scrolls_the_other_way_it_is_no_overflow() {
    let mut h = Harness::new(Narrow).size(WINDOW.0, WINDOW.1);
    let act = h.rect("act").expect("the button");
    h.hover((act.x + 5.0, act.y + 5.0)).expect("hovered");
    h.advance(500);
    let (list, hint) = (
        h.rect("list").expect("the list"),
        h.rect("act-tooltip").expect("the tooltip"),
    );
    assert!(hint.right() > list.right() + 10.0, "{hint:?} in {list:?}");
    h.assert_clean();
}
