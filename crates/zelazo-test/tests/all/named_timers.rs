//! A named timer that an update pauses and resumes: a snackbar that hides after 4 s keeps its remaining time while
//! the pointer is over it (`Element::on_hover`).
use std::time::Duration;

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Size};
use zelazo_test::Harness;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Show,
    Hide,
    Pause,
    Resume,
    Dismiss,
    Hovered(bool),
}

#[derive(Default)]
struct Snackbar {
    shown: bool,
    hidden: u32,
    hovers: Vec<bool>,
}

const SNACK: &str = "snackbar";

impl App for Snackbar {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Show => {
                self.shown = true;
                Task::timer(SNACK, Duration::from_secs(4), Msg::Hide)
            }
            Msg::Hide => {
                self.shown = false;
                self.hidden += 1;
                Task::none()
            }
            Msg::Pause => Task::pause_timer(SNACK),
            Msg::Resume => Task::resume_timer(SNACK),
            Msg::Dismiss => {
                self.shown = false;
                Task::cancel_timer(SNACK)
            }
            Msg::Hovered(over) => {
                self.hovers.push(over);
                if over {
                    Task::pause_timer(SNACK)
                } else {
                    Task::resume_timer(SNACK)
                }
            }
        }
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        let sized = |width: f32| LayoutStyle {
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(48.0),
            },
            ..LayoutStyle::default()
        };
        let action = Element::container("action").layout(sized(60.0)).on_press(Msg::Dismiss);
        let snackbar = Element::container(SNACK)
            .layout(sized(300.0))
            .on_hover(Msg::Hovered)
            .child(action);
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .child(Element::container("page").layout(sized(300.0)).on_press(Msg::Show))
            .with_children(self.shown.then_some(snackbar))
    }
}

#[test]
fn a_paused_timer_keeps_its_remaining_time() {
    let mut ui = Harness::new(Snackbar::default());
    ui.send(Msg::Show);
    ui.advance(1000);
    ui.send(Msg::Pause);
    ui.advance(10_000);
    assert!(ui.app().shown, "paused for 10 s with 3 s left: still shown");
    assert_eq!(ui.runtime().next_timer_ms(), None, "a paused timer wakes no window");
    ui.send(Msg::Resume);
    ui.advance(2999);
    assert!(ui.app().shown);
    ui.advance(1);
    assert!(!ui.app().shown, "hidden 3 s after it was resumed");
    assert_eq!(ui.app().hidden, 1);
}

#[test]
fn a_timer_set_again_starts_over_and_a_cancelled_one_never_fires() {
    let mut ui = Harness::new(Snackbar::default());
    ui.send(Msg::Show);
    ui.advance(3000);
    ui.send(Msg::Show);
    ui.advance(3000);
    assert!(ui.app().shown, "the second show replaced the first timer");
    ui.advance(1000);
    assert_eq!(ui.app().hidden, 1, "one timer, one hide");
    ui.send(Msg::Show);
    ui.send(Msg::Dismiss);
    ui.advance(10_000);
    assert_eq!(ui.app().hidden, 1, "a cancelled timer sends nothing");
}

#[test]
fn the_pointer_over_a_snackbar_pauses_its_timer() {
    let mut ui = Harness::new(Snackbar::default());
    ui.send(Msg::Show);
    ui.advance(1000);
    ui.hover(SNACK).unwrap();
    ui.hover("action").unwrap();
    ui.hover(SNACK).unwrap();
    assert_eq!(
        ui.app().hovers,
        [true],
        "moving between the snackbar and its action says nothing"
    );
    ui.advance(10_000);
    assert!(ui.app().shown, "the pointer over it keeps it");
    ui.hover("page").unwrap();
    assert_eq!(ui.app().hovers, [true, false]);
    ui.advance(2999);
    assert!(ui.app().shown);
    ui.advance(1);
    assert!(!ui.app().shown, "hidden 3 s after the pointer left it");
    ui.send(Msg::Show);
    ui.hover("action").unwrap();
    ui.pointer_leave();
    assert_eq!(
        ui.app().hovers,
        [true, false, true, false],
        "leaving the window leaves it too"
    );
    assert!(ui.failures().unwrap().is_empty());
}
