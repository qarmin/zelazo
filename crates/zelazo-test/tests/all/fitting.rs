//! Views that ask how large something would be: panes no smaller than what they show, and the form of a toolbar that fits.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, NodeKey, Overflow, Room, Size, WritingDirection};
use zelazo_test::Harness;
use zelazo_widgets::{
    ElementExt, Split, button, column, first_that_fits, label, row, split_view, text_area, text_input,
};

fn list<Msg>(rows: usize) -> Element<Msg> {
    Element::container("list")
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            overflow_y: Overflow::Scroll,
            ..LayoutStyle::default()
        })
        .with_children((0..rows).map(|row| label(&format!("row-{row}"), "Row")))
}

struct Panes {
    split: Split,
    size: f32,
    first: &'static str,
    list: bool,
}

impl Default for Panes {
    fn default() -> Self {
        Self {
            split: Split::Horizontal,
            size: 0.0,
            first: "Extraordinarily long",
            list: false,
        }
    }
}

impl App for Panes {
    type Msg = f32;

    fn update(&mut self, size: f32) -> Task<f32> {
        self.size = size;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<f32> {
        let second = if self.list {
            list(40)
        } else {
            column(cx, "more", Space::Md, [button(cx, "save", "Save everything").build()])
        };
        split_view(cx, "split", self.split, self.size, label("first", self.first), second)
            .limits(0.0, f32::MAX)
            .keep_contents()
            .on_resize(|size| size)
    }
}

fn panes(app: Panes, (width, height): (u32, u32)) -> Harness<Panes> {
    Harness::new(app).size(width, height)
}

#[test]
fn a_pane_is_as_wide_as_its_longest_word_and_the_other_as_its_button() {
    let mut h = panes(Panes::default(), (600, 200));
    let least = h.rect("split-first").unwrap().width;
    assert!(least > 60.0, "{least}");
    assert!(h.rect("first").unwrap().width <= least);
    h.assert_clean();

    let mut wide = panes(
        Panes {
            size: 5000.0,
            ..Panes::default()
        },
        (600, 200),
    );
    let button = wide.rect("save").unwrap();
    assert!((button.x + button.width - 600.0).abs() < 1.0, "{button:?}");
    assert!(button.width > 80.0, "{button:?}");
    wide.assert_clean();
}

#[test]
fn a_longer_word_or_a_dragged_divider_keeps_the_pane_whole() {
    let mut h = panes(Panes::default(), (600, 200));
    let least = h.rect("split-first").unwrap().width;
    let divider = h.rect("split-divider").unwrap();
    let (x, y) = (divider.x + 3.0, 100.0);
    let point = |x| zelazo_test::Selector::Point(x, y);
    h.drag(point(x), point(x + 60.0)).unwrap();
    assert!(h.rect("split-first").unwrap().width > least + 40.0);
    h.drag(point(x + 60.0), point(1.0)).unwrap();
    assert_eq!(h.rect("split-first").unwrap().width, least);
    h.assert_clean();
}

#[test]
fn one_above_the_other_a_pane_is_as_tall_as_its_wrapped_text_and_a_list_needs_none() {
    let long = "A sentence of quite a few words that has to wrap where the split is narrow";
    let app = |size| Panes {
        split: Split::Vertical,
        size,
        first: long,
        list: true,
    };
    let mut wide = panes(app(0.0), (700, 300));
    let mut narrow = panes(app(0.0), (150, 300));
    let one = wide.rect("split-first").unwrap().height;
    let several = narrow.rect("split-first").unwrap().height;
    assert!(one > 10.0 && several >= 3.0 * one, "{one} {several}");
    assert!(narrow.rect("first").unwrap().height <= several);
    let mut full = panes(app(5000.0), (700, 300));
    assert_eq!(full.rect("split-second").unwrap().height, 0.0);
    for h in [&mut wide, &mut narrow, &mut full] {
        h.assert_clean();
    }
}

#[test]
fn limits_that_are_no_numbers_and_a_tiny_window_do_no_harm() {
    struct Odd(f32, f32);
    impl App for Odd {
        type Msg = f32;

        fn update(&mut self, _: f32) -> Task<f32> {
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<f32> {
            split_view(cx, "s", Split::Horizontal, f32::NAN, label("a", "A"), label("b", "B"))
                .limits(self.0, self.1)
                .keep_contents()
                .on_resize(|size| size)
        }
    }
    for limits in [(f32::NAN, f32::NAN), (-5.0, f32::NEG_INFINITY), (f32::NAN, 50.0)] {
        let mut h = Harness::new(Odd(limits.0, limits.1)).size(20, 10);
        let _tree = h.tree();
    }
}

struct Toolbar;

const FORMS: [(&str, &str); 3] = [("full", "Save the document"), ("short", "Save"), ("least", "S")];

impl App for Toolbar {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        first_that_fits(
            cx,
            "bar",
            FORMS.into_iter().map(|(form, name)| {
                let buttons =
                    (0..3).map(|index| button(cx, NodeKey::formatted(format_args!("{form}-{index}")), name).build());
                row(cx, form, Space::Sm, buttons)
            }),
        )
    }
}

fn shown(h: &mut Harness<Toolbar>) -> Vec<&'static str> {
    let forms = FORMS.into_iter().map(|(form, _)| form);
    forms.filter(|form| h.rect(*form).is_ok()).collect()
}

#[test]
fn a_toolbar_takes_the_widest_form_that_fits_both_ways() {
    let mut h = Harness::new(Toolbar).size(900, 100);
    assert_eq!(shown(&mut h), ["full"]);
    let full = h.rect("full-2").unwrap();
    let needed = (full.x + full.width).ceil() as u32;
    h.resize(needed, 100);
    assert_eq!(shown(&mut h), ["full"], "exactly enough");
    h.resize(needed - 2, 100);
    assert_eq!(shown(&mut h), ["short"]);
    h.resize(60, 100);
    assert_eq!(shown(&mut h), ["least"], "the last one when none fits");
    h.resize(900, 100);
    assert_eq!(shown(&mut h), ["full"], "and back");
    h.assert_clean();
}

struct Asks;

impl App for Asks {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let list = list::<()>(100);
        let least = cx.measure(&list, Room::Width(200.0)).map_or(-1.0, |size| size.height);
        let whole = cx.measure(&list, Room::Unlimited).map_or(-1.0, |size| size.height);
        let layout = LayoutStyle {
            size: Size {
                width: Dimension::Px(least + 10.0),
                height: Dimension::Px(whole.min(500.0)),
            },
            ..LayoutStyle::default()
        };
        Element::container("answer").layout(layout)
    }
}

#[test]
fn a_view_measures_a_list_whole_or_as_it_scrolls() {
    let mut h = Harness::new(Asks).size(600, 600);
    let answer = h.rect("answer").unwrap();
    assert_eq!((answer.width, answer.height), (10.0, 500.0));
}

struct ToolPane;

impl App for ToolPane {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        split_view(
            cx,
            "split",
            Split::Horizontal,
            0.0,
            Toolbar.view(cx),
            label("rest", "Rest"),
        )
        .limits(0.0, f32::MAX)
        .keep_contents()
        .on_resize(|_| ())
    }
}

#[test]
fn a_pane_with_a_toolbar_gets_as_narrow_as_its_last_form() {
    let mut h = Harness::new(ToolPane).size(900, 100);
    h.tree().unwrap();
    let last = h.rect("least-2").unwrap();
    assert_eq!(h.rect("split-first").unwrap().width, last.x + last.width);
    h.assert_clean();
}

struct Note(&'static str);

impl App for Note {
    type Msg = String;

    fn update(&mut self, _: String) -> Task<String> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        let line = text_input(cx, "line", "Line", self.0).width_chars(8).build();
        let area = text_area(cx, "area", "Area", self.0).build();
        let fields = [line.on_input(|text| text), area.on_input(|text| text)];
        split_view(
            cx,
            "split",
            Split::Horizontal,
            0.0,
            column(cx, "fields", Space::Sm, fields),
            label("rest", "Rest"),
        )
        .limits(0.0, f32::MAX)
        .keep_contents()
        .on_resize(|_| String::new())
    }
}

#[test]
fn what_is_typed_into_a_field_does_not_move_the_divider() {
    let width = |text| {
        let mut h = Harness::new(Note(text)).size(900, 300);
        h.rect("split-first").unwrap().width
    };
    let empty = width("");
    assert!(empty > 40.0, "{empty}");
    assert_eq!(width("Donaudampfschifffahrtsgesellschaftskapitaensmuetze"), empty);
}

#[test]
fn from_the_right_a_toolbar_stands_at_the_right() {
    struct Mirrored;
    impl App for Mirrored {
        type Msg = ();

        fn update(&mut self, (): ()) -> Task<()> {
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<()> {
            cx.directed(WritingDirection::Rtl, |cx| Toolbar.view(cx))
        }
    }
    let mut h = Harness::new(Mirrored).size(900, 100);
    let first = h.rect("full-0").unwrap();
    assert_eq!(first.x + first.width, 900.0);
    h.assert_clean();
}
