//! `Harness::slow_frames`: a frame over its budget with the stage to blame. The sleeps are far longer than anything
//! else a frame does, so a busy machine changes no answer.

use std::time::Duration;

use zelazo_app::{App, BuildCause, Element, Source, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_test::{FrameEnd, Harness, Stage};

const SLEEP: Duration = Duration::from_millis(300);
const BUDGET_US: u64 = 250_000;

#[derive(Default)]
struct Sleepy {
    view_sleeps: bool,
    reads_size: bool,
    shown: u32,
}

#[derive(Clone, Debug)]
enum Msg {
    SleepInUpdate,
    SleepInView,
    SleepAndKeep,
    ReadSize,
    Show,
}

impl App for Sleepy {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.view_sleeps = false;
        match msg {
            Msg::SleepInUpdate => {
                std::thread::sleep(SLEEP);
                self.shown += 1;
            }
            Msg::SleepInView => self.view_sleeps = true,
            Msg::SleepAndKeep => {
                std::thread::sleep(SLEEP);
                return Task::keep_view();
            }
            Msg::ReadSize => self.reads_size = true,
            Msg::Show => self.shown += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        if self.view_sleeps {
            std::thread::sleep(SLEEP);
        }
        let width = if self.reads_size {
            cx.size("box").map_or(10.0, |size| size.width / 2.0)
        } else {
            f32::from(self.view_sleeps) + self.shown as f32
        };
        let sized = LayoutStyle {
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(20.0),
            },
            ..LayoutStyle::default()
        };
        let rows = (0..40).map(|row| Element::container(format!("row-{row}")).layout(sized.clone()));
        Element::container("root").child(Element::container("box").with_children(rows))
    }
}

fn harness() -> Harness<Sleepy> {
    let mut ui = Harness::new(Sleepy::default()).size(400, 300);
    ui.set_frame_budget_us(BUDGET_US);
    ui.frame().expect("a first frame");
    ui.take_slow_frames();
    ui
}

#[test]
fn a_slow_update_and_a_slow_view_are_told_apart_and_a_quick_frame_is_not_told() {
    let mut ui = harness();
    ui.send(Msg::Show);
    ui.frame().unwrap();
    assert_eq!((ui.slow_frames().frames, ui.slow_frames().over_budget), (1, 0));
    ui.send(Msg::SleepInUpdate);
    ui.frame().unwrap();
    ui.send(Msg::SleepInView);
    ui.frame().unwrap();
    let found = ui.take_slow_frames();
    assert_eq!((found.frames, found.over_budget, found.budget_us), (3, 2, BUDGET_US));
    let update = found.slowest.iter().find(|frame| frame.blame == Stage::Update).unwrap();
    let slowest = update.slowest_update.as_ref().unwrap();
    assert_eq!(
        (slowest.message.as_str(), &slowest.source),
        ("SleepInUpdate", &Source::Direct)
    );
    let view = found.slowest.iter().find(|frame| frame.blame == Stage::View).unwrap();
    assert!(
        view.message.contains("41 in `box`") || view.message.contains("40 in"),
        "{view}"
    );
    assert_eq!(ui.slow_frames().frames, 0, "counted anew");
}

#[test]
fn a_view_built_again_for_a_size_it_reads_says_so() {
    let mut ui = harness();
    ui.send(Msg::ReadSize);
    ui.frame().unwrap();
    let told = ui.explain_frame(None, FrameEnd::Shown).unwrap();
    assert!(
        told.views
            .iter()
            .any(|build| build.cause == BuildCause::Size && build.key == Some("box".into())),
        "{told:?}"
    );
}

#[test]
fn a_slow_message_that_kept_the_view_is_told_without_a_frame() {
    let mut ui = harness();
    ui.send(Msg::SleepAndKeep);
    let told = ui.count_updates_without_frame(BUDGET_US).unwrap();
    assert_eq!((told.end, told.blame), (FrameEnd::NoFrame, Stage::Update));
    assert!(told.message.contains("SleepAndKeep"), "{told}");
    assert!(
        told.message.starts_with("messages that brought no frame took"),
        "{told}"
    );
    assert!(ui.count_updates_without_frame(BUDGET_US).is_none(), "told once");
    assert_eq!(ui.slow_frames().slowest.len(), 1);
}

#[test]
fn what_the_checks_of_a_harness_cost_is_no_cost_of_the_application() {
    let mut ui = harness();
    ui.send(Msg::SleepInView);
    ui.frame().unwrap();
    let stages = ui.stages();
    // The check that a view repeats builds it again after the frame, sleeping as long.
    let sleep = u64::try_from(SLEEP.as_micros()).unwrap();
    assert!((sleep..sleep * 2).contains(&stages.view_us), "{stages:?}");
}

#[test]
fn a_window_counts_all_it_did_for_a_frame_and_nothing_for_one_shown_again() {
    let mut ui = harness();
    ui.count_frames_by_window();
    ui.send(Msg::SleepInUpdate);
    ui.frame().unwrap();
    ui.send(Msg::Show);
    ui.frame().unwrap();
    assert_eq!(ui.slow_frames().frames, 0, "the window has not shown it");
    let causes = ui.frame_causes().clone();
    assert!(ui.count_frame(None, FrameEnd::Shown, causes.clone()) > BUDGET_US);
    let told = ui.explain_frame(None, FrameEnd::Shown).unwrap();
    assert_eq!((told.updates, told.blame), (2, Stage::Update), "{told}");
    assert_eq!(ui.count_frame(None, FrameEnd::Shown, causes), 0);
}

struct Follows;

impl App for Follows {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let focused = cx.focused().map_or_else(String::new, |focused| focused.key.to_string());
        let buttons = (0..30).map(|index| {
            Element::new(format!("button-{index}"), zelazo_ir::Role::Button)
                .named("Press")
                .width(60.0)
                .height(20.0)
                .on_press(())
        });
        Element::container("root")
            .layout(LayoutStyle {
                wrap: true,
                ..LayoutStyle::default()
            })
            .child(Element::text("focused", focused))
            .with_children(buttons)
    }
}

/// The explorer goes round a new screen with Tab, thirty presses without a frame between them.
#[test]
fn what_the_explorer_does_between_frames_is_no_cost_of_a_frame() {
    let mut ui = Harness::new(Follows).size(400, 300);
    ui.set_frame_budget_us(0);
    ui.explore(&zelazo_test::Explore::new(1).steps(3)).expect("no problem");
    let found = ui.take_slow_frames();
    assert!(!found.slowest.is_empty());
    let most = found
        .slowest
        .iter()
        .map(|frame| frame.views.iter().map(|build| build.count).sum::<u64>())
        .max();
    assert!(most < Some(8), "{found:?}");
}
