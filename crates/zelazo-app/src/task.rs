mod clipboard;
mod effect;
mod named;

use std::sync::Arc;

pub use effect::{Effect, Typed, WindowPicture};
pub use named::{Answer, TaskName};
pub(crate) use named::{NamedTasks, Ticket, is_cancelled};
use zelazo_ir::NodeKey;

use crate::{
    event::{Key, Modifiers},
    inbox::Sender,
    timer::TimerControl,
};

pub type Job<Msg> = Box<dyn FnOnce() -> Msg + Send>;

/// Work for the executor that ends in a message, and effects on the framework's services; an update returns one
/// instead of doing I/O itself. A replay drops both, because their results are already in the log.
pub struct Task<Msg> {
    jobs: Vec<Job<Msg>>,
    effects: Vec<Effect<Msg>>,
}

impl<Msg: Send + 'static> Task<Msg> {
    pub fn none() -> Self {
        Self {
            jobs: Vec::new(),
            effects: Vec::new(),
        }
    }

    pub fn run(work: impl FnOnce() -> Msg + Send + 'static) -> Self {
        Self {
            jobs: vec![Box::new(work)],
            effects: Vec::new(),
        }
    }

    /// Switches the theme: a dark mode switch of the application itself.
    pub fn set_theme(theme: zelazo_theme::Theme) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::SetTheme(Box::new(crate::ThemeChoice::from(theme)))],
        }
    }

    /// Follows the system's dark mode setting with a light and a dark theme of the application, now and whenever the
    /// setting changes, until another `set_theme`. The built-in pair turns to the built-in theme of high contrast with the
    /// system; a pair of the application needs one of its own (`ThemeChoice::with_high_contrast`).
    pub fn follow_system_theme(light: zelazo_theme::Theme, dark: zelazo_theme::Theme) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::SetTheme(Box::new(crate::ThemeChoice::system(light, dark)))],
        }
    }

    /// Switches to a [`ThemeChoice`](crate::ThemeChoice), for example `ThemeChoice::system(light, dark).following_accent()`:
    /// the theme follows the system's dark mode and accent color, now and whenever they change, until another
    /// `set_theme`.
    pub fn set_theme_choice(choice: crate::ThemeChoice) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::SetTheme(Box::new(choice))],
        }
    }

    /// Work for the executor that sends many messages while it runs (progress, batches of results) through the
    /// sender, and returns the last one when it ends. The runtime delivers what was sent before that final message,
    /// in order.
    pub fn stream(work: impl FnOnce(Sender<Msg>) -> Msg + Send + 'static) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::Stream(Box::new(work))],
        }
    }

    /// Drags `files` out of the window to another application, offering `actions` (the preferred one first), and
    /// turns how it ended into a message. Ask for it while the pointer that started the drag is still down, when it
    /// leaves the window; the drag follows the pointer until it is released. On X11 (also a window under `XWayland`);
    /// elsewhere `DragOutcome::Unsupported` at once. A drop back on the application's own window arrives as a file
    /// drop there. In the harness the drag waits for `Harness::finish_file_drag`.
    pub fn start_file_drag(
        files: impl IntoIterator<Item = impl Into<std::path::PathBuf>>,
        actions: impl IntoIterator<Item = crate::DragAction>,
        answer: impl FnOnce(crate::DragOutcome) -> Msg + Send + 'static,
    ) -> Self {
        let drag = crate::FileDrag {
            files: files.into_iter().map(Into::into).collect(),
            actions: actions.into_iter().collect(),
        };
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::StartFileDrag(drag, Box::new(answer))],
        }
    }

    /// Closes the application as the close button of its window does. On Android the process outlives the activity,
    /// so an activity that is finished while the event loop still runs blocks its own destruction: quit first.
    pub fn quit() -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::Quit],
        }
    }

    /// Sets the title of the main window; the window shows it with its next frame.
    pub fn set_title(title: impl Into<String>) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::SetTitle(title.into())],
        }
    }

    /// Asks something of the main window: its size and place, maximized or full screen, above the others, a mark in the
    /// taskbar. A move or a resize by the pointer, as a title bar or border the application draws itself starts it (see
    /// `ViewCx::window_frame`), has to be asked while the pointer that pressed there is still down.
    pub fn window(request: crate::WindowRequest) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::Window(request)],
        }
    }

    /// Scales the whole application by `factor` over the display's scale, as Ctrl and plus do: a "manual application
    /// scale" setting. The window keeps it between 0.5 and 3.0.
    pub fn set_zoom(factor: f32) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::SetZoom(factor)],
        }
    }

    /// Shows a desktop notification. Best effort: a system without a notification service shows nothing.
    pub fn notify(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::Notify {
                title: title.into(),
                body: body.into(),
            }],
        }
    }

    /// Plays a short sound of the desktop. Best effort: a system without a player stays silent.
    pub fn play_sound(sound: crate::Sound) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::PlaySound(sound)],
        }
    }

    /// Touch feedback: a tick or a buzz of the device's vibration motor. Best effort: silent on a desktop.
    pub fn haptic(haptic: crate::Haptic) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::Haptic(haptic)],
        }
    }

    /// Offers `text` to other apps through the system's share sheet. Best effort: nothing on a desktop.
    pub fn share_text(text: impl Into<String>) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::ShareText(text.into())],
        }
    }

    /// Opens `url` in the system's browser, or a `mailto:` address in its mail program. Only what [`crate::WebUrl`]
    /// accepts is opened; anything else is reported as `W-APP-008` and nothing happens.
    pub fn open_url(url: impl Into<String>) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::OpenUrl(url.into())],
        }
    }

    /// Types `text` into the node that has the focus; nothing happens when none has, or it takes no text.
    pub fn type_text(text: impl Into<String>) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::Typed(Typed::Text(text.into()))],
        }
    }

    /// Presses a key for the node that has the focus: Backspace, the arrows, Enter, Tab.
    pub fn press_key(key: Key, modifiers: Modifiers) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::Typed(Typed::Key(key, modifiers))],
        }
    }

    /// The update changed nothing the view reads, so the view is not built again for it when the message came from a
    /// task, the inbox, a timer or rows coming into view (`Element::on_visible`); after input the view is built as
    /// always. A view that reads the rows in view to load what they show would otherwise be built twice for every
    /// scroll step. The harness builds the view anyway and reports the warning `W-APP-007` when it came out different.
    pub fn keep_view() -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::KeepView],
        }
    }

    /// Takes the keyboard focus from the node that has it, once what was typed before has arrived there.
    pub fn blur() -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::Typed(Typed::Blur)],
        }
    }

    /// Gives the keyboard focus to the node `key` of the view built after this update: the field of a dialog the
    /// update opened. A disabled node leaves the focus where it was; so does a key no node has, reported as the
    /// warning `W-APP-006`. Of several requests in a row, from one update or from messages handled before the next
    /// frame, only the last counts.
    pub fn focus(key: impl Into<NodeKey>) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::Typed(Typed::Focus(key.into()))],
        }
    }

    /// Selects chars of the text field `key` (the anchor stays at `anchor`, the caret goes to `caret`; the same
    /// number twice is a caret and no selection): what the handles of a touch selection do. Counts past the end of
    /// the text stop at it; a node that is no text field is left alone.
    pub fn select_text(key: impl Into<NodeKey>, anchor: usize, caret: usize) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::Typed(Typed::Select {
                key: key.into(),
                anchor,
                caret,
            })],
        }
    }

    /// Asks for the picture of the window as it is drawn after this update (a menu the update closed is not in it):
    /// what a "print screen" button saves and what a privacy blur is made of. The answer arrives as a message once
    /// that frame exists.
    pub fn window_picture(answer: impl FnOnce(WindowPicture) -> Msg + Send + 'static) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::WindowPicture(Box::new(answer))],
        }
    }

    /// `msg` after `delay` on the application's clock: a window delivers it on time, a test when it advances the clock.
    /// What debounces input or hides a notice after a while.
    pub fn after(delay: std::time::Duration, msg: Msg) -> Self {
        let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::After {
                delay_ms,
                msg,
                name: None,
            }],
        }
    }

    /// Like [`Self::after`], with a name by which a later update pauses ([`Self::pause_timer`]), resumes or cancels
    /// it; it replaces a timer of the same name that still waits. A snackbar that hides after 4 s sets one and pauses
    /// it while the pointer is over it.
    pub fn timer(name: impl Into<TaskName>, delay: std::time::Duration, msg: Msg) -> Self {
        let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::After {
                delay_ms,
                msg,
                name: Some(name.into()),
            }],
        }
    }

    /// Stops the clock of the named timer: it keeps the time it had left until [`Self::resume_timer`].
    pub fn pause_timer(name: impl Into<TaskName>) -> Self {
        Self::control_timer(name.into(), TimerControl::Pause)
    }

    /// Starts the clock of a paused named timer again with the time it had left.
    pub fn resume_timer(name: impl Into<TaskName>) -> Self {
        Self::control_timer(name.into(), TimerControl::Resume)
    }

    /// Drops the named timer without its message.
    pub fn cancel_timer(name: impl Into<TaskName>) -> Self {
        Self::control_timer(name.into(), TimerControl::Cancel)
    }

    fn control_timer(name: TaskName, control: TimerControl) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::Timer(name, control)],
        }
    }

    pub fn batch(tasks: impl IntoIterator<Item = Self>) -> Self {
        let mut all = Self::none();
        for task in tasks {
            all.jobs.extend(task.jobs);
            all.effects.extend(task.effects);
        }
        all
    }

    pub fn map<Other: Send + 'static>(self, change: impl Fn(Msg) -> Other + Send + Sync + 'static) -> Task<Other> {
        self.map_shared(&Arc::new(change))
    }

    /// `map` for a task inside a task: the same closure, so its type does not grow with the nesting.
    fn map_shared<Other, Change>(self, change: &Arc<Change>) -> Task<Other>
    where
        Other: Send + 'static,
        Change: Fn(Msg) -> Other + Send + Sync + 'static,
    {
        let jobs = self
            .jobs
            .into_iter()
            .map(|job| {
                let change = Arc::clone(change);
                Box::new(move || change(job())) as Job<Other>
            })
            .collect();
        let effects = self
            .effects
            .into_iter()
            .map(|effect| match effect {
                Effect::CopyToClipboard(text) => Effect::CopyToClipboard(text),
                Effect::ReadClipboard(answer) => {
                    let change = Arc::clone(change);
                    Effect::ReadClipboard(Box::new(move |text| change(answer(text))))
                }
                Effect::SetPrimarySelection(text) => Effect::SetPrimarySelection(text),
                Effect::ReadPrimarySelection(answer) => {
                    let change = Arc::clone(change);
                    Effect::ReadPrimarySelection(Box::new(move |text| change(answer(text))))
                }
                Effect::CopyFilesToClipboard(files) => Effect::CopyFilesToClipboard(files),
                Effect::CopyDataToClipboard(formats) => Effect::CopyDataToClipboard(formats),
                Effect::ReadClipboardData(wanted, answer) => {
                    let change = Arc::clone(change);
                    Effect::ReadClipboardData(wanted, Box::new(move |data| change(answer(data))))
                }
                Effect::ReadClipboardFiles(answer) => {
                    let change = Arc::clone(change);
                    Effect::ReadClipboardFiles(Box::new(move |files| change(answer(files))))
                }
                Effect::SetTheme(theme) => Effect::SetTheme(theme),
                Effect::Typed(typed) => Effect::Typed(typed),
                Effect::SetTitle(title) => Effect::SetTitle(title),
                Effect::Quit => Effect::Quit,
                Effect::SetZoom(factor) => Effect::SetZoom(factor),
                Effect::Window(request) => Effect::Window(request),
                Effect::Notify { title, body } => Effect::Notify { title, body },
                Effect::PlaySound(sound) => Effect::PlaySound(sound),
                Effect::Haptic(haptic) => Effect::Haptic(haptic),
                Effect::ShareText(text) => Effect::ShareText(text),
                Effect::OpenUrl(url) => Effect::OpenUrl(url),
                Effect::Stream(work) => {
                    let change = Arc::clone(change);
                    let back = Arc::clone(&change);
                    Effect::Stream(Box::new(move |sender: Sender<Other>| {
                        let work_sender = sender.map(move |msg| back(msg));
                        change(work(work_sender))
                    }))
                }
                Effect::WindowPicture(answer) => {
                    let change = Arc::clone(change);
                    Effect::WindowPicture(Box::new(move |picture| change(answer(picture))))
                }
                Effect::After { delay_ms, msg, name } => Effect::After {
                    delay_ms,
                    msg: change(msg),
                    name,
                },
                Effect::Timer(name, control) => Effect::Timer(name, control),
                Effect::KeepView => Effect::KeepView,
                Effect::Named(name, task) => Effect::Named(name, Box::new(task.map_shared(change))),
                Effect::Cancel(name) => Effect::Cancel(name),
                Effect::StartFileDrag(drag, answer) => {
                    let change = Arc::clone(change);
                    Effect::StartFileDrag(drag, Box::new(move |outcome| change(answer(outcome))))
                }
            })
            .collect();
        Task { jobs, effects }
    }

    pub fn is_none(&self) -> bool {
        self.jobs.is_empty() && self.effects.is_empty()
    }

    /// How many jobs the executor gets, those of named tasks included; effects are not counted.
    pub fn len(&self) -> usize {
        let named = self.effects.iter().map(|effect| match effect {
            Effect::Named(_, task) => task.len(),
            _ => 0,
        });
        self.jobs.len() + named.sum::<usize>()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn into_parts(self) -> (Vec<Job<Msg>>, Vec<Effect<Msg>>) {
        (self.jobs, self.effects)
    }
}

impl<Msg: Send + 'static> Default for Task<Msg> {
    fn default() -> Self {
        Self::none()
    }
}

#[cfg(test)]
mod tests;
