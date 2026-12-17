//! Level 1 hot reload: run under `dx serve --hotpatch -p zelazo-example-hotpatch --features hotpatch`, change the
//! text or the layout in `view` below, save, and the window shows the change without losing the count. The whole
//! application lives in this one file, as subsecond patches only the crate of `main`.

#![expect(clippy::print_stderr, reason = "a command line tool prints its errors")]

use std::process::ExitCode;

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_protocol::Server;
use zelazo_shell::{WindowOptions, run_app};
use zelazo_widgets::{button, column, muted};

#[derive(Default)]
struct Counter {
    count: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Add,
}

impl App for Counter {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Add => self.count += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "page",
            Space::Md,
            [
                muted("count", format!("pressed {} times", self.count)),
                button(cx, "add", "Add one").on_press(Msg::Add),
            ],
        )
    }
}

fn main() -> ExitCode {
    let after = |flag: &str| std::env::args().skip_while(|arg| arg != flag).nth(1);
    if let Some(path) = after("--png") {
        let mut harness = zelazo_test::Harness::new(Counter::default()).size(360, 200).still();
        return match harness.save_png(std::path::Path::new(&path)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("error: {error}");
                ExitCode::FAILURE
            }
        };
    }
    let control = after("--control");
    let options = WindowOptions {
        title: "zelazo hotpatch".to_owned(),
        control: match control
            .map(|value| zelazo_protocol::Endpoint::parse(value.as_ref()))
            .transpose()
        {
            Ok(endpoint) => endpoint.map(zelazo_shell::Control::Socket),
            Err(error) => {
                eprintln!("error: --control: {error}");
                return ExitCode::FAILURE;
            }
        },
        ..WindowOptions::default()
    };
    match run_app(Counter::default(), options, |harness| {
        Server::new(harness.size(360, 200))
    }) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
