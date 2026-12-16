//! The application hears the size of its window.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::Harness;

#[derive(Default)]
struct Sized {
    sizes: Vec<(u32, u32)>,
}

impl App for Sized {
    type Msg = (u32, u32);

    fn update(&mut self, size: (u32, u32)) -> Task<(u32, u32)> {
        self.sizes.push(size);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<(u32, u32)> {
        let (width, height) = cx.window_size();
        Element::container(format!("size-{width}x{height}"))
    }

    fn window_resized(&self, width: f32, height: f32) -> Option<(u32, u32)> {
        Some((width as u32, height as u32))
    }
}

#[test]
fn the_size_arrives_with_the_first_frame_and_with_every_resize_in_units_of_layout() {
    let mut h = Harness::new(Sized::default()).size(500, 400);
    h.display_list().unwrap();
    h.resize(300, 200);
    h.display_list().unwrap();
    h.set_scale(2.0);
    h.display_list().unwrap();
    assert_eq!(h.app().sizes, [(500, 400), (300, 200), (150, 100)]);
    assert!(h.rect("size-150x100").is_ok(), "the view reads the size");
}
