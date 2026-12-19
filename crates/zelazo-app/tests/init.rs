use zelazo_app::{App, Element, Runtime, Task, ViewCx};

#[derive(Default)]
struct Starter {
    opened: Vec<String>,
}

#[derive(Clone, Debug)]
enum Msg {
    Opened(String),
}

impl App for Starter {
    type Msg = Msg;

    fn init(&mut self) -> Task<Msg> {
        Task::run(|| Msg::Opened("from the command line".to_owned()))
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let Msg::Opened(name) = msg;
        self.opened.push(name);
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        Element::container("root")
    }
}

#[test]
fn the_task_of_init_runs_at_start() {
    let mut runtime = Runtime::with_inline_executor(Starter::default());
    runtime.pump();
    assert_eq!(runtime.app().opened, ["from the command line"]);
}
