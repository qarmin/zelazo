//! An application that lives in the tray: closing its window hides it and the job goes on. The tray's icon opens the window
//! again and its menu drives the job, the button in the taskbar shows how far the job is and how many ended unseen, and the end
//! of a job is a notification with a sound.

mod cli;

use std::time::Duration;

pub use cli::{USAGE, run};
use zelazo_app::{
    App, Element, Sound, Space, Task, TaskbarProgress, Tray, TrayItem, ViewCx, WindowRequest, WindowState,
};
pub use zelazo_shell::cli::CliError;
use zelazo_widgets::{button, column, heading, muted, progress_bar, row};

pub const NAME: &str = "zelazo background job";
const STEPS: u8 = 20;
const STEP: Duration = Duration::from_millis(100);
const TICK: &str = "tick";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Start,
    Pause,
    Tick,
    Hide,
    Show,
    /// The window got the focus or lost it; a user who looks at it has seen the ended jobs.
    Focused(bool),
    Quit,
}

#[derive(Default)]
pub struct BackgroundJob {
    step: u8,
    running: bool,
    focused: bool,
    unseen: u32,
}

impl BackgroundJob {
    fn done(&self) -> f32 {
        f32::from(self.step) / f32::from(STEPS)
    }

    fn status(&self) -> String {
        let percent = u32::from(self.step) * 100 / u32::from(STEPS);
        match (self.running, self.step) {
            (true, _) => format!("Working: {percent}%"),
            (false, 0) => "Nothing to do".to_owned(),
            (false, _) => format!("Paused at {percent}%"),
        }
    }

    fn go_on(&self) -> Task<Msg> {
        Task::batch([
            Task::timer(TICK, STEP, Msg::Tick),
            Task::window(WindowRequest::Progress(TaskbarProgress::Running(self.done()))),
        ])
    }

    fn finish(&mut self) -> Task<Msg> {
        (self.step, self.running) = (0, false);
        self.unseen += u32::from(!self.focused);
        Task::batch([
            Task::window(WindowRequest::Progress(TaskbarProgress::None)),
            Task::window(WindowRequest::Badge(Some(self.unseen))),
            Task::notify("The job is done", "Open the window from the tray to start another."),
            Task::play_sound(Sound::Complete),
        ])
    }
}

impl App for BackgroundJob {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Start => {
                self.running = true;
                self.go_on()
            }
            Msg::Pause => {
                self.running = false;
                Task::batch([
                    Task::cancel_timer(TICK),
                    Task::window(WindowRequest::Progress(TaskbarProgress::Paused(self.done()))),
                ])
            }
            Msg::Tick => {
                self.step += 1;
                if self.step < STEPS { self.go_on() } else { self.finish() }
            }
            Msg::Hide => {
                self.focused = false;
                Task::window(WindowRequest::Visible(false))
            }
            Msg::Show => Task::batch([
                Task::window(WindowRequest::Visible(true)),
                Task::window(WindowRequest::Focus),
            ]),
            Msg::Focused(false) => {
                self.focused = false;
                Task::none()
            }
            Msg::Focused(true) => {
                self.focused = true;
                self.unseen = 0;
                Task::window(WindowRequest::Badge(None))
            }
            Msg::Quit => Task::quit(),
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let start = button(cx, "start", "Start").disabled(self.running).on_press(Msg::Start);
        let pause = button(cx, "pause", "Pause")
            .disabled(!self.running)
            .on_press(Msg::Pause);
        column(
            cx,
            "page",
            Space::Md,
            [
                heading("status", self.status()),
                progress_bar("progress", "How far the job is", self.done()),
                row(cx, "buttons", Space::Sm, [start, pause]),
                muted("hint", "Closing the window leaves the job in the tray."),
            ],
        )
    }

    fn tray(&self) -> Option<Tray<Msg>> {
        let job = if self.running {
            TrayItem::action("tray-pause", "Pause", Msg::Pause)
        } else {
            TrayItem::action("tray-start", "Start", Msg::Start)
        };
        Some(
            Tray::new(format!("{NAME}\n{}", self.status()))
                .on_click(Msg::Show)
                .items([
                    TrayItem::action("tray-show", "Open", Msg::Show),
                    job,
                    TrayItem::Separator,
                    TrayItem::action("tray-quit", "Quit", Msg::Quit),
                ]),
        )
    }

    fn window_changed(&self, window: &WindowState) -> Option<Msg> {
        (window.focused != self.focused).then_some(Msg::Focused(window.focused))
    }

    fn close_requested(&self) -> Option<Msg> {
        Some(Msg::Hide)
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::TrayPress;
    use zelazo_test::Harness;

    use super::*;

    #[test]
    fn a_job_started_from_the_tray_ends_with_a_notification() {
        let mut h = Harness::new(BackgroundJob::default());
        h.set_window_focused(false);
        h.press_tray(&TrayPress::Item("tray-start".to_owned())).unwrap();
        assert_eq!(
            h.take_window_requests(),
            [WindowRequest::Progress(TaskbarProgress::Running(0.0))]
        );
        h.advance(STEP.as_millis() as u64 * u64::from(STEPS));
        assert_eq!(h.app().step, 0);
        assert!(h.take_window_requests().contains(&WindowRequest::Badge(Some(1))));
        h.assert_clean();
    }

    #[test]
    fn closing_hides_the_window_and_the_tray_shows_it_again() {
        let mut h = Harness::new(BackgroundJob::default());
        assert!(!h.runtime_mut().ask_to_close());
        assert_eq!(h.take_window_requests(), [WindowRequest::Visible(false)]);
        h.press_tray(&TrayPress::Click).unwrap();
        assert_eq!(
            h.take_window_requests(),
            [WindowRequest::Visible(true), WindowRequest::Focus]
        );
    }
}
