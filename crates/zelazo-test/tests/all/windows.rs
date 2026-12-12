//! Windows besides the main one in the harness: each has its size, frames and input, the application state is one.

use zelazo_app::{App, Element, Task, ViewCx, WindowSpec};
use zelazo_ir::{Role, Style, WindowId};
use zelazo_test::Harness;

const TOOLS: WindowId = WindowId(1);

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open,
    Close,
    Add,
}

#[derive(Default)]
struct Paint {
    tools_open: bool,
    strokes: u32,
}

fn button(key: &str, name: &str, msg: Msg) -> Element<Msg> {
    Element::new(key, Role::Button)
        .named(name)
        .layout(zelazo_ir::LayoutStyle {
            size: zelazo_ir::Size {
                width: zelazo_ir::Dimension::Px(80.0),
                height: zelazo_ir::Dimension::Px(30.0),
            },
            ..zelazo_ir::LayoutStyle::default()
        })
        .style(Style {
            fill: Some("#ff0000".into()),
            ..Style::default()
        })
        .on_press(msg)
}

impl App for Paint {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open => self.tools_open = true,
            Msg::Close => self.tools_open = false,
            Msg::Add => self.strokes += 1,
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        Element::container("canvas")
            .child(button("open", "Open tools", Msg::Open))
            .child(Element::text("count", format!("{} strokes", self.strokes)))
    }

    fn windows(&self) -> Vec<WindowSpec> {
        if self.tools_open {
            vec![WindowSpec::new(TOOLS, "Tools", 200, 120)]
        } else {
            Vec::new()
        }
    }

    fn window_view(&self, _: WindowId, _: &ViewCx) -> Element<Msg> {
        Element::container("tools")
            .child(button("add", "Add", Msg::Add))
            .child(Element::text("count", format!("{} strokes", self.strokes)))
    }

    fn window_closed(&self, _: WindowId) -> Option<Msg> {
        Some(Msg::Close)
    }
}

#[test]
fn a_second_window_has_its_own_size_frames_and_input_over_the_one_state() {
    let mut h = Harness::new(Paint::default()).size(400, 300);
    assert_eq!(h.windows(), [WindowId::MAIN]);
    h.click("open").unwrap();
    assert_eq!(h.windows(), [WindowId::MAIN, TOOLS]);
    assert_eq!(h.active_window(), WindowId::MAIN);

    assert!(h.select_window(TOOLS));
    let frame = h.frame().unwrap();
    assert_eq!(
        (frame.width(), frame.height()),
        (200, 120),
        "the size the application asked for"
    );
    h.click("add").unwrap();
    h.click("add").unwrap();
    assert_eq!(h.text("count").as_deref(), Some("2 strokes"));
    assert!(h.rect("open").is_err(), "the main window's nodes are not in this one");

    assert!(h.select_window(WindowId::MAIN));
    let frame = h.frame().unwrap();
    assert_eq!((frame.width(), frame.height()), (400, 300));
    assert_eq!(
        h.text("count").as_deref(),
        Some("2 strokes"),
        "the main window shows what the other one changed"
    );
    h.assert_clean();

    h.select_window(TOOLS);
    assert!(h.close_window(TOOLS));
    assert_eq!(h.windows(), [WindowId::MAIN]);
    assert_eq!(h.active_window(), WindowId::MAIN);
    assert_eq!(h.frame().unwrap().width(), 400);
    h.assert_clean();
}

#[test]
fn every_window_has_its_own_scale_and_raster_mode() {
    let mut h = Harness::new(Paint::default()).size(400, 300).scale(2.0);
    h.click("open").unwrap();
    assert!(h.select_window(TOOLS));
    assert_eq!(
        h.scale_factor(),
        2.0,
        "a window opens at the scale of the one it came from"
    );
    h.set_scale(1.0);
    h.set_raster(zelazo_test::Raster::Incremental);
    let red = [255, 0, 0, 255];
    assert_ne!(h.frame().unwrap().pixel(120, 10), Some(red), "80 units wide at scale 1");

    assert!(h.select_window(WindowId::MAIN));
    assert_eq!(h.scale_factor(), 2.0);
    assert_eq!(
        h.frame().unwrap().pixel(120, 10),
        Some(red),
        "160 pixels wide at scale 2"
    );
    assert!(h.select_window(TOOLS));
    assert_eq!(h.scale_factor(), 1.0);
    h.assert_clean();
}
