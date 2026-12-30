//! Texts under something opaque that is drawn after them, and what is laid over another on purpose.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{
    Dimension, Edges, FlexDirection, Layer, LayoutStyle, Overflow, Position, Size, Style, TextOverflow, Token,
    tokens::color,
};
use zelazo_test::{DesignLint, DesignRules, Harness, LintLevel};

struct Screen(fn() -> Element<()>);

impl App for Screen {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        (self.0)()
    }
}

fn harness(view: fn() -> Element<()>) -> Harness<Screen> {
    Harness::new(Screen(view)).size(300, 200)
}

fn covered(ui: &mut Harness<Screen>) -> Vec<DesignLint> {
    let mut found = ui
        .design_lints(&DesignRules::desktop().with_advice())
        .expect("the lints");
    found.retain(|lint| matches!(lint, DesignLint::CoveredText { .. }));
    found
}

fn placed(key: &'static str, (x, y): (f32, f32), (width, height): (f32, f32)) -> Element<()> {
    Element::container(key).layout(at(x, y, width, height))
}

fn at(x: f32, y: f32, width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(x),
            top: Some(y),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    }
}

fn opaque(element: Element<()>) -> Element<()> {
    element.style(Style {
        fill: Some(Token::new(color::SURFACE)),
        ..Style::default()
    })
}

const ROWS: usize = 20;
const ROW: f32 = 24.0;
const BAR: f32 = 40.0;

/// A list as high as the window with a bar over its end.
fn list_under_a_bar(room: f32) -> Element<()> {
    let list = placed("list", (0.0, 0.0), (300.0, 200.0)).map_node(|mut node| {
        node.layout.direction = FlexDirection::Column;
        node.layout.overflow_y = Overflow::Scroll;
        node.layout.padding.bottom = room;
        node
    });
    let rows = (0..ROWS).map(|row| {
        Element::text(format!("row-{row}"), format!("Row {row}")).layout(LayoutStyle {
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(ROW),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
    });
    Element::container("root").fill().with_children([
        list.with_children(rows),
        opaque(placed("bar", (0.0, 200.0 - BAR), (300.0, BAR))),
    ])
}

fn total_beside(x: f32) -> Element<()> {
    Element::container("root").fill().with_children([
        placed("line", (10.0, 10.0), (200.0, 30.0)).child(Element::text("total", "Total: 1234.56")),
        opaque(placed("note", (x, 5.0), (120.0, 40.0))),
    ])
}

#[test]
fn a_text_partly_under_a_box_drawn_after_it_is_a_fault() {
    let found = covered(&mut harness(|| total_beside(60.0)));
    let [
        lint @ DesignLint::CoveredText {
            key, by, hidden, whole, ..
        },
    ] = found.as_slice()
    else {
        panic!("{found:?}");
    };
    assert_eq!((key.as_str(), by.as_str(), *whole), ("total", "note", false));
    assert!((0.2..0.8).contains(hidden), "{hidden}");
    assert_eq!(lint.level(), LintLevel::Fault);
    assert!(lint.to_string().contains("is hidden under note"), "{lint}");
    assert_eq!(covered(&mut harness(|| total_beside(160.0))), []);
}

#[test]
fn a_text_wholly_under_a_box_is_advice_since_pages_are_laid_over_each_other() {
    let found = covered(&mut harness(|| total_beside(0.0)));
    let [lint] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(lint.level(), LintLevel::Advice, "{lint}");
}

#[test]
fn the_last_rows_of_a_list_that_stay_under_a_bar_are_a_fault_wherever_it_is_scrolled() {
    let mut ui = harness(|| list_under_a_bar(0.0));
    for offset in [0.0, 100.0, 1000.0] {
        ui.scroll_at(150.0, 50.0, 0.0, offset).expect("a wheel step");
        let found = covered(&mut ui);
        let [lint @ DesignLint::CoveredText { by, scrolls, more, .. }] = found.as_slice() else {
            panic!("at {offset}: {found:?}");
        };
        assert_eq!(
            (by.as_str(), scrolls.as_deref(), *more),
            ("bar", Some("list"), 1),
            "at {offset}"
        );
        assert_eq!(lint.level(), LintLevel::Fault);
    }
}

#[test]
fn a_list_with_room_for_the_bar_at_its_end_is_right() {
    let mut ui = harness(|| list_under_a_bar(BAR));
    assert_eq!(covered(&mut ui), []);
    ui.scroll_at(150.0, 50.0, 0.0, 1000.0).expect("a wheel step");
    assert_eq!(covered(&mut ui), []);
}

#[test]
fn a_popup_over_a_text_is_no_fault() {
    let view = || {
        Element::container("root").fill().with_children([
            placed("line", (10.0, 10.0), (200.0, 30.0)).child(Element::text("total", "Total: 1234.56")),
            opaque(placed("menu", (60.0, 5.0), (120.0, 40.0))).layer(Layer::Popup),
        ])
    };
    assert_eq!(covered(&mut harness(view)), []);
}

#[test]
fn a_dialog_over_a_dialog_and_what_a_text_cuts_itself_are_no_faults() {
    let dialogs = || {
        let dialog = |key, x| opaque(placed(key, (x, 5.0), (120.0, 60.0))).layer(Layer::Modal);
        Element::container("root").fill().with_children([
            dialog("draft", 10.0).child(Element::text("body", "Half a thought")),
            dialog("discard", 40.0).child(Element::text("question", "Discard it?")),
        ])
    };
    assert_eq!(covered(&mut harness(dialogs)), []);
    let columns = || {
        Element::container("root").fill().with_children([
            Element::text("name", "A name longer than its column")
                .style(Style::default().text_overflow(TextOverflow::Clip))
                .layout(at(0.0, 0.0, 80.0, 20.0)),
            opaque(placed("size", (80.0, 0.0), (80.0, 20.0))),
        ])
    };
    assert_eq!(covered(&mut harness(columns)), []);
}

/// A row wider than its box, with a column that the view keeps at the left edge while the rest scrolls.
#[derive(Default)]
struct Pinned {
    x: f64,
}

impl App for Pinned {
    type Msg = f64;

    fn update(&mut self, x: f64) -> Task<f64> {
        self.x = x;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<f64> {
        let cell = |key: &str, x: f32, text: &str| {
            Element::container(key)
                .layout(at(x, 0.0, 120.0, 24.0))
                .child(Element::text(format!("{key}-text"), text))
        };
        let gutter = cell("gutter", self.x as f32, "17").style(Style {
            fill: Some(Token::new(color::SURFACE)),
            ..Style::default()
        });
        let row = Element::container("row")
            .layout(LayoutStyle {
                shrink: 0.0,
                ..at(0.0, 0.0, 600.0, 24.0)
            })
            .with_children([
                cell("name", 130.0, "A name of some length"),
                cell("size", 300.0, "120 KB"),
                gutter,
            ]);
        let table = LayoutStyle {
            overflow_x: Overflow::Scroll,
            ..at(0.0, 0.0, 300.0, 40.0)
        };
        Element::container("root")
            .fill()
            .child(Element::container("table").layout(table).on_scroll(|x, _| x).child(row))
    }
}

#[test]
fn a_column_kept_at_the_edge_while_the_rest_scrolls_covers_nothing_for_good() {
    let mut ui = Harness::new(Pinned::default()).size(300, 200);
    ui.scroll_at(150.0, 10.0, 70.0, 0.0).expect("a wheel step");
    ui.settle();
    let gutter = ui.tree().expect("a tree").node("gutter").expect("the gutter").rect;
    assert_eq!(gutter.x, 0.0);
    let found = ui
        .design_lints(&DesignRules::desktop().with_advice())
        .expect("the lints");
    assert!(
        !found.iter().any(|lint| matches!(lint, DesignLint::CoveredText { .. })),
        "{found:?}"
    );
}

#[test]
fn a_text_is_found_under_a_box_while_a_menu_from_an_earlier_part_of_the_page_is_open() {
    let found = covered(&mut harness(|| {
        let menu = opaque(placed("menu", (200.0, 100.0), (80.0, 60.0))).map_node(|mut node| {
            node.layer = Layer::Popup;
            node
        });
        Element::container("root").fill().with_children([
            menu,
            placed("line", (10.0, 10.0), (200.0, 30.0)).child(Element::text("total", "Total: 1234.56")),
            opaque(placed("note", (60.0, 5.0), (120.0, 40.0))),
        ])
    }));
    assert_eq!(found.len(), 1, "{found:?}");
}
