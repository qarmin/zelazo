//! A window that closes itself while a task of its goes on, for `tools/quit_e2e.py`: the window has to go at once, the
//! process once the task is done.

use std::{process::ExitCode, time::Duration};

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_protocol::Server;
use zelazo_shell::{WindowOptions, run_app};
use zelazo_widgets::label;

const SHOWN: Duration = Duration::from_secs(2);
const TASK: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug)]
enum Msg {
    Leave,
    TaskDone,
}

struct Probe;

impl App for Probe {
    type Msg = Msg;

    fn init(&mut self) -> Task<Msg> {
        Task::batch([
            Task::run(|| {
                std::thread::sleep(TASK);
                Msg::TaskDone
            }),
            Task::after(SHOWN, Msg::Leave),
        ])
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Leave => Task::quit(),
            Msg::TaskDone => Task::none(),
        }
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        label("text", "This window closes itself")
    }
}

fn main() -> ExitCode {
    let options = WindowOptions {
        title: "zelazo quit probe".to_owned(),
        ..WindowOptions::default()
    };
    match run_app(Probe, options, Server::new) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error}");
            ExitCode::FAILURE
        }
    }
}
