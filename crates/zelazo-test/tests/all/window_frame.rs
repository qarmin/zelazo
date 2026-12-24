//! The title bar and borders an application draws where the system draws none (`window_frame`).

use zelazo_app::{App, Element, ResizeEdge, Task, ViewCx, WindowFrame, WindowRequest};
use zelazo_ir::{Cursor, Dimension, LayoutStyle, Role, Size};
use zelazo_test::Harness;
use zelazo_widgets::{FRAME_TITLE_HEIGHT, FrameInput, window_frame};

const WIDTH: u32 = 400;
const HEIGHT: u32 = 300;
const OWN: WindowFrame = WindowFrame {
    own_decorations: true,
    maximized: false,
};

/// The page fills the window by asking for all of it, or by being its root.
#[derive(Default)]
struct Framed {
    unsized_page: bool,
}

impl App for Framed {
    type Msg = FrameInput;

    fn update(&mut self, input: FrameInput) -> Task<FrameInput> {
        match input {
            FrameInput::Window(request) => Task::window(request),
            FrameInput::Close => Task::quit(),
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<FrameInput> {
        let size = if self.unsized_page {
            Size::default()
        } else {
            Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Percent(100.0),
            }
        };
        let page = Element::container("page")
            .layout(LayoutStyle {
                size,
                ..LayoutStyle::default()
            })
            .child(Element::text("hello", "Hello"))
            .child(Element::new("field", Role::TextInput).named("Field"))
            .on_context_menu(|press| {
                FrameInput::Window(WindowRequest::Menu {
                    x: press.window_x,
                    y: press.window_y,
                })
            });
        window_frame(cx, "Files", page, |input| input)
    }
}

fn framed(frame: WindowFrame) -> Harness<Framed> {
    let mut h = Harness::new(Framed::default()).size(WIDTH, HEIGHT);
    h.set_window_frame(frame);
    h
}

#[test]
fn a_window_the_system_decorates_shows_only_the_content() {
    let mut h = framed(WindowFrame::default());
    let page = h.rect("page").unwrap();
    assert_eq!(
        (page.x, page.y, page.width, page.height),
        (0.0, 0.0, WIDTH as f32, HEIGHT as f32)
    );
    h.rect("window-frame").unwrap_err();
    h.assert_clean();
}

#[test]
fn the_title_bar_sits_above_the_content_and_its_buttons_ask_the_window_manager() {
    let mut h = framed(OWN);
    let bar = h.rect("window-frame-title").unwrap();
    let page = h.rect("page").unwrap();
    assert!(
        page.y >= FRAME_TITLE_HEIGHT,
        "the content starts below the title bar: {page:?}"
    );
    assert!(page.y + page.height <= HEIGHT as f32);
    assert!(bar.width > WIDTH as f32 - 4.0);
    let title = h.rect("window-frame-title-text").unwrap();
    let middle = title.x + title.width / 2.0;
    assert!(
        (middle - WIDTH as f32 / 2.0).abs() < 2.0,
        "the title is in the middle: {title:?}"
    );

    h.click("window-frame-minimize").unwrap();
    assert_eq!(h.take_window_requests(), [WindowRequest::Minimize]);
    h.click("window-frame-maximize").unwrap();
    assert_eq!(h.take_window_requests(), [WindowRequest::ToggleMaximize]);
    h.double_click("window-frame-title").unwrap();
    assert_eq!(h.take_window_requests(), [WindowRequest::ToggleMaximize]);
    h.context_click("window-frame-title").unwrap();
    assert!(matches!(h.take_window_requests()[..], [WindowRequest::Menu { .. }]));
    assert!(!h.take_quit());
    h.click("window-frame-close").unwrap();
    assert!(h.take_quit());
    h.assert_clean();
}

#[test]
fn the_frame_takes_no_focus_from_the_content_as_that_of_the_system() {
    let mut h = framed(OWN);
    h.focus("field").unwrap();
    for part in [
        "window-frame-title",
        "window-frame-maximize",
        "window-frame-minimize",
        "window-frame-resize-w",
    ] {
        h.click(part).unwrap();
        let tree = h.tree().unwrap();
        let focused: Vec<_> = tree.nodes.iter().filter(|node| node.focused).collect();
        assert!(
            matches!(focused[..], [node] if node.key.as_str() == "field"),
            "after a press on {part}: {focused:?}"
        );
    }
    let tree = h.tree().unwrap();
    let stops: Vec<_> = tree.nodes.iter().filter(|node| node.focusable).collect();
    let in_frame = stops
        .iter()
        .filter(|node| node.key.as_str().starts_with("window-frame"));
    assert_eq!(in_frame.count(), 0, "{stops:?}");
}

#[test]
fn dragging_the_title_bar_moves_the_window() {
    let mut h = framed(OWN);
    let bar = h.rect("window-frame-title").unwrap();
    h.press_down("window-frame-title-text").unwrap();
    h.drag_to(bar.x + 60.0, bar.y + 40.0).unwrap();
    let requests = h.take_window_requests();
    assert!(!requests.is_empty());
    assert!(
        requests.iter().all(|request| *request == WindowRequest::Drag),
        "{requests:?}"
    );
}

#[test]
fn every_edge_and_corner_resizes_with_its_own_pointer() {
    let mut h = framed(OWN);
    let cursors = [
        (ResizeEdge::North, Cursor::NsResize),
        (ResizeEdge::South, Cursor::NsResize),
        (ResizeEdge::East, Cursor::EwResize),
        (ResizeEdge::West, Cursor::EwResize),
        (ResizeEdge::NorthWest, Cursor::NwseResize),
        (ResizeEdge::SouthEast, Cursor::NwseResize),
        (ResizeEdge::NorthEast, Cursor::NeswResize),
        (ResizeEdge::SouthWest, Cursor::NeswResize),
    ];
    for (edge, cursor) in cursors {
        let key = format!("window-frame-resize-{}", edge.name());
        let rect = h.rect(key.as_str()).unwrap();
        assert_eq!(
            h.cursor_at(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0),
            cursor,
            "{edge:?}"
        );
        h.press_down(key.as_str()).unwrap();
        h.release(key.as_str()).unwrap();
        assert_eq!(h.take_window_requests(), [WindowRequest::Resize(edge)]);
    }
    h.assert_clean();
}

#[test]
fn a_maximized_window_has_no_resize_edges_and_a_restore_button() {
    let mut h = framed(WindowFrame { maximized: true, ..OWN });
    h.rect("window-frame-resize-n").unwrap_err();
    let tree = h.tree().unwrap();
    let maximize = tree
        .nodes
        .iter()
        .find(|node| node.key.as_str() == "window-frame-maximize")
        .unwrap();
    assert_eq!(maximize.name.as_deref(), Some("Restore"));
    h.assert_clean();
    if let Some(dir) = std::env::var_os("ZELAZO_WINDOW_FRAME_PNG") {
        h.set_window_frame(OWN);
        h.save_png(&std::path::Path::new(&dir).join("window_frame.png"))
            .unwrap();
    }
}

#[test]
fn a_press_in_the_view_is_measured_from_the_view_not_from_the_title_bar() {
    let mut h = framed(OWN);
    let page = h.rect("page").unwrap();
    h.context_click("page").unwrap();
    let [WindowRequest::Menu { x, y }] = h.take_window_requests()[..] else {
        panic!("no press reached the page");
    };
    assert!(
        (x - page.width / 2.0).abs() < 1.0 && (y - page.height / 2.0).abs() < 1.0,
        "({x}, {y}) in {page:?}"
    );
}

#[test]
fn a_page_without_a_size_fills_the_window_with_a_frame_as_without_one() {
    let mut h = Harness::new(Framed { unsized_page: true }).size(WIDTH, HEIGHT);
    assert_eq!(h.rect("page").unwrap().height, HEIGHT as f32);
    h.set_window_frame(OWN);
    let (page, bar) = (h.rect("page").unwrap(), h.rect("window-frame-title").unwrap());
    assert_eq!(page.y, bar.bottom());
    assert!(page.bottom() >= HEIGHT as f32 - 1.0, "{page:?}");
    assert!(page.width >= WIDTH as f32 - 2.0, "{page:?}");
    h.assert_clean();
}
