//! Windows floating in the page: the keyboard, and what a press does to their order and size.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_layout::Rect;
use zelazo_test::Harness;
use zelazo_widgets::{
    FloatingWindows, WindowAnchor, WindowCorner, WindowInput, WindowOptions, button, floating_windows,
};

const AREA: (f32, f32) = (800.0, 600.0);

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Window(WindowInput),
    Pressed(String),
}

struct Desk {
    windows: FloatingWindows,
    pressed: Vec<String>,
}

impl App for Desk {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Window(input) => self.windows.apply(input),
            Msg::Pressed(key) => self.pressed.push(key),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        floating_windows(
            cx,
            "desk",
            &self.windows,
            AREA,
            str::to_uppercase,
            |key| button(cx, format!("{key}-button"), "Press").on_press(Msg::Pressed(key.to_owned())),
            Msg::Window,
        )
    }
}

fn desk(options: WindowOptions) -> Harness<Desk> {
    let mut windows = FloatingWindows::default();
    for key in ["a", "b"] {
        windows.open(key, 300.0);
        windows.set_options(key, options);
    }
    let mut ui = Harness::new(Desk {
        windows,
        pressed: Vec::new(),
    })
    .size(800, 600);
    ui.frame().expect("a frame");
    ui
}

fn focused(ui: &mut Harness<Desk>) -> String {
    let tree = ui.tree().expect("a tree");
    let focused = tree.nodes.iter().find(|node| node.focused);
    focused.map_or_default(|node| node.key.to_string())
}

fn key(ui: &mut Harness<Desk>, key: Key, modifiers: Modifiers) {
    ui.press_key(key, modifiers).expect("a key");
}

fn sides(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.right(), rect.bottom()]
}

#[test]
fn tab_stops_only_at_what_answers_the_keys() {
    let mut ui = desk(WindowOptions::default());
    let deaf = ui.tree().unwrap();
    let deaf: Vec<_> = deaf.deaf_tab_stops().iter().map(|node| node.key.to_string()).collect();
    assert_eq!(deaf, Vec::<String>::new());
    let stops: Vec<String> = (0..8)
        .map(|_| {
            key(&mut ui, Key::Tab, Modifiers::NONE);
            focused(&mut ui)
        })
        .collect();
    let of = |window: &str| {
        ["title", "collapse", "close"]
            .map(|part| format!("desk-{window}-{part}"))
            .into_iter()
            .chain([format!("{window}-button")])
    };
    assert_eq!(stops, of("a").chain(of("b")).collect::<Vec<_>>());
    ui.assert_clean();
}

#[test]
fn the_arrows_move_a_window_by_its_title_and_with_shift_its_edges() {
    let mut ui = desk(WindowOptions::default());
    ui.focus("desk-a-title").unwrap();
    let [left, top, right, bottom] = sides(ui.rect("desk-a").unwrap());
    key(&mut ui, Key::Right, Modifiers::NONE);
    key(&mut ui, Key::Down, Modifiers::NONE);
    key(&mut ui, Key::Down, Modifiers::NONE);
    assert_eq!(
        sides(ui.rect("desk-a").unwrap()),
        [left + 16.0, top + 32.0, right + 16.0, bottom + 32.0]
    );
    key(&mut ui, Key::Left, Modifiers::SHIFT);
    key(&mut ui, Key::Down, Modifiers::SHIFT);
    assert_eq!(
        sides(ui.rect("desk-a").unwrap()),
        [left + 16.0, top + 32.0, right, bottom + 48.0]
    );
    assert_eq!(focused(&mut ui), "desk-a-title");
    ui.assert_clean();
}

#[test]
fn a_window_held_at_the_right_is_resized_by_its_free_edges_and_not_moved() {
    let mut ui = desk(WindowOptions {
        anchor: Some(WindowAnchor {
            corner: WindowCorner::BottomRight,
            margin: (10.0, 10.0),
        }),
        ..WindowOptions::default()
    });
    ui.focus("desk-a-title").unwrap();
    let [left, top, right, bottom] = sides(ui.rect("desk-a").unwrap());
    key(&mut ui, Key::Left, Modifiers::NONE);
    assert_eq!(sides(ui.rect("desk-a").unwrap()), [left, top, right, bottom]);
    key(&mut ui, Key::Left, Modifiers::SHIFT);
    key(&mut ui, Key::Up, Modifiers::SHIFT);
    assert_eq!(
        sides(ui.rect("desk-a").unwrap()),
        [left - 16.0, top - 16.0, right, bottom]
    );
}

#[test]
fn a_window_that_neither_moves_nor_resizes_is_no_stop() {
    for title_bar in [true, false] {
        let mut ui = desk(WindowOptions {
            title_bar,
            movable: false,
            resizable: false,
            ..WindowOptions::default()
        });
        key(&mut ui, Key::Tab, Modifiers::NONE);
        let first = if title_bar { "desk-a-collapse" } else { "a-button" };
        assert_eq!(focused(&mut ui), first);
        assert!(ui.tree().unwrap().deaf_tab_stops().is_empty());
    }
}

fn stacked(ui: &Harness<Desk>) -> Vec<String> {
    ui.app().windows.keys().map(str::to_owned).collect()
}

/// `a` over the left half of the area, `b` over the right one, so that neither covers the other.
fn side_by_side() -> Harness<Desk> {
    let mut ui = desk(WindowOptions::default());
    ui.drag("desk-b-title", (600.0, 40.0)).expect("the title is dragged");
    ui
}

#[test]
fn a_press_on_anything_in_a_window_raises_it_and_does_its_own_job() {
    let mut ui = side_by_side();
    assert_eq!(stacked(&ui), ["a", "b"]);
    ui.click("a-button").unwrap();
    assert_eq!(stacked(&ui), ["b", "a"]);
    assert_eq!(ui.app().pressed, ["a"]);
    ui.press_down("b-button").unwrap();
    assert_eq!(stacked(&ui), ["a", "b"], "at the press");
    ui.release("b-button").unwrap();
    assert_eq!(ui.app().pressed, ["a", "b"]);
    ui.click("desk-a-body").unwrap();
    assert_eq!(stacked(&ui), ["b", "a"]);
    ui.context_click("b-button").unwrap();
    assert_eq!(stacked(&ui), ["a", "b"], "the right button too");
    ui.click("desk-a-close").unwrap();
    assert_eq!(stacked(&ui), ["b"]);
    ui.assert_clean();
}

#[test]
fn the_edge_of_a_window_cut_by_the_area_follows_the_pointer_from_where_it_is() {
    let mut ui = desk(WindowOptions::default());
    let grip = |ui: &mut Harness<Desk>| ui.rect("desk-b-resize-bottom").unwrap().center();
    let at = grip(&mut ui);
    ui.drag((at.x, at.y), (at.x, 580.0)).unwrap();
    let title = ui.rect("desk-b-title").unwrap().center();
    ui.drag((title.x, title.y), (title.x, title.y + 300.0)).unwrap();
    let cut = ui.rect("desk-b").unwrap();
    assert_eq!(cut.bottom(), AREA.1, "{cut:?}");
    let at = grip(&mut ui);
    ui.drag((at.x, at.y), (at.x, at.y - 40.0)).unwrap();
    assert_eq!(ui.rect("desk-b").unwrap().bottom(), AREA.1 - 40.0);
    ui.focus("desk-b-title").unwrap();
    key(&mut ui, Key::Up, Modifiers::SHIFT);
    assert_eq!(ui.rect("desk-b").unwrap().bottom(), AREA.1 - 56.0);
}
