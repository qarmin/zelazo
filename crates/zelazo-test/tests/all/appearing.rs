//! A popup that grows open: `ViewCx::appearing` counts from the first build that shows it, builds the view again every
//! frame until it is over, and starts over once the popup was gone.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_test::Harness;
use zelazo_widgets::button;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Toggle,
}

#[derive(Default)]
struct Popup {
    open: bool,
}

impl App for Popup {
    type Msg = Msg;

    fn update(&mut self, Msg::Toggle: Msg) -> Task<Msg> {
        self.open = !self.open;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut root = Element::container("root").child(button(cx, "toggle", "Toggle").on_press(Msg::Toggle));
        if self.open {
            let grown = cx.appearing("popup", 160);
            root = root.child(Element::container("popup").layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(100.0),
                    height: Dimension::Px(20.0 + 140.0 * grown),
                },
                ..LayoutStyle::default()
            }));
        }
        root
    }
}

fn height(ui: &mut Harness<Popup>) -> f32 {
    ui.rect("popup").map_or(0.0, |rect| rect.height)
}

#[test]
fn a_popup_grows_open_on_the_clock_and_again_after_it_closed() {
    let mut ui = Harness::new(Popup::default()).size(320, 240);
    assert_eq!(ui.runtime().next_timer_ms(), None, "nothing appears, nothing wakes");
    ui.click("toggle").unwrap();
    assert_eq!(height(&mut ui), 20.0, "the first frame of the popup");
    let start = ui.clock().now_ms();
    assert_eq!(ui.runtime().next_timer_ms(), Some(start + 16), "the next frame");
    ui.advance(80);
    assert_eq!(height(&mut ui), 90.0, "halfway");
    ui.advance(80);
    assert_eq!(height(&mut ui), 160.0);
    assert_eq!(ui.runtime().next_timer_ms(), None, "open: no more frames");
    ui.advance(1000);
    assert_eq!(height(&mut ui), 160.0);

    ui.click("toggle").unwrap();
    ui.click("toggle").unwrap();
    assert_eq!(height(&mut ui), 20.0, "opened again: it grows from the start");
    ui.advance(200);
    assert_eq!(height(&mut ui), 160.0);
    ui.assert_clean();
}
