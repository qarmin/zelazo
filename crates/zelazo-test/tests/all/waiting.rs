use std::sync::mpsc;
use std::time::Duration;

use zelazo_app::{App, Element, Inbox, Space, Task, ViewCx};
use zelazo_ir::Token;
use zelazo_ir::tokens::color;
use zelazo_test::Harness;
use zelazo_widgets::{button, column};

#[derive(Clone, Debug)]
enum Msg {
    Arrived(u32),
}

#[derive(Default)]
struct Watcher {
    heard: Vec<u32>,
}

impl App for Watcher {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let Msg::Arrived(number) = msg;
        self.heard.push(number);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "root",
            Space::Md,
            [button(cx, "ok", "Ok").on_press(Msg::Arrived(0))],
        )
    }
}

#[test]
fn wait_until_hears_another_thread_and_gives_up_after_the_timeout() {
    let inbox = Inbox::new();
    let mut ui = Harness::new(Watcher::default()).size(200, 100).listen(&inbox);
    let sender = inbox;
    let (ready, go) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        go.recv().unwrap();
        sender.send(Msg::Arrived(7));
    });
    ready.send(()).unwrap();
    assert!(ui.wait_until(Duration::from_secs(5), |app| app.heard == [7]));
    assert!(!ui.wait_until(Duration::from_millis(30), |app| app.heard.len() == 2));
}

#[test]
fn a_hover_over_a_node_that_does_nothing_leaves_every_pixel_alone() {
    let mut ui = Harness::new(Watcher::default()).size(200, 100);
    ui.assert_no_visual_change(|ui| ui.hover(zelazo_test::Selector::Point(190.0, 90.0)).unwrap());
}

#[test]
#[should_panic(expected = "the input changed")]
fn a_hover_that_lights_a_button_is_a_visual_change() {
    let mut ui = Harness::new(Watcher::default()).size(200, 100);
    ui.assert_no_visual_change(|ui| {
        ui.hover("ok").unwrap();
        ui.advance(500);
    });
}

#[test]
fn a_node_that_only_listens_to_the_wheel_is_not_lit_by_the_pointer() {
    struct Scrolled;
    impl App for Scrolled {
        type Msg = Msg;
        fn update(&mut self, _: Msg) -> Task<Msg> {
            Task::none()
        }
        fn view(&self, cx: &ViewCx) -> Element<Msg> {
            column(cx, "list", Space::Md, [])
                .map_node(|mut node| {
                    node.style.fill = Some(Token::new(color::SURFACE));
                    node
                })
                .on_scroll(|_, _| Msg::Arrived(0))
        }
    }
    let mut ui = Harness::new(Scrolled).size(200, 100);
    ui.assert_no_visual_change(|ui| {
        ui.hover("list").unwrap();
        ui.advance(500);
    });
}
