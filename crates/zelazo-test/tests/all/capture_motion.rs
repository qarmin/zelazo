//! A picture from the registry shows a state as it is at rest: a choice made a moment ago is drawn as made.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::{Harness, Registry, ScreenCase};
use zelazo_theme::Theme;
use zelazo_widgets::segmented;

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];
const WINDOW: (u32, u32) = (320, 80);
const PAST_EVERY_MOTION_MS: u64 = 5000;

struct Form(usize);

impl App for Form {
    type Msg = usize;

    fn update(&mut self, picked: usize) -> Task<usize> {
        self.0 = picked;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<usize> {
        Element::container("root").child(segmented(cx, "size", "Size", SIZES, self.0).on_select(|picked| picked))
    }
}

fn picked(theme: Theme, (width, height): (u32, u32)) -> Harness<Form> {
    let mut ui = Harness::new(Form(0)).theme(theme).size(width, height);
    ui.frame().expect("a frame before the choice");
    ui.send(2);
    ui
}

#[test]
fn a_choice_made_a_moment_ago_is_drawn_as_made() {
    let mut registry = Registry::new();
    registry.add(ScreenCase::new("form", "picked", picked)).unwrap();
    let case = registry.find("form", "picked").unwrap();
    let picture = case.shoot(&Theme::light(), WINDOW, 1.0).unwrap().png;

    let mut ui = picked(Theme::light(), WINDOW);
    assert!(ui.png().unwrap() != picture, "the first moment of the motion");
    ui.advance(PAST_EVERY_MOTION_MS);
    assert!(ui.png().unwrap() == picture, "the state at rest");
}
