//! Split views through the harness: a sidebar and an editor over a console, resized by dragging and by keys.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Cursor, Limits, Role, Value, WritingDirection};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{Split, label, split_view};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Sidebar(f32),
    Console(f32),
}

struct Workbench {
    sidebar: f32,
    editor: f32,
}

impl App for Workbench {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Sidebar(size) => self.sidebar = size,
            Msg::Console(size) => self.editor = size,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let right = split_view(
            cx,
            "right",
            Split::Vertical,
            self.editor,
            label("editor", "Editor"),
            label("console", "Console"),
        )
        .limits(60.0, 400.0)
        .on_resize(Msg::Console);
        split_view(
            cx,
            "main",
            Split::Horizontal,
            self.sidebar,
            label("files", "Files"),
            right,
        )
        .limits(120.0, 360.0)
        .on_resize(Msg::Sidebar)
    }
}

fn harness() -> Harness<Workbench> {
    Harness::new(Workbench {
        sidebar: 200.0,
        editor: 300.0,
    })
    .size(800, 500)
}

#[test]
fn the_panes_take_their_sizes_and_the_second_gets_the_rest() {
    let mut h = harness();
    assert_eq!(h.rect("main-first").unwrap().width, 200.0);
    assert_eq!(h.rect("main-second").unwrap().width, 800.0 - 200.0 - 6.0);
    assert_eq!(h.rect("right-first").unwrap().height, 300.0);
    assert_eq!(h.rect("right-second").unwrap().height, 500.0 - 300.0 - 6.0);
    h.assert_clean();
}

#[test]
fn dragging_a_divider_resizes_within_the_limits_and_shows_the_right_cursor() {
    let mut h = harness();
    let divider = h.rect("main-divider").unwrap();
    let (x, y) = (divider.x + 3.0, divider.y + 100.0);
    assert_eq!(h.cursor_at(x, y), Cursor::ColResize);
    h.drag(Selector::Point(x, y), Selector::Point(x + 50.0, y)).unwrap();
    assert_eq!(h.app().sidebar, 250.0);
    h.drag(Selector::Point(x + 50.0, y), Selector::Point(x + 400.0, y))
        .unwrap();
    assert_eq!(h.app().sidebar, 360.0, "never past the maximum");
    let console = h.rect("right-divider").unwrap();
    assert_eq!(h.cursor_at(console.x + 50.0, console.y + 3.0), Cursor::RowResize);
}

#[test]
fn a_divider_waits_at_its_limit_until_the_pointer_is_back_over_it() {
    let mut h = harness();
    let divider = h.rect("main-divider").unwrap();
    let (x, y) = (divider.x + 3.0, divider.y + 100.0);
    h.press_down(Selector::Point(x, y)).unwrap();
    for (to, sidebar) in [
        (100.0, 300.0),
        (400.0, 360.0),
        (300.0, 360.0),
        (-300.0, 120.0),
        (-200.0, 120.0),
    ] {
        h.drag_to(x + to, y).unwrap();
        assert_eq!(h.app().sidebar, sidebar, "the pointer {to} from where it pressed");
    }
    h.drag_to(x, y).unwrap();
    assert!((h.app().sidebar - 200.0).abs() <= 3.0, "{}", h.app().sidebar);
    h.assert_clean();
}

#[test]
fn arrows_on_a_focused_divider_move_it() {
    let mut h = harness();
    h.focus("right-divider").unwrap();
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    assert_eq!(h.app().editor, 290.0);
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().editor, 340.0);
    h.assert_clean();
}

struct Narrow {
    size: f32,
}

impl App for Narrow {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Sidebar(size) = msg {
            self.size = size;
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        split_view(
            cx,
            "main",
            Split::Horizontal,
            self.size,
            label("files", "Files"),
            label("editor", "Editor"),
        )
        .limits(50.0, 2000.0)
        .keep_second(200.0)
        .on_resize(Msg::Sidebar)
    }
}

#[test]
fn the_first_pane_gives_way_so_the_second_keeps_its_minimum() {
    let mut h = Harness::new(Narrow { size: 700.0 }).size(800, 300);
    h.tree().unwrap();
    assert_eq!(h.rect("main-first").unwrap().width, 800.0 - 6.0 - 200.0);
    assert_eq!(h.rect("main-second").unwrap().width, 200.0);
    h.resize(500, 300);
    h.tree().unwrap();
    assert_eq!(
        h.rect("main-second").unwrap().width,
        200.0,
        "a narrower window keeps it too"
    );
    h.assert_clean();
}

/// Two panes with no limits set, from the right when asked, in a page a finger scrolls.
struct Bare {
    split: Split,
    size: f32,
    direction: WritingDirection,
}

impl App for Bare {
    type Msg = f32;

    fn update(&mut self, size: f32) -> Task<f32> {
        self.size = size;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<f32> {
        cx.directed(self.direction, |cx| {
            split_view(cx, "main", self.split, self.size, label("a", "A"), label("b", "B")).on_resize(|size| size)
        })
    }
}

fn bare(split: Split, size: f32, direction: WritingDirection) -> Harness<Bare> {
    Harness::new(Bare { split, size, direction }).size(400, 300)
}

#[test]
fn a_pane_larger_than_the_window_leaves_the_divider_in_sight_and_a_drag_goes_on_from_there() {
    let mut h = bare(Split::Horizontal, 1000.0, WritingDirection::Ltr);
    let divider = h.rect("main-divider").unwrap();
    assert_eq!((divider.x, divider.width), (394.0, 6.0));
    let (x, y) = (divider.x + 3.0, 100.0);
    h.drag(Selector::Point(x, y), Selector::Point(x - 50.0, y)).unwrap();
    assert_eq!(h.rect("main-divider").unwrap().x, 344.0);
    h.resize(200, 300);
    assert_eq!(h.rect("main-divider").unwrap().x, 194.0);
    h.focus("main-divider").unwrap();
    h.key(Key::Left).unwrap();
    assert_eq!(h.rect("main-divider").unwrap().x, 184.0);
    h.resize(30, 300);
    assert_eq!(
        h.rect("main-divider").unwrap().x,
        24.0,
        "narrower than the least size of the pane"
    );
}

#[test]
fn a_size_that_is_no_number_is_the_least_one() {
    let mut h = bare(Split::Vertical, f32::NAN, WritingDirection::Ltr);
    assert_eq!(h.rect("main-first").unwrap().height, 40.0);
    h.focus("main-divider").unwrap();
    h.key(Key::Down).unwrap();
    assert_eq!(h.app().size, 50.0);
}

#[test]
fn home_and_end_bring_the_divider_to_its_ends_and_the_page_keys_move_it_further() {
    let mut h = bare(Split::Horizontal, 200.0, WritingDirection::Ltr);
    h.assert_clean();
    h.focus("main-divider").unwrap();
    let sizes = [Key::End, Key::PageUp, Key::Up, Key::Home, Key::PageDown, Key::Down].map(|key| {
        h.key(key).unwrap();
        h.app().size
    });
    assert_eq!(sizes, [394.0, 344.0, 334.0, 40.0, 90.0, 100.0]);
}

#[test]
fn from_the_right_the_first_pane_is_at_the_right_and_grows_to_the_left() {
    let mut h = bare(Split::Horizontal, 100.0, WritingDirection::Rtl);
    assert_eq!(h.rect("main-first").unwrap().x, 300.0);
    let divider = h.rect("main-divider").unwrap();
    assert_eq!(divider.x, 294.0);
    h.drag(Selector::Point(297.0, 50.0), Selector::Point(257.0, 50.0))
        .unwrap();
    assert_eq!(h.app().size, 140.0);
    h.focus("main-divider").unwrap();
    h.key(Key::Left).unwrap();
    assert_eq!(h.app().size, 150.0, "the arrow points where the divider goes");
}

#[test]
fn a_screen_reader_hears_the_size_and_its_ends_and_can_set_it() {
    let mut h = bare(Split::Horizontal, 100.0, WritingDirection::Ltr);
    let tree = h.tree().unwrap();
    let divider = tree
        .nodes
        .iter()
        .find(|node| node.key.as_str() == "main-divider")
        .unwrap();
    assert_eq!(divider.role, Role::Slider);
    assert_eq!(divider.state.value, Some(Value::Number(100.0)));
    assert_eq!(divider.state.limits(), Some(&Limits::new(40.0, 394.0, 0.0)));
    h.set_value("main-divider", 1000.0).unwrap();
    assert_eq!(h.app().size, 394.0);
}
