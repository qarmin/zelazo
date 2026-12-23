use super::*;

const AREA: (f32, f32) = (800.0, 600.0);
const CONTENT_HEIGHT: f32 = 200.0;

fn two() -> FloatingWindows {
    let mut windows = FloatingWindows::default();
    windows.open("a", 300.0);
    windows.open("b", 300.0);
    windows
}

fn first(dx: f32, dy: f32) -> WindowDrag {
    WindowDrag { dx, dy, started: true }
}

fn next(dx: f32, dy: f32) -> WindowDrag {
    WindowDrag { dx, dy, started: false }
}

fn move_a(windows: &mut FloatingWindows, step: WindowDrag) {
    windows.apply(WindowInput::Move {
        key: "a".to_owned(),
        step,
        area: AREA,
    });
}

fn resize_a(windows: &mut FloatingWindows, edge: WindowEdge, step: WindowDrag) {
    windows.apply(WindowInput::Resize {
        key: "a".to_owned(),
        edge,
        step,
        height: CONTENT_HEIGHT,
        area: AREA,
    });
}

/// Left, top, right and bottom of the window `a`.
fn sides(windows: &FloatingWindows) -> [f32; 4] {
    let a = windows.get("a").unwrap();
    [a.x, a.y, a.x + a.width, a.y + a.height.unwrap_or(CONTENT_HEIGHT)]
}

fn anchored(corner: WindowCorner) -> FloatingWindows {
    let mut windows = two();
    let anchor = WindowAnchor {
        corner,
        margin: (10.0, 20.0),
    };
    windows.set_options(
        "a",
        WindowOptions {
            anchor: Some(anchor),
            ..WindowOptions::default()
        },
    );
    windows
}

#[test]
fn windows_open_one_below_and_right_of_the_other() {
    let windows = two();
    let (a, b) = (windows.get("a").unwrap(), windows.get("b").unwrap());
    assert_eq!((b.x - a.x, b.y - a.y), (CASCADE, CASCADE));
}

#[test]
fn a_pressed_window_goes_on_top_and_an_open_one_is_raised_not_doubled() {
    let mut windows = two();
    windows.apply(WindowInput::Raise("a".to_owned()));
    assert_eq!(windows.keys().collect::<Vec<_>>(), ["b", "a"]);
    windows.open("b", 300.0);
    assert_eq!(windows.keys().collect::<Vec<_>>(), ["a", "b"]);
}

#[test]
fn a_dragged_window_keeps_its_title_inside_the_area() {
    let mut windows = two();
    move_a(&mut windows, first(5000.0, -5000.0));
    let a = windows.get("a").unwrap();
    assert_eq!((a.x, a.y), (AREA.0 - KEPT, 0.0));
}

#[test]
fn a_pointer_that_comes_back_from_past_a_limit_has_the_window_under_it_again() {
    let mut windows = two();
    let before = sides(&windows);
    move_a(&mut windows, first(-50.0, -500.0));
    move_a(&mut windows, next(50.0, 500.0));
    assert_eq!(sides(&windows), before);
    resize_a(&mut windows, WindowEdge::TopLeft, first(4000.0, 4000.0));
    resize_a(&mut windows, WindowEdge::TopLeft, next(-4000.0, -4000.0));
    assert_eq!(sides(&windows), before);
}

#[test]
fn organize_puts_the_windows_back_in_the_cascade_in_their_stacking_order() {
    let mut windows = two();
    move_a(&mut windows, first(100.0, 100.0));
    windows.organize();
    assert_eq!(windows.get("a").map(|w| (w.x, w.y)), Some(cascade_at(0)));
    assert_eq!(windows.get("b").map(|w| (w.x, w.y)), Some(cascade_at(1)));
}

#[test]
fn closing_removes_the_window() {
    let mut windows = two();
    windows.apply(WindowInput::Close("a".to_owned()));
    assert!(!windows.contains("a") && windows.contains("b"));
}

#[test]
fn collapsing_toggles() {
    let mut windows = two();
    windows.apply(WindowInput::Collapse("a".to_owned()));
    assert!(windows.get("a").unwrap().collapsed);
    windows.apply(WindowInput::Collapse("a".to_owned()));
    assert!(!windows.get("a").unwrap().collapsed);
}

#[test]
fn each_edge_moves_only_its_own_sides() {
    let (dx, dy) = (7.0, 9.0);
    for edge in WindowEdge::ALL {
        let mut windows = two();
        move_a(&mut windows, first(100.0, 100.0));
        let [left, top, right, bottom] = sides(&windows);
        resize_a(&mut windows, *edge, first(dx, dy));
        let moved = |at: f32, by: f32, moves: bool| if moves { at + by } else { at };
        let expected = [
            moved(left, dx, edge.across() == Some(End::Near)),
            moved(top, dy, edge.along() == Some(End::Near)),
            moved(right, dx, edge.across() == Some(End::Far)),
            moved(bottom, dy, edge.along() == Some(End::Far)),
        ];
        assert_eq!(sides(&windows), expected, "{edge}");
    }
}

#[test]
fn an_edge_at_the_side_leaves_the_height_to_the_content() {
    let mut windows = two();
    resize_a(&mut windows, WindowEdge::Right, first(10.0, 10.0));
    assert_eq!(windows.get("a").unwrap().height, None);
}

#[test]
fn resizing_stops_at_the_least_size_and_at_the_sides_of_the_area() {
    let mut windows = two();
    let [left, top, right, bottom] = sides(&windows);
    resize_a(&mut windows, WindowEdge::BottomRight, first(-5000.0, -5000.0));
    assert_eq!(sides(&windows), [left, top, left + MIN_WIDTH, top + MIN_HEIGHT]);
    resize_a(&mut windows, WindowEdge::BottomRight, first(5000.0, 5000.0));
    assert_eq!(sides(&windows), [left, top, AREA.0, AREA.1]);

    let mut windows = two();
    resize_a(&mut windows, WindowEdge::TopLeft, first(5000.0, 5000.0));
    assert_eq!(sides(&windows), [right - MIN_WIDTH, bottom - MIN_HEIGHT, right, bottom]);
    resize_a(&mut windows, WindowEdge::TopLeft, first(-5000.0, -5000.0));
    assert_eq!(sides(&windows), [0.0, 0.0, right, bottom]);
}

#[test]
fn an_anchored_window_is_resized_away_from_its_corner_and_not_moved() {
    let mut windows = anchored(WindowCorner::BottomRight);
    move_a(&mut windows, first(50.0, 50.0));
    assert_eq!(windows.get("a").map(|w| (w.x, w.y)), Some(cascade_at(0)));
    resize_a(&mut windows, WindowEdge::BottomRight, first(50.0, 50.0));
    assert_eq!(windows.get("a").map(|w| (w.width, w.height)), Some((300.0, None)));
    resize_a(&mut windows, WindowEdge::TopLeft, first(-50.0, -30.0));
    let size = windows.get("a").map(|w| (w.width, w.height));
    assert_eq!(size, Some((350.0, Some(CONTENT_HEIGHT + 30.0))));
    resize_a(&mut windows, WindowEdge::TopLeft, first(-5000.0, -5000.0));
    let size = windows.get("a").map(|w| (w.width, w.height));
    assert_eq!(size, Some((AREA.0 - 10.0, Some(AREA.1 - 20.0))));
}

#[test]
fn only_the_edges_away_from_the_corner_of_an_anchor_are_free() {
    let free = |corner: WindowCorner| -> Vec<&str> {
        let anchor = WindowAnchor {
            corner,
            margin: (0.0, 0.0),
        };
        WindowEdge::ALL
            .iter()
            .filter(|edge| edge.is_free(Some(anchor)))
            .map(|edge| edge.as_str())
            .collect()
    };
    assert_eq!(free(WindowCorner::TopLeft), ["right", "bottom", "bottom-right"]);
    assert_eq!(free(WindowCorner::TopRight), ["left", "bottom", "bottom-left"]);
    assert_eq!(free(WindowCorner::BottomLeft), ["right", "top", "top-right"]);
    assert_eq!(free(WindowCorner::BottomRight), ["left", "top", "top-left"]);
}

#[test]
fn organize_leaves_an_anchored_window_out_of_the_cascade() {
    let mut windows = anchored(WindowCorner::TopRight);
    windows.organize();
    assert_eq!(windows.get("b").map(|w| (w.x, w.y)), Some(cascade_at(0)));
}
