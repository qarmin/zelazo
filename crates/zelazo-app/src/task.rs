use std::sync::Arc;

use zelazo_ir::NodeKey;

use crate::{
    event::{Key, Modifiers},
    inbox::Sender,
    timer::{TimerControl, TimerName},
};

pub type Job<Msg> = Box<dyn FnOnce() -> Msg + Send>;

/// Something the framework does for an update with a service it owns.
pub enum Effect<Msg> {
    CopyToClipboard(String),
    /// Puts files on the clipboard as a file manager's copy or cut does.
    CopyFilesToClipboard(crate::ClipboardFiles),
    /// Reads the files the clipboard holds (empty when none) and turns them into a message.
    ReadClipboardFiles(Box<dyn FnOnce(crate::ClipboardFiles) -> Msg + Send>),
    /// Reads the clipboard and turns the text (`None` when it holds none) into a message.
    ReadClipboard(Box<dyn FnOnce(Option<String>) -> Msg + Send>),
    /// Reads the clipboard in the first of these MIME types it is offered in and turns that into a message.
    ReadClipboardData(Vec<String>, Box<dyn FnOnce(Option<crate::ClipboardData>) -> Msg + Send>),
    /// `msg` once the runtime's clock has moved `delay_ms` on; a named one replaces a waiting timer of its name.
    After {
        delay_ms: u64,
        msg: Msg,
        name: Option<TimerName>,
    },
    /// Pauses, resumes or cancels the waiting timer of that name.
    Timer(TimerName, TimerControl),
    /// Switches the theme the view is built with, as a setting of the application asks.
    SetTheme(Box<crate::ThemeChoice>),
    /// Input for the node that has the focus, as if a keyboard made it.
    Typed(Typed),
    /// The picture of the window as the view built after this update draws it, turned into a message.
    WindowPicture(Box<dyn FnOnce(WindowPicture) -> Msg + Send>),
    /// The title of the main window, such as the folder an explorer shows.
    SetTitle(String),
    /// Closes the application: the window closes and the event loop ends.
    Quit,
    /// The zoom of the whole application over the display's scale (1.0 is none); the window clamps it to its range.
    SetZoom(f32),
    /// An operation of the window manager for a title bar or border the application draws itself.
    Window(crate::WindowRequest),
    /// A message of the desktop (a notification bubble).
    Notify {
        title: String,
        body: String,
    },
    /// A short sound of the desktop's sound theme.
    PlaySound(crate::Sound),
    /// Touch feedback of the device.
    Haptic(crate::Haptic),
    /// The text goes to the share sheet.
    ShareText(String),
    /// An address for the system's browser, checked when the effect runs (see `Task::open_url`).
    OpenUrl(String),
    /// Work on the executor that sends messages while it runs and ends in one more (see `Task::stream`).
    Stream(Box<dyn FnOnce(Sender<Msg>) -> Msg + Send>),
    /// The update changed nothing the view reads (see `Task::keep_view`).
    KeepView,
    /// Drags files out of the window and turns how that ended into a message.
    StartFileDrag(crate::FileDrag, Box<dyn FnOnce(crate::DragOutcome) -> Msg + Send>),
}

/// What the window shows, from the reference renderer: `width * height` pixels of four bytes, red first, opaque.
#[derive(Clone, PartialEq, Eq)]
pub struct WindowPicture {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

impl std::fmt::Debug for WindowPicture {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "WindowPicture({}x{})", self.width, self.height)
    }
}

/// What an on-screen keyboard of the application types: the node with the focus gets it like input of a real
/// keyboard, so a text field edits at its caret and the application hears the change the usual way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typed {
    Text(String),
    Key(Key, Modifiers),
    /// The focus is given up, after what was typed before it: the keyboard was put away.
    Blur,
    /// The focus goes to this node, in the view built after the update that asked for it.
    Focus(NodeKey),
    /// The selection of the text field with this key, in chars: where it is anchored and where its caret is.
    Select {
        key: NodeKey,
        anchor: usize,
        caret: usize,
    },
}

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

    pub fn copy_to_clipboard(text: impl Into<String>) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::CopyToClipboard(text.into())],
        }
    }

    /// Asks for the clipboard's text; the answer arrives as a message like the result of any other task, so it is in
    /// the log and a replay pastes the same text.
    pub fn read_clipboard(answer: impl FnOnce(Option<String>) -> Msg + Send + 'static) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::ReadClipboard(Box::new(answer))],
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
    /// setting changes, until another `set_theme`.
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

    /// Puts `files` on the system clipboard as a file list, which a file manager pastes as a copy; the paths are its
    /// text.
    pub fn copy_files_to_clipboard(files: impl IntoIterator<Item = impl Into<std::path::PathBuf>>) -> Self {
        Self::files_to_clipboard(files, crate::ClipboardAction::Copy)
    }

    /// Like [`Self::copy_files_to_clipboard`], marked as cut: Nautilus, Nemo, Dolphin and the like move them on paste.
    pub fn cut_files_to_clipboard(files: impl IntoIterator<Item = impl Into<std::path::PathBuf>>) -> Self {
        Self::files_to_clipboard(files, crate::ClipboardAction::Cut)
    }

    fn files_to_clipboard(
        files: impl IntoIterator<Item = impl Into<std::path::PathBuf>>,
        action: crate::ClipboardAction,
    ) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::CopyFilesToClipboard(crate::ClipboardFiles::new(
                files.into_iter().map(Into::into).collect(),
                action,
            ))],
        }
    }

    /// Reads the files on the clipboard (a copy or a cut in a file manager) and turns them, empty for none, into a
    /// message.
    pub fn read_clipboard_files(answer: impl FnOnce(crate::ClipboardFiles) -> Msg + Send + 'static) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::ReadClipboardFiles(Box::new(answer))],
        }
    }

    /// Reads the clipboard in the first of the `wanted` MIME types its owner offers (`["image/png", "image/jpeg"]`
    /// for a copied picture) and turns it, `None` when none is offered, into a message. On Linux desktops (Wayland
    /// with the data control protocol, X11); elsewhere, and in the harness until `set_clipboard_data`, `None`.
    pub fn read_clipboard_data(
        wanted: impl IntoIterator<Item = impl Into<String>>,
        answer: impl FnOnce(Option<crate::ClipboardData>) -> Msg + Send + 'static,
    ) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![Effect::ReadClipboardData(
                wanted.into_iter().map(Into::into).collect(),
                Box::new(answer),
            )],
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

    /// Asks the window manager to move, resize, minimize or maximize the window, as a title bar or border the
    /// application draws itself does (see `ViewCx::window_frame`). A move or resize has to start while the pointer
    /// that pressed the title bar or border is still down.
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
    /// warning `W-APP-006`.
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
    pub fn timer(name: impl Into<TimerName>, delay: std::time::Duration, msg: Msg) -> Self {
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
    pub fn pause_timer(name: impl Into<TimerName>) -> Self {
        Self::control_timer(name.into(), TimerControl::Pause)
    }

    /// Starts the clock of a paused named timer again with the time it had left.
    pub fn resume_timer(name: impl Into<TimerName>) -> Self {
        Self::control_timer(name.into(), TimerControl::Resume)
    }

    /// Drops the named timer without its message.
    pub fn cancel_timer(name: impl Into<TimerName>) -> Self {
        Self::control_timer(name.into(), TimerControl::Cancel)
    }

    fn control_timer(name: TimerName, control: TimerControl) -> Self {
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
        let change = Arc::new(change);
        let jobs = self
            .jobs
            .into_iter()
            .map(|job| {
                let change = Arc::clone(&change);
                Box::new(move || change(job())) as Job<Other>
            })
            .collect();
        let effects = self
            .effects
            .into_iter()
            .map(|effect| match effect {
                Effect::CopyToClipboard(text) => Effect::CopyToClipboard(text),
                Effect::ReadClipboard(answer) => {
                    let change = Arc::clone(&change);
                    Effect::ReadClipboard(Box::new(move |text| change(answer(text))))
                }
                Effect::CopyFilesToClipboard(files) => Effect::CopyFilesToClipboard(files),
                Effect::ReadClipboardData(wanted, answer) => {
                    let change = Arc::clone(&change);
                    Effect::ReadClipboardData(wanted, Box::new(move |data| change(answer(data))))
                }
                Effect::ReadClipboardFiles(answer) => {
                    let change = Arc::clone(&change);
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
                    let change = Arc::clone(&change);
                    let back = Arc::clone(&change);
                    Effect::Stream(Box::new(move |sender: Sender<Other>| {
                        let work_sender = sender.map(move |msg| back(msg));
                        change(work(work_sender))
                    }))
                }
                Effect::WindowPicture(answer) => {
                    let change = Arc::clone(&change);
                    Effect::WindowPicture(Box::new(move |picture| change(answer(picture))))
                }
                Effect::After { delay_ms, msg, name } => Effect::After {
                    delay_ms,
                    msg: change(msg),
                    name,
                },
                Effect::Timer(name, control) => Effect::Timer(name, control),
                Effect::KeepView => Effect::KeepView,
                Effect::StartFileDrag(drag, answer) => {
                    let change = Arc::clone(&change);
                    Effect::StartFileDrag(drag, Box::new(move |outcome| change(answer(outcome))))
                }
            })
            .collect();
        Task { jobs, effects }
    }

    pub fn is_none(&self) -> bool {
        self.jobs.is_empty() && self.effects.is_empty()
    }

    /// How many jobs the executor gets; effects are not counted.
    pub fn len(&self) -> usize {
        self.jobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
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
mod tests {
    use super::*;

    fn results<Msg: Send + 'static>(task: Task<Msg>) -> Vec<Msg> {
        task.into_parts().0.into_iter().map(|job| job()).collect()
    }

    #[test]
    fn none_run_and_batch_count_their_jobs() {
        assert!(Task::<u8>::none().is_none());
        assert_eq!(Task::run(|| 1).len(), 1);
        let batch = Task::batch([
            Task::run(|| 1),
            Task::none(),
            Task::batch([Task::run(|| 2), Task::run(|| 3)]),
        ]);
        assert_eq!(results(batch), [1, 2, 3]);
    }

    #[test]
    fn clipboard_effects_survive_batch_and_map() {
        let task = Task::batch([
            Task::copy_to_clipboard("copied"),
            Task::read_clipboard(|text| text.map_or(0, |text| text.len())),
            Task::after(std::time::Duration::from_millis(5), 21),
            Task::type_text("ab"),
            Task::timer("snack", std::time::Duration::from_millis(7), 1),
            Task::pause_timer("snack"),
            Task::set_title("Home"),
            Task::copy_files_to_clipboard(["/a", "/b"]),
            Task::read_clipboard_files(|clipboard| clipboard.files.len()),
            Task::read_clipboard_data(["image/png"], |data| data.map_or(0, |data| data.bytes.len())),
            Task::window(crate::WindowRequest::ToggleMaximize),
            Task::keep_view(),
            Task::start_file_drag(["/a"], [crate::DragAction::Move], |outcome| {
                usize::from(outcome == crate::DragOutcome::Dropped(crate::DragAction::Move))
            }),
        ])
        .map(|length| length * 2);
        assert!(!task.is_none());
        assert_eq!(task.len(), 0);
        let (_, effects) = task.into_parts();
        let seen: Vec<String> = effects
            .into_iter()
            .map(|effect| match effect {
                Effect::CopyToClipboard(text) => text,
                Effect::ReadClipboard(answer) => answer(Some("abc".to_owned())).to_string(),
                Effect::After { delay_ms, msg, name } => format!("{msg} after {delay_ms} {name:?}"),
                Effect::Timer(name, control) => format!("{control:?} {name}"),
                Effect::SetTheme(theme) => theme.pick(None).name.clone(),
                Effect::Typed(typed) => format!("{typed:?}"),
                Effect::WindowPicture(_) => "picture".to_owned(),
                Effect::SetTitle(title) => format!("title {title}"),
                Effect::Quit => "quit".to_owned(),
                Effect::CopyFilesToClipboard(clipboard) => format!("files {}", clipboard.files.len()),
                Effect::ReadClipboardFiles(answer) => answer(crate::ClipboardFiles::new(
                    vec!["/x".into()],
                    crate::ClipboardAction::Copy,
                ))
                .to_string(),
                Effect::ReadClipboardData(wanted, answer) => format!(
                    "{wanted:?} {}",
                    answer(Some(crate::ClipboardData {
                        mime: "image/png".to_owned(),
                        bytes: vec![1, 2, 3],
                    }))
                ),
                Effect::Stream(_) => "stream".to_owned(),
                Effect::SetZoom(factor) => format!("zoom {factor}"),
                Effect::Window(request) => format!("window {request:?}"),
                Effect::Notify { title, .. } => format!("notify {title}"),
                Effect::PlaySound(sound) => format!("sound {sound:?}"),
                Effect::Haptic(haptic) => format!("haptic {haptic:?}"),
                Effect::ShareText(text) => format!("share {text}"),
                Effect::OpenUrl(url) => format!("open {url}"),
                Effect::KeepView => "keep view".to_owned(),
                Effect::StartFileDrag(drag, answer) => format!(
                    "drag {} {}",
                    drag.files.len(),
                    answer(crate::DragOutcome::Dropped(crate::DragAction::Move))
                ),
            })
            .collect();
        assert_eq!(
            seen,
            [
                "copied",
                "6",
                "42 after 5 None",
                "Text(\"ab\")",
                "2 after 7 Some(TimerName(\"snack\"))",
                "Pause snack",
                "title Home",
                "files 2",
                "2",
                "[\"image/png\"] 6",
                "window ToggleMaximize",
                "keep view",
                "drag 1 2"
            ]
        );
    }

    #[test]
    fn map_changes_the_message_type_of_every_job() {
        let mapped = Task::batch([Task::run(|| 1), Task::run(|| 2)]).map(|n| format!("n{n}"));
        assert_eq!(results(mapped), ["n1", "n2"]);
    }
}
