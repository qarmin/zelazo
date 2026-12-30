//! Tells of a window whose application keeps its thread and does not come back: a lock another thread holds, an endless
//! loop. The window cannot tell it itself, and the line about a slow frame comes only when the frame is done.

use std::time::Duration;

use zelazo_app::{RunningWork, Work, WorkMonitor};

/// So long nobody waits for an answer without wondering; told again each time the wait has doubled.
const FIRST: Duration = Duration::from_secs(2);

/// Watches until it is dropped.
pub(crate) struct StandStill(WorkMonitor);

impl StandStill {
    pub(crate) fn watch(monitor: WorkMonitor, say: impl Fn(&str) + Send + 'static) -> Self {
        let watched = monitor.clone();
        let spawned = std::thread::Builder::new()
            .name("zelazo-watch".to_owned())
            .spawn(move || look_after(&watched, FIRST, |running| say(&told(running))));
        if let Err(error) = spawned {
            log::debug!(target: "zelazo", "nobody watches whether the window stands still: {error}");
        }
        Self(monitor)
    }
}

impl Drop for StandStill {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// Wakes once in `first` while the application is called at all, and never while the window rests.
fn look_after(monitor: &WorkMonitor, first: Duration, tell: impl Fn(&RunningWork)) {
    while monitor.wait_for_work() {
        let (mut call, mut due) = (0, first);
        while let Some(running) = monitor.running() {
            if running.call != call {
                (call, due) = (running.call, first);
            }
            let lasts = running.lasts();
            if lasts >= due {
                tell(&running);
                due *= 2;
            }
            std::thread::sleep(due.saturating_sub(lasts).min(first));
        }
    }
}

/// Where Yama (on by default in Ubuntu) says who may look into a process.
const PTRACE_SCOPE: &str = "/proc/sys/kernel/yama/ptrace_scope";

/// Any scope but 0 lets a debugger that did not start the process in only as root.
fn debugger(scope: Option<&str>) -> &'static str {
    match scope.map(str::trim) {
        None | Some("0") => "gdb",
        Some(_) => "sudo gdb",
    }
}

fn told(running: &RunningWork) -> String {
    let advice = match running.work {
        Work::Update { .. } => {
            "do the work in Task::run and take its result as a message, and wait there for no lock and no thread"
        }
        Work::View => "the view only reads the state: it waits for no lock, no file and no thread",
    };
    let trace = if cfg!(target_os = "linux") {
        let scope = std::fs::read_to_string(PTRACE_SCOPE).ok();
        format!(
            "; `{} -p {} -batch -ex bt` shows where it is",
            debugger(scope.as_deref()),
            std::process::id()
        )
    } else {
        String::new()
    };
    format!(
        "the window stands still: {} has not come back for {:.0} s; {advice}{trace}",
        running.work,
        running.lasts().as_secs_f64()
    )
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use zelazo_app::{App, Clock, Element, InlineExecutor, Runtime, Task, ViewCx};

    use super::*;

    const SHORT: Duration = Duration::from_millis(20);

    /// Its update waits for the test.
    struct Stuck(mpsc::Receiver<()>);

    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        Load,
        Quick,
    }

    impl App for Stuck {
        type Msg = Msg;

        fn update(&mut self, msg: Msg) -> Task<Msg> {
            if msg == Msg::Load {
                self.0.recv().expect("the test lets go");
            }
            Task::none()
        }

        fn view(&self, _cx: &ViewCx) -> Element<Msg> {
            Element::container("root")
        }
    }

    #[test]
    fn the_debugger_named_may_look_into_the_process() {
        assert_eq!((debugger(None), debugger(Some("0\n"))), ("gdb", "gdb"));
        assert_eq!(debugger(Some("1\n")), "sudo gdb");
    }

    #[test]
    fn an_update_that_does_not_come_back_is_told_of_while_it_runs_and_a_quick_one_is_not() {
        let monitor = WorkMonitor::default();
        let (tell, heard) = mpsc::channel();
        let watched = monitor.clone();
        let watcher = std::thread::spawn(move || {
            look_after(&watched, SHORT, |running| {
                tell.send(told(running)).expect("the test listens");
            });
        });
        let (let_go, held) = mpsc::channel();
        let window = std::thread::spawn({
            let monitor = monitor.clone();
            move || {
                let mut runtime = Runtime::new(Stuck(held), Box::new(InlineExecutor::default()), Clock::default());
                runtime.monitor_work(Some(monitor));
                runtime.send(Msg::Quick);
                runtime.send(Msg::Load);
            }
        });
        let line = heard.recv().expect("the watcher runs");
        assert!(
            line.starts_with("the window stands still: `update` for Load (sent directly) has not come back"),
            "{line}"
        );
        assert!(heard.recv().is_ok(), "told again while it goes on");
        let_go.send(()).expect("the update waits");
        window.join().expect("no panic");
        monitor.close();
        watcher.join().expect("no panic");
        assert!(heard.try_iter().all(|line| line.contains("Load")));
    }
}
