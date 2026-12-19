use zelazo_app::{App, Element, Runtime, Task, ViewCx};

#[derive(Default)]
struct Asker {
    asked_again: u32,
}

#[derive(Clone, Debug)]
enum Msg {
    FocusBack,
}

impl App for Asker {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) -> Task<Msg> {
        self.asked_again += 1;
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        Element::container("root")
    }

    fn window_focused(&self, focused: bool) -> Option<Msg> {
        focused.then_some(Msg::FocusBack)
    }
}

#[test]
fn the_application_hears_when_its_window_gets_the_focus_back() {
    let mut runtime = Runtime::with_inline_executor(Asker::default());
    assert!(!runtime.set_window_focused(false));
    assert!(runtime.set_window_focused(true));
    assert_eq!(runtime.app().asked_again, 1);
}
