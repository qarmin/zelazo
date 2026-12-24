//! A name given again inside the task that has it.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{button, column};

#[derive(Default)]
struct Loader {
    loaded: u32,
}

#[derive(Clone, Copy, Debug)]
enum Msg {
    NamedTwice,
    CancelledFirst,
    Loaded,
}

impl App for Loader {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let load = || Task::run(|| Msg::Loaded);
        match msg {
            Msg::NamedTwice => load().named("load").named("load"),
            Msg::CancelledFirst => Task::batch([Task::cancel("load"), load()]).named("load"),
            Msg::Loaded => {
                self.loaded += 1;
                Task::none()
            }
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let twice = button(cx, "twice", "Twice").on_press(Msg::NamedTwice);
        let cancelled = button(cx, "cancelled", "Cancelled").on_press(Msg::CancelledFirst);
        column(cx, "root", Space::Md, [twice, cancelled])
    }
}

#[test]
fn a_task_does_not_cancel_itself_by_its_own_name() {
    for key in ["twice", "cancelled"] {
        let mut h = Harness::new(Loader::default());
        h.click(key).unwrap();
        h.settle();
        assert_eq!(h.app().loaded, 1, "{key}");
    }
}
