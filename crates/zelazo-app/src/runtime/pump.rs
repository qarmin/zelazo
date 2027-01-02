//! Messages applied to the application: from tasks, the inbox and events, and the effects their updates ask for.

use std::time::Duration;

use web_time::Instant;
use zelazo_ir::{Code, Diagnostic};
use zelazo_theme::ThemeChoice;

use super::{App, PictureAnswer, Runtime};
use crate::{
    Task, Typed, UpdateRecord, WebUrl,
    inbox::Inbox,
    log::{Source, debug_up_to},
    recent::{RecentMessage, message_name},
    task::{Answer, Effect, Ticket},
    timer::{self, Timer, TimerClock},
    work_monitor::Work,
};

/// Longest chain of tasks that start tasks that `settle` follows before it gives up, so a loop cannot hang a test.
const MAX_SETTLE_ROUNDS: usize = 10_000;

/// Task results applied in one pump: how many, and the last theme they asked for.
#[derive(Default)]
pub(super) struct Delivered {
    pub(super) count: usize,
    /// Of them, updates that returned `Task::keep_view` and asked for no theme.
    pub(super) kept: usize,
    pub(super) theme: Option<ThemeChoice>,
}

impl Delivered {
    pub(super) fn add(&mut self, theme: Option<ThemeChoice>, kept_view: bool) {
        self.count += 1;
        if theme.is_some() {
            self.theme = theme;
        } else if kept_view {
            self.kept += 1;
        }
    }
}

/// How much of a message's `Debug` a report of `W-APP-007` and a written session show: a message may carry a listing of 100k entries.
const SHOWN_MESSAGE_CHARS: usize = 120;

fn short_debug(msg: &impl std::fmt::Debug) -> String {
    debug_up_to(msg, SHOWN_MESSAGE_CHARS)
}

impl<A: App> Runtime<A> {
    /// Delivers what is sent to `inbox` from now on with every `pump`, before the results of tasks.
    pub fn listen(&mut self, inbox: &Inbox<A::Msg>) {
        self.inbox = inbox.clone();
    }

    /// The inbox this runtime listens to, for a window to wake on and for threads of the application to send to: one
    /// is made with the runtime, so no inbox has to exist before `run_app` (take it in its `prepare` closure).
    pub fn inbox(&self) -> &Inbox<A::Msg> {
        &self.inbox
    }

    /// Applies the results of finished tasks, in the order the executor reports them; returns how many messages that was.
    pub fn pump(&mut self) -> usize {
        // A view waiting for its time (a delayed tooltip) is built again then; it counts like a delivered message,
        // so whoever pumps knows the view changed.
        let now = self.clock.now_ms();
        let woke = self.wakes_ms().is_some_and(|due| due <= now) || self.other_windows_due(now);
        if woke {
            if let Some((cause, key)) = self.cx.stale_input(&self.ui) {
                self.view_builds.next_is_for(cause, key);
            }
            self.rebuild();
        }
        let mut applied = self.fire_timers() + usize::from(woke);
        // Results that arrive together are shown together: no event can reach a view built between them.
        let mut delivered = Delivered::default();
        // Taken after the poll, so what a finished stream sent comes before its last message.
        let finished = self.executor.poll();
        for answer in self.inbox.take() {
            // Asked only now: a message delivered just before may have cancelled the task.
            let Some(msg) = answer.wanted() else { continue };
            let theme = self.update_only(msg, Source::Inbox);
            delivered.add(theme, self.kept_view);
        }
        for completed in finished {
            match completed {
                Ok(answer) => {
                    let Some(msg) = answer.wanted() else { continue };
                    let theme = self.update_only(msg, Source::Task);
                    delivered.add(theme, self.kept_view);
                }
                Err(panic) => {
                    let message = format!(
                        "a background task panicked and its result was dropped: {}",
                        panic.message
                    );
                    self.task_diagnostics.push(
                        Diagnostic::new(Code::TaskPanicked, message)
                            .hint("catch the failure inside the task and return a message that carries it"),
                    );
                }
            }
        }
        applied += delivered.count;
        self.show_delivered(delivered);
        applied
    }

    /// Builds the view once for updates applied together; whether any of them may have changed it.
    pub(super) fn show_delivered(&mut self, delivered: Delivered) -> bool {
        let changed = delivered.count > delivered.kept;
        if changed {
            self.show(delivered.theme);
        } else if delivered.count > 0 {
            self.keep_view();
        }
        changed
    }

    /// Whether no task given to the executor is still at work.
    pub fn tasks_done(&self) -> bool {
        self.executor.pending() == 0
    }

    /// Pumps until no task is left or `timeout` runs out; returns how many task messages were applied.
    pub fn settle(&mut self, timeout: Duration) -> usize {
        let deadline = Instant::now() + timeout;
        let mut applied = 0;
        for _ in 0..MAX_SETTLE_ROUNDS {
            // Read before pumping: a job that finishes in between has sent its result before leaving the count, so
            // nothing is left behind when the count was already zero.
            let pending_before = self.executor.pending();
            let round = self.pump();
            applied += round;
            if pending_before == 0 && round == 0 {
                break;
            }
            if self.executor.pending() > 0
                && !self
                    .executor
                    .wait_idle(deadline.saturating_duration_since(Instant::now()))
            {
                break;
            }
        }
        applied
    }

    pub(super) fn apply(&mut self, msg: A::Msg, source: Source) {
        let theme = self.update_only(msg, source);
        self.show(theme);
    }

    /// Like `apply`, but an update that returned `Task::keep_view` leaves the view as it is.
    pub(super) fn apply_keeping(&mut self, msg: A::Msg, source: Source) {
        let theme = self.update_only(msg, source);
        if self.kept_view && theme.is_none() {
            self.keep_view();
        } else {
            self.show(theme);
        }
    }

    pub(super) fn show(&mut self, theme: Option<ThemeChoice>) {
        match theme {
            Some(theme) => self.set_theme_choice(theme),
            None => self.rebuild(),
        }
    }

    /// Updates the application without building its view; returns the theme an effect asked for.
    pub(super) fn update_only(&mut self, msg: A::Msg, source: Source) -> Option<ThemeChoice> {
        self.updates += 1;
        self.kept_view = false;
        let name = message_name(&msg);
        if self.keep_log {
            self.log.push(self.clock.now_ms(), source.clone(), msg.clone());
        }
        let shown = (self.kept_check.is_some() || self.update_records.is_some()).then(|| short_debug(&msg));
        let started = Instant::now();
        let running = self.monitor.as_ref().map(|monitor| {
            monitor.begin(Work::Update {
                message: name.clone(),
                source: source.clone(),
            })
        });
        let task = crate::hot::update(&mut self.app, msg);
        let theme = self.run_task(task);
        drop(running);
        let us = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
        self.update_costs.add(us, &name, &source);
        if let (Some(records), Some(shown)) = (&mut self.update_records, &shown) {
            records.push(UpdateRecord {
                began: started,
                message: name.clone(),
                shown: shown.clone(),
                source: source.clone(),
                us,
            });
        }
        self.renames.note(&source, &name);
        if !self.kept_view || theme.is_some() {
            let update = self.updates;
            self.recent.push(RecentMessage { update, name, source });
        }
        if self.kept_view
            && let (Some(kept), Some(shown)) = (&mut self.kept_check, shown)
        {
            kept.messages.push(shown);
        }
        theme
    }

    /// Runs what a task asks for: its effects at once, its jobs on the executor; returns the theme an effect asked for.
    pub(super) fn run_task(&mut self, task: Task<A::Msg>) -> Option<ThemeChoice> {
        self.run_task_of(None, task)
    }

    /// `run_task` for the inside of a named task: its answers go with its ticket.
    fn run_task_of(&mut self, ticket: Option<&Ticket>, task: Task<A::Msg>) -> Option<ThemeChoice> {
        let (jobs, effects) = task.into_parts();
        let mut theme = None;
        for effect in effects {
            match effect {
                Effect::CopyToClipboard(text) => self.platform.set_clipboard_text(&text),
                Effect::ReadClipboard(answer) => {
                    let text = self.platform.read_clipboard_text();
                    self.spawn(ticket, move || answer(text.wait()));
                }
                Effect::SetPrimarySelection(text) => self.platform.set_primary_selection(&text),
                Effect::ReadPrimarySelection(answer) => {
                    let text = self.platform.read_primary_selection();
                    self.spawn(ticket, move || answer(text.wait()));
                }
                Effect::CopyFilesToClipboard(files) => self.platform.set_clipboard_files(&files),
                Effect::CopyDataToClipboard(formats) => self.platform.set_clipboard_data(&formats),
                Effect::ReadClipboardData(wanted, answer) => {
                    let data = self.platform.read_clipboard_data(&wanted);
                    self.spawn(ticket, move || answer(data.wait()));
                }
                Effect::ReadClipboardFiles(answer) => {
                    let files = self.platform.read_clipboard_files();
                    self.spawn(ticket, move || answer(files.wait()));
                }
                Effect::After { delay_ms, msg, name } => {
                    let clock = TimerClock::Due(self.clock.now_ms().saturating_add(delay_ms));
                    timer::set(
                        &mut self.timers,
                        Timer {
                            name,
                            clock,
                            msg,
                            ticket: ticket.cloned(),
                        },
                    );
                }
                Effect::Timer(name, control) => timer::control(&mut self.timers, &name, control, self.clock.now_ms()),
                Effect::SetTheme(next) => theme = Some(*next),
                Effect::Typed(typed) => {
                    // The node of the first of two requests in a row may be gone by the time the view is built.
                    if let (Typed::Focus(_), Some(Typed::Focus(_))) = (&typed, self.typed.back()) {
                        self.typed.pop_back();
                    }
                    self.typed.push_back(typed);
                }
                Effect::WindowPicture(answer) => self.pictures.push(PictureAnswer {
                    answer,
                    ticket: ticket.cloned(),
                }),
                Effect::SetTitle(title) => self.title = Some(title),
                Effect::Quit => self.quit = true,
                Effect::SetZoom(factor) => self.zoom = Some(factor),
                Effect::Window(request) => self.window_requests.push(request),
                Effect::Notify { title, body } => self.platform.notify(&title, &body),
                Effect::PlaySound(sound) => self.platform.play_sound(sound),
                Effect::Haptic(haptic) => self.platform.haptic(haptic),
                Effect::ShareText(text) => self.platform.share_text(&text),
                Effect::OpenUrl(url) => match WebUrl::parse(&url) {
                    Ok(url) => self.platform.open_url(&url),
                    Err(error) => self.report(Diagnostic::new(Code::UnsafeUrl, error.to_string())),
                },
                Effect::Stream(work) => {
                    let sender = self.inbox.sender_of(ticket.cloned());
                    self.spawn(ticket, move || work(sender));
                }
                Effect::KeepView => self.kept_view = true,
                Effect::Named(name, task) => {
                    let ticket = self.named.begin(name, ticket.cloned());
                    timer::forget_cancelled(&mut self.timers);
                    theme = self.run_task_of(Some(&ticket), *task).or(theme);
                }
                Effect::Cancel(name) => {
                    self.named.cancel(&name, ticket);
                    timer::forget_cancelled(&mut self.timers);
                }
                Effect::StartFileDrag(drag, answer) => {
                    let sender = self.inbox.sender_of(ticket.cloned());
                    self.platform
                        .start_file_drag(drag, Box::new(move |outcome| sender.send(answer(outcome))));
                }
            }
        }
        for job in jobs {
            self.spawn(ticket, job);
        }
        theme
    }

    fn spawn(&mut self, ticket: Option<&Ticket>, work: impl FnOnce() -> A::Msg + Send + 'static) {
        let ticket = ticket.cloned();
        self.executor.spawn(Box::new(move || Answer::of(work, ticket)));
    }
}
