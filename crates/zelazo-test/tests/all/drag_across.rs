//! A finger that starts on a control dragged one way only and goes across it scrolls the page, as the finger meant.
use zelazo_app::{App, Element, Slide, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, PanAxis, PanValue, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{
    DrawerInput, DrawerSide, DrawerState, RangeInput, RangeState, TableColumn, TableInput, TableState, column, drawer,
    range_slider, slider, table,
};

#[derive(Clone, Debug)]
enum Msg {
    Level(f64),
    Height(f64),
    Price(RangeInput),
    Slid(Slide),
    Drawer(DrawerInput),
    Table(TableInput),
}

/// Controls in a page of 300 by 200 that scrolls up and down, and a drawer with a list of its own.
struct Page {
    level: f64,
    height: f64,
    price: RangeState,
    turned: f64,
    nav: DrawerState,
    table: TableState,
}

impl Page {
    fn new() -> Self {
        Self {
            level: 10.0,
            height: 50.0,
            price: RangeState::new(20.0, 80.0),
            turned: 5.0,
            nav: DrawerState::new(DrawerSide::Left, 200.0),
            table: TableState::new(["a", "b"].map(|key| TableColumn::new(key, key, 80.0)).into()),
        }
    }
}

fn scrolling(key: &str, content: Element<Msg>) -> Element<Msg> {
    Element::container(key)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(200.0),
            },
            overflow_y: Overflow::ScrollHidden,
            ..LayoutStyle::default()
        })
        .child(content)
}

fn filler(key: &str, height: f32) -> Element<Msg> {
    Element::container(key).layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(200.0),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    })
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Level(level) => self.level = level,
            Msg::Height(height) => self.height = height,
            Msg::Price(input) => drop(self.price.apply(input)),
            Msg::Slid(slide) => self.turned = slide.value,
            Msg::Drawer(input) => drop(self.nav.apply(input)),
            Msg::Table(input) => drop(self.table.apply(input)),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let turned = PanValue {
            value: self.turned,
            min: 0.0,
            max: 10.0,
            axis: PanAxis::Horizontal,
            unit: 20.0,
            whole: false,
            elastic: false,
            max_speed: None,
        };
        let controls = column(
            cx,
            "controls",
            Space::Sm,
            [
                filler("above", 20.0),
                slider("level", "Level", self.level, 0.0..=100.0).on_change(Msg::Level),
                range_slider(cx, "price", "Price", &self.price, 0.0..=100.0).build(Msg::Price),
                filler("turned", 20.0).on_slide(turned, Msg::Slid),
                slider("height", "Height", self.height, 0.0..=100.0)
                    .vertical(100.0)
                    .on_change(Msg::Height),
                table(cx, "table", "Table", &self.table.columns, 2, 120.0)
                    .order(&self.table.order)
                    .reorderable(true)
                    .build(|row, column| format!("{row}:{column}"), Msg::Table),
                filler("below", 400.0),
            ],
        );
        let list = scrolling("list", filler("rows", 600.0));
        scrolling("page", controls).with_children(drawer("nav", "Navigation", self.nav, Msg::Drawer).build(list))
    }
}

fn open(finger: bool) -> Harness<Page> {
    Harness::new(Page::new()).size(300, 200).drag_scrolls(finger)
}

fn offset(ui: &Harness<Page>, key: &str) -> f64 {
    ui.runtime().ui().scroll.get(&key.into()).map_or(0.0, |at| at.y)
}

/// Puts the finger down in the middle of `key` and moves it by `(dx, dy)` in five steps.
fn swipe(ui: &mut Harness<Page>, key: &str, dx: f32, dy: f32) {
    let from = ui.rect(key).expect("a control").center();
    ui.press_down(Selector::Point(from.x, from.y)).expect("a press");
    for step in 1..=5 {
        let share = step as f32 / 5.0;
        ui.drag_to(from.x + dx * share, from.y + dy * share).expect("a move");
        ui.layout().expect("a frame");
    }
    ui.release(Selector::Point(from.x + dx, from.y + dy))
        .expect("a release");
}

#[test]
fn a_finger_that_goes_up_from_a_slider_scrolls_the_page_and_changes_nothing() {
    for control in ["level", "price", "turned"] {
        let mut ui = open(true);
        swipe(&mut ui, control, 5.0, -60.0);
        assert_eq!(offset(&ui, "page"), 60.0, "{control}");
        let app = ui.app();
        assert_eq!(
            (app.level, app.price, app.turned),
            (10.0, RangeState::new(20.0, 80.0), 5.0)
        );
    }
}

#[test]
fn a_finger_that_goes_up_from_the_header_of_a_table_scrolls_the_page() {
    for part in ["table-head-a", "table-resize-a"] {
        let mut ui = open(true);
        let below = f64::from(ui.rect(part).unwrap().y) - 100.0;
        ui.scroll("page", 0.0, below as f32).unwrap();
        ui.advance(1000);
        let (at, table) = (offset(&ui, "page"), ui.app().table.clone());
        swipe(&mut ui, part, 5.0, -60.0);
        assert_eq!(offset(&ui, "page"), at + 60.0, "{part}");
        assert_eq!(ui.app().table, table, "{part}");
        ui.advance(3000);
        ui.scroll("page", 0.0, -60.0).unwrap();
        ui.advance(1000);
        let at = offset(&ui, "page");
        swipe(&mut ui, part, 100.0, 5.0);
        assert_ne!(ui.app().table, table, "{part}");
        assert_eq!(offset(&ui, "page"), at, "{part}");
    }
}

#[test]
fn a_finger_that_goes_along_a_slider_moves_it_and_not_the_page_also_when_it_turns_later() {
    let mut ui = open(true);
    let from = ui.rect("level").unwrap().center();
    ui.press_down(Selector::Point(from.x, from.y)).unwrap();
    ui.drag_to(from.x + 6.0, from.y).unwrap();
    assert_eq!(ui.app().level, 10.0, "it may still scroll");
    ui.drag_to(from.x + 30.0, from.y).unwrap();
    let along = ui.app().level;
    assert!(along > 50.0, "{along}");
    ui.drag_to(from.x + 30.0, from.y - 90.0).unwrap();
    ui.release(Selector::Point(from.x + 30.0, from.y - 90.0)).unwrap();
    assert_eq!((ui.app().level, offset(&ui, "page")), (along, 0.0));
}

#[test]
fn an_upright_slider_and_a_mouse_are_dragged_at_once() {
    let mut ui = open(true);
    swipe(&mut ui, "height", 0.0, 30.0);
    assert!(ui.app().height < 50.0);
    assert_eq!(offset(&ui, "page"), 0.0);

    let mut ui = open(false);
    let from = ui.rect("level").unwrap().center();
    ui.press_down(Selector::Point(from.x, from.y)).unwrap();
    assert_eq!(ui.app().level, 50.0);
    ui.drag_to(from.x + 4.0, from.y - 60.0).unwrap();
    assert!(ui.app().level > 50.0);
    assert_eq!(offset(&ui, "page"), 0.0);
}

#[test]
fn a_finger_scrolls_a_list_in_a_drawer_up_and_down_and_pulls_the_drawer_sideways() {
    let mut ui = open(true);
    ui.send(Msg::Drawer(DrawerInput::Open));
    ui.advance(1000);
    swipe(&mut ui, "list", 0.0, -60.0);
    assert_eq!(offset(&ui, "list"), 60.0);
    ui.advance(3000);
    swipe(&mut ui, "list", -90.0, 5.0);
    ui.advance(1000);
    assert!(!ui.app().nav.is_open());
}
