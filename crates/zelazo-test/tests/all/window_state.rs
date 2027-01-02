//! The application hears how its window is, once for all that changed together.

use zelazo_app::{App, Element, Task, ViewCx, WindowSpec, WindowState};
use zelazo_ir::WindowId;
use zelazo_test::Harness;

const TOOLS: WindowId = WindowId(1);

#[derive(Default)]
struct Told {
    windows: Vec<WindowState>,
    silent: bool,
}

impl App for Told {
    type Msg = WindowState;

    fn update(&mut self, window: WindowState) -> Task<WindowState> {
        self.windows.push(window);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<WindowState> {
        let window = cx.window();
        let filling = if window.fullscreen { "full" } else { "own" };
        Element::container(format!("{}x{}-{filling}", window.width, window.height))
    }

    fn windows(&self) -> Vec<WindowSpec> {
        vec![WindowSpec::new(TOOLS, "Tools", 200, 100)]
    }

    fn window_changed(&self, window: &WindowState) -> Option<WindowState> {
        (!self.silent).then_some(*window)
    }
}

fn shown() -> Harness<Told> {
    let mut h = Harness::new(Told::default()).size(500, 400);
    h.display_list().expect("a frame");
    h
}

const FIRST: WindowState = WindowState {
    width: 500.0,
    height: 400.0,
    scale: 1.0,
    focused: true,
    maximized: false,
    fullscreen: false,
    hidden: false,
    own_decorations: false,
};

#[test]
fn a_window_moved_to_a_monitor_of_another_scale_is_told_with_its_new_size_at_once() {
    let mut h = shown();
    h.set_scale(2.0);
    h.resize(900, 700);
    h.display_list().unwrap();
    h.display_list().unwrap();
    let moved = WindowState {
        width: 450.0,
        height: 350.0,
        scale: 2.0,
        ..FIRST
    };
    assert_eq!(h.app().windows, [FIRST, moved]);
    assert!(h.rect("450x350-own").is_ok(), "the view reads it");
}

#[test]
fn a_window_taken_out_of_full_screen_by_its_manager_is_told_with_the_size_it_goes_back_to() {
    let mut h = shown();
    h.set_window_filling(false, true);
    h.resize(1000, 800);
    h.display_list().unwrap();
    h.set_window_filling(false, false);
    h.resize(500, 400);
    h.display_list().unwrap();
    let full = WindowState {
        width: 1000.0,
        height: 800.0,
        fullscreen: true,
        ..FIRST
    };
    assert_eq!(h.app().windows, [FIRST, full, FIRST]);
}

#[test]
fn the_focus_is_told_without_a_frame_and_only_when_it_changes() {
    let mut h = shown();
    h.set_window_focused(true);
    h.set_window_focused(false);
    h.set_window_focused(false);
    let lost = WindowState {
        focused: false,
        ..FIRST
    };
    assert_eq!(h.app().windows, [FIRST, lost]);
}

#[test]
fn a_hidden_window_is_told_without_a_frame_and_again_when_it_is_seen() {
    let mut h = shown();
    h.set_occluded(false);
    h.set_occluded(true);
    h.set_occluded(true);
    let hidden = WindowState { hidden: true, ..FIRST };
    assert_eq!(h.app().windows, [FIRST, hidden]);
    h.set_occluded(false);
    assert_eq!(h.app().windows, [FIRST, hidden, FIRST]);
}

#[test]
fn a_view_that_reads_the_window_follows_it_when_the_application_sends_no_message() {
    let mut h = Harness::new(Told {
        silent: true,
        ..Told::default()
    })
    .size(500, 400);
    h.rect("500x400-own").unwrap();
    h.set_window_filling(true, true);
    h.rect("500x400-full").unwrap();
    assert_eq!(h.app().windows, []);
}

#[test]
fn another_window_of_the_application_does_not_pass_for_the_main_one() {
    let mut h = shown();
    assert!(h.select_window(TOOLS));
    h.resize(300, 300);
    h.set_scale(2.0);
    h.display_list().unwrap();
    assert!(h.select_window(WindowId::MAIN));
    h.display_list().unwrap();
    assert_eq!(h.app().windows, [FIRST]);
}
