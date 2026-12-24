//! What a task asks the framework to do with a service it owns.

use std::sync::Arc;

use zelazo_ir::NodeKey;

use crate::{
    event::{Key, Modifiers},
    inbox::Sender,
    task::{Task, TaskName},
    timer::TimerControl,
};

/// Something the framework does for an update with a service it owns.
pub enum Effect<Msg> {
    CopyToClipboard(String),
    /// Puts files on the clipboard as a file manager's copy or cut does.
    CopyFilesToClipboard(crate::ClipboardFiles),
    /// Puts one content on the clipboard in several formats.
    CopyDataToClipboard(Vec<crate::ClipboardData>),
    /// Reads the files the clipboard holds (empty when none) and turns them into a message.
    ReadClipboardFiles(Box<dyn FnOnce(crate::ClipboardFiles) -> Msg + Send>),
    /// Reads the clipboard and turns the text (`None` when it holds none) into a message.
    ReadClipboard(Box<dyn FnOnce(Option<String>) -> Msg + Send>),
    /// Offers the text as the primary selection, as text selected in a field is.
    SetPrimarySelection(String),
    /// Reads the primary selection and turns its text (`None` when nothing is selected) into a message.
    ReadPrimarySelection(Box<dyn FnOnce(Option<String>) -> Msg + Send>),
    /// Reads the clipboard in the first of these MIME types it is offered in and turns that into a message.
    ReadClipboardData(Vec<String>, Box<dyn FnOnce(Option<crate::ClipboardData>) -> Msg + Send>),
    /// `msg` once the runtime's clock has moved `delay_ms` on; a named one replaces a waiting timer of its name.
    After {
        delay_ms: u64,
        msg: Msg,
        name: Option<TaskName>,
    },
    /// Pauses, resumes or cancels the waiting timer of that name.
    Timer(TaskName, TimerControl),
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
    /// A task whose answers a later one of the same name, or `Cancel`, holds back (see `Task::named`).
    Named(TaskName, Box<Task<Msg>>),
    /// Cancels the named task.
    Cancel(TaskName),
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
