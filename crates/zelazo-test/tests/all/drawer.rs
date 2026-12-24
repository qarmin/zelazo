//! The drawer widget: a panel over the window from its side, opened by a button or pulled out of the window's edge,
//! closed by its scrim, Escape or a drag back; the page under it hears nothing while it shows.
use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{DrawerInput, DrawerSide, DrawerState, button, column, drawer};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Drawer(DrawerInput),
    Page,
    Item,
}

struct Screen {
    nav: DrawerState,
    changes: Vec<bool>,
    pages: usize,
    items: usize,
}

impl App for Screen {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Drawer(input) => self.changes.extend(self.nav.apply(input)),
            Msg::Page => self.pages += 1,
            Msg::Item => self.items += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let menu = column(
            cx,
            "menu",
            Space::Sm,
            [
                button(cx, "item-a", "Patients").on_press(Msg::Item),
                button(cx, "item-b", "Settings").on_press(Msg::Item),
            ],
        );
        column(
            cx,
            "page",
            Space::Md,
            [
                button(cx, "open", "Menu").on_press(Msg::Drawer(DrawerInput::Open)),
                button(cx, "under", "Under").on_press(Msg::Page),
            ],
        )
        .with_children(
            drawer("nav", "Navigation", self.nav, Msg::Drawer)
                .edge(16.0)
                .build(menu),
        )
    }
}

fn harness() -> Harness<Screen> {
    let screen = Screen {
        nav: DrawerState::new(DrawerSide::Left, 240.0),
        changes: Vec::new(),
        pages: 0,
        items: 0,
    };
    Harness::new(screen).size(640, 400)
}

#[test]
fn a_button_opens_it_and_the_scrim_and_escape_close_it() {
    let mut ui = harness();
    ui.click("open").unwrap();
    let panel = ui.rect("nav-panel").expect("the panel");
    assert_eq!((panel.x, panel.width, panel.height), (0.0, 240.0, 400.0));
    ui.click(Selector::Point(500.0, 200.0)).expect("a press on the scrim");
    assert_eq!(ui.app().changes, [true, false]);
    ui.rect("nav-panel").unwrap_err();
    ui.click("open").unwrap();
    ui.click("item-a").unwrap();
    assert_eq!(ui.app().items, 1, "what the panel holds is pressable");
    ui.key(Key::Escape).unwrap();
    assert_eq!(ui.app().changes, [true, false, true, false]);
    assert_eq!(ui.app().pages, 0, "the page under it heard nothing");
}

#[test]
fn focus_stays_inside_the_open_drawer() {
    let mut ui = harness();
    ui.click("open").unwrap();
    let mut focused = Vec::new();
    for _ in 0..4 {
        ui.key(Key::Tab).unwrap();
        focused.push(ui.runtime().ui().focus.clone().map(|key| key.as_str().to_owned()));
    }
    assert!(
        focused
            .iter()
            .all(|key| matches!(key.as_deref(), Some("item-a" | "item-b"))),
        "{focused:?}"
    );
}

#[test]
fn a_drag_from_the_edge_pulls_it_out_and_a_drag_of_the_panel_puts_it_back() {
    let mut ui = harness();
    ui.drag(Selector::Point(4.0, 300.0), Selector::Point(60.0, 300.0))
        .unwrap();
    assert!(!ui.app().nav.is_open(), "56 of 240 is not enough");
    ui.rect("nav-panel").unwrap_err();
    ui.drag(Selector::Point(4.0, 300.0), Selector::Point(180.0, 300.0))
        .unwrap();
    assert_eq!(ui.app().changes, [true]);
    ui.drag(Selector::Point(200.0, 300.0), Selector::Point(20.0, 300.0))
        .unwrap();
    assert_eq!(ui.app().changes, [true, false]);
    assert!(ui.failures().unwrap().is_empty());
}

#[test]
fn a_drag_the_system_takes_away_leaves_no_panel_half_out() {
    for (to, open) in [(40.0, false), (180.0, true)] {
        let mut ui = harness().drag_scrolls(true);
        ui.press_down(Selector::Point(4.0, 300.0)).unwrap();
        ui.drag_to(to, 300.0).unwrap();
        ui.cancel_press();
        assert_eq!(ui.app().nav.is_open(), open);
        assert_eq!(ui.app().nav.shown(), if open { 1.0 } else { 0.0 });
        ui.assert_clean();
    }
}
