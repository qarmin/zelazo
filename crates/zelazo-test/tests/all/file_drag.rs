use std::path::PathBuf;

use zelazo_app::{App, DragAction, DragOutcome, Element, FileDrag, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{button, column};

#[derive(Clone, Debug)]
enum Msg {
    Drag,
    Ended(DragOutcome),
}

#[derive(Default)]
struct Files {
    ended: Vec<DragOutcome>,
}

impl App for Files {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Drag => Task::start_file_drag(
                ["/home/a.txt", "/home/b"],
                [DragAction::Move, DragAction::Copy],
                Msg::Ended,
            ),
            Msg::Ended(outcome) => {
                self.ended.push(outcome);
                Task::none()
            }
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(cx, "root", Space::Md, [button(cx, "drag", "Drag").on_press(Msg::Drag)])
    }
}

#[test]
fn a_drag_out_waits_for_the_receiver_and_its_answer_comes_back_as_a_message() {
    let mut h = Harness::new(Files::default()).size(200, 100);
    assert_eq!(h.finish_file_drag(DragOutcome::Cancelled), None, "nothing dragged yet");
    h.click("drag").unwrap();
    h.settle();
    assert!(h.app().ended.is_empty(), "the drag lasts until the receiver answers");
    let dragged = h.finish_file_drag(DragOutcome::Dropped(DragAction::Move)).unwrap();
    assert_eq!(
        dragged,
        FileDrag {
            files: vec![PathBuf::from("/home/a.txt"), PathBuf::from("/home/b")],
            actions: vec![DragAction::Move, DragAction::Copy],
        }
    );
    assert_eq!(dragged.preferred(), DragAction::Move);
    assert_eq!(h.app().ended, [DragOutcome::Dropped(DragAction::Move)]);
}

#[test]
fn a_second_drag_ends_the_one_still_waiting_as_cancelled() {
    let mut h = Harness::new(Files::default()).size(200, 100);
    h.click("drag").unwrap();
    h.click("drag").unwrap();
    h.settle();
    assert_eq!(h.app().ended, [DragOutcome::Cancelled]);
    h.finish_file_drag(DragOutcome::Dropped(DragAction::Copy)).unwrap();
    assert_eq!(
        h.app().ended,
        [DragOutcome::Cancelled, DragOutcome::Dropped(DragAction::Copy)]
    );
}
