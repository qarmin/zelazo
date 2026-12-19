use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::button;

#[derive(Clone, Debug)]
enum Msg {
    Open,
    Same,
}

struct Explorer;

impl App for Explorer {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open => Task::set_title("/home/user"),
            Msg::Same => Task::none(),
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        button(cx, "open", "Open").on_press(Msg::Open)
    }
}

#[test]
fn an_update_sets_the_window_title_once_and_the_window_takes_it() {
    let mut h = Harness::new(Explorer);
    assert_eq!(h.take_title(), None);
    h.click("open").unwrap();
    assert_eq!(h.take_title().as_deref(), Some("/home/user"));
    assert_eq!(h.take_title(), None);
    h.runtime_mut().send(Msg::Same);
    assert_eq!(h.take_title(), None);
}

#[test]
fn a_window_taking_the_title_after_every_frame_does_not_ask_for_another() {
    let mut h = Harness::new(Explorer).incremental();
    h.take_damage().unwrap();
    assert!(!h.needs_frame());
    assert_eq!(h.take_title(), None);
    assert_eq!(h.take_zoom(), None);
    assert!(!h.needs_frame(), "an idle window built frames without end");
}
