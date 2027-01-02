//! The middle button in a window that scrolls by it: the moves of the pointer steer the list, held or after a click.

use zelazo_app::{App, Element, PointerButton, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;

const FRAME_MS: u64 = 16;
const MIDDLE: PointerButton = PointerButton::Middle;

#[derive(Default)]
struct List {
    pressed: usize,
}

fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

impl App for List {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.pressed += 1;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                ..sized(200.0, 200.0)
            })
            .with_children((0..500).map(|row| {
                Element::container(format!("row-{row}"))
                    .layout(sized(180.0, 20.0))
                    .on_press(())
            }))
    }
}

struct Window {
    session: Session<List>,
    now: u64,
}

impl Window {
    fn new() -> Self {
        let mut session = Session::new(Server::new(Harness::new(List::default()).size(200, 200)));
        session.harness_mut().set_middle_scrolls(true);
        session.scene().expect("a frame");
        session.pointer_moved(100.0, 50.0);
        session.other_button(MIDDLE, true);
        Self { session, now: 1000 }
    }

    /// Frames as a window makes them; how many it asked for.
    fn wait(&mut self, ms: u64) -> usize {
        let mut asked = 0;
        for _ in 0..ms / FRAME_MS {
            self.now += FRAME_MS;
            self.session.set_time(self.now);
            self.session.deliver_tasks();
            asked += usize::from(self.session.needs_frame());
            self.session.scene().expect("a frame");
        }
        asked
    }

    fn offset(&mut self) -> f64 {
        let ui = self.session.harness_mut().runtime().ui();
        ui.scroll.get(&"list".into()).map_or(0.0, |offset| offset.y)
    }
}

#[test]
fn a_click_steers_the_list_until_a_press_that_presses_no_row() {
    let mut window = Window::new();
    window.session.other_button(MIDDLE, false);
    window.wait(64);
    assert_eq!(window.wait(160), 0, "a pointer at the mark asks for no frames");
    window.session.pointer_moved(100.0, 150.0);
    window.wait(992);
    let scrolled = window.offset();
    assert!((180.0..210.0).contains(&scrolled), "{scrolled}");
    window.session.button(true, 2000);
    window.session.button(false, 2010);
    window.wait(320);
    assert_eq!(window.offset(), scrolled);
    assert_eq!(window.session.harness().app().pressed, 0);
    window.session.button(true, 4000);
    window.session.button(false, 4010);
    assert_eq!(window.session.harness().app().pressed, 1);
}

#[test]
fn a_held_button_steers_from_outside_the_window_until_it_is_let_go() {
    let mut window = Window::new();
    window.session.pointer_moved(100.0, 180.0);
    window.session.pointer_left();
    window.session.pointer_moved(100.0, 250.0);
    window.wait(320);
    assert!(window.offset() > 200.0, "{}", window.offset());
    window.session.other_button(MIDDLE, false);
    let stopped = window.offset();
    window.wait(320);
    assert_eq!(window.offset(), stopped);
}

#[test]
fn a_pointer_that_leaves_after_a_click_and_a_lost_keyboard_stop_the_list() {
    let stops: [fn(&mut Session<List>); 2] = [Session::pointer_left, |session| session.out_of_sight(true)];
    for stop in stops {
        let mut window = Window::new();
        window.session.other_button(MIDDLE, false);
        window.session.pointer_moved(100.0, 180.0);
        window.wait(320);
        stop(&mut window.session);
        let stopped = window.offset();
        window.wait(320);
        assert!(stopped > 0.0);
        assert_eq!(window.offset(), stopped);
    }
}
