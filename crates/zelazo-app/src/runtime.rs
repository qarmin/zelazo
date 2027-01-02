mod borrowed_focus;
mod driven;
mod hints;
mod hold;
mod host;
mod in_view;
mod input;
mod pump;
mod repeats;
mod theme;
mod timers;
mod tray;
mod views;
mod windows;

use std::{collections::VecDeque, fmt::Debug, sync::Arc};

pub use driven::{AnyMsg, Driven};
pub(crate) use in_view::ToldInView;
pub use windows::WindowSpec;
use zelazo_ir::{Diagnostic, Diagnostics, EventKind, Node, NodeKey, TreeChanges, WindowId};
use zelazo_theme::Theme;

use crate::{
    clock::Clock,
    cx::{TextMetrics, ViewCx},
    element::{Built, Element},
    executor::{Executor, InlineExecutor},
    handlers::Handlers,
    inbox::Inbox,
    log::{MessageLog, Source},
    overrides::{OverrideError, Overrides},
    platform::{MemoryPlatform, Platform},
    task::{Answer, NamedTasks, Task, Ticket, Typed, WindowPicture},
    timer::Timer,
    tray::Tray,
    window_request::{WindowPlacement, WindowState},
};

/// An update waiting for the picture of the window.
struct PictureAnswer<Msg> {
    answer: Box<dyn FnOnce(WindowPicture) -> Msg + Send>,
    ticket: Option<Ticket>,
}
use crate::ui::UiStore;

/// An application: one state, one message type, and two pure-looking functions. All state changes go through `update`.
pub trait App: 'static {
    type Msg: Clone + Debug + Send + 'static;

    fn update(&mut self, msg: Self::Msg) -> Task<Self::Msg>;

    fn view(&self, cx: &ViewCx) -> Element<Self::Msg>;

    /// The task to run once when the application starts (open the file given on the command line, read the settings),
    /// before the first frame; its answers arrive as messages like those of any other task. Not run when a recorded
    /// log is replayed, which holds the answers already.
    fn init(&mut self) -> Task<Self::Msg> {
        Task::none()
    }

    /// The windows to keep open besides the main one, each built by `window_view`; asked after every update. A window
    /// the list drops is closed, one it adds is opened.
    fn windows(&self) -> Vec<WindowSpec> {
        Vec::new()
    }

    /// The view of a window `windows` lists.
    fn window_view(&self, id: WindowId, cx: &ViewCx) -> Element<Self::Msg> {
        let _ = (id, cx);
        Element::container("window")
    }

    /// The icon to keep in the tray, asked after every update; `None` (the default) takes it away. A desktop window
    /// shows it with the feature `tray`.
    fn tray(&self) -> Option<Tray<Self::Msg>> {
        None
    }

    /// Keep the screen on and the computer from falling asleep by itself: while a film plays, a presentation runs or a
    /// recipe is followed with wet hands. Asked after every update, in force only while a window of the application can be
    /// seen; `false` (the default) leaves it to the user's settings.
    fn keep_awake(&self) -> bool {
        false
    }

    /// The system is short of memory and may end the application: the message that drops what can be made again (pictures,
    /// caches), or `None`. Android and iOS only, desktops do not say it.
    fn memory_low(&self) -> Option<Self::Msg> {
        None
    }

    /// The language of the texts on screen as a BCP 47 tag (`pl`, `zh-TW`), such as `Catalog::locale`: a screen reader reads
    /// them with a voice of that language, and Han characters take the shapes of it, which differ between Chinese, Japanese
    /// and Korean. `None` (the default) leaves both to the system.
    fn language(&self) -> Option<String> {
        None
    }

    /// The main window changed: its size, scale, focus, or whether it is maximized, fills the monitor or is hidden (and once when
    /// its first frame gets a size). The message that remembers it, or `None`. What changed together (a window moved to
    /// a monitor of another scale) is told once, before the frame that shows it; the focus and that it is hidden at once. After a system
    /// dialog (the permission question of Android) the window gets its focus back, so this is where an application asks
    /// again what the dialog may have changed. A view that read `ViewCx::window` is built again either way.
    fn window_changed(&self, window: &WindowState) -> Option<Self::Msg> {
        let _ = window;
        None
    }

    /// The user asked to close the main window (its close button, Alt+F4): `None` closes it, a message keeps it open
    /// and says so to `update`, which asks about the changes that are not saved and ends with [`Task::quit`].
    fn close_requested(&self) -> Option<Self::Msg> {
        None
    }

    /// The main window is about to close, last thing before the process ends: save what has to be saved, `window`
    /// too when the next start should open where this one was. Runs synchronously; there is no task to wait for.
    /// `window` is `None` without a window (tests, a console).
    fn on_close(&mut self, window: Option<WindowPlacement>) {
        let _ = window;
    }

    /// The user asked to close a window besides the main one: the message that says so, or `None` to keep it open.
    fn window_closed(&self, id: WindowId) -> Option<Self::Msg> {
        let _ = id;
        None
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum DispatchError {
    #[error("the view has no node with key {0}")]
    UnknownNode(NodeKey),
    #[error("node {0} is disabled and ignores events")]
    Disabled(NodeKey),
    #[error("node {key} has no handler for {event:?}")]
    NoHandler { key: NodeKey, event: EventKind },
    #[error("the handler of node {key} for {event:?} did not accept the event payload")]
    Rejected { key: NodeKey, event: EventKind },
}

/// Drives an [`App`]: rebuilds its view after each message (once for the task results one `pump` delivers), turns
/// events into messages, runs tasks on an executor and records everything in a replayable log.
pub struct Runtime<A: App> {
    app: A,
    built: Built<A::Msg>,
    executor: Box<dyn Executor<Answer<A::Msg>>>,
    ui: UiStore,
    log: MessageLog<A::Msg>,
    /// Off in a window nobody debugs: the log holds every message for good, a listing of 100k files with each
    /// refresh, and its clones keep the application from taking a message's `Arc` back without a copy.
    keep_log: bool,
    updates: u64,
    recent: crate::recent::RecentMessages,
    clock: Clock,
    cx: ViewCx,
    platform: Box<dyn Platform>,
    task_diagnostics: Diagnostics,
    overrides: Overrides,
    direction: zelazo_ir::WritingDirection,
    /// Messages waiting for the clock, with the time they are due; in the order they were set.
    timers: Vec<Timer<A::Msg>>,
    /// The tasks a later update can cancel (see [`Task::named`]).
    named: NamedTasks,
    /// When the last build asked to be built again (`ViewCx::hovered_for` that is not due yet).
    wake_at: Option<u64>,
    /// The windows that owe a frame and hold the timers back (see `hold_timers`).
    timers_held: Vec<WindowId>,
    theme_revision: u64,
    system: theme::SystemTheme,
    /// How the view differs from the one `take_tree_changes` last answered for: not at all until it is built again.
    changes: TreeChanges,
    /// Microseconds spent building views since the runtime was made.
    view_us: u64,
    view_builds: crate::view_builds::ViewBuilds,
    renames: crate::renamed::Renames,
    update_costs: crate::update_costs::UpdateCosts,
    /// Every update since somebody took them, while a session is written down.
    update_records: Option<Vec<crate::UpdateRecord>>,
    /// Told of every update and view while it runs (`monitor_work`).
    monitor: Option<crate::WorkMonitor>,
    /// Where threads of the application's own send messages (see [`Inbox`]).
    inbox: Inbox<A::Msg>,
    /// What updates asked to be typed into the focused node; whoever turns keys into events (the harness, and
    /// through it the window) takes it after every message.
    typed: VecDeque<Typed>,
    /// Updates waiting for the picture of the frame drawn after them; whoever renders gives it.
    pictures: Vec<PictureAnswer<A::Msg>>,
    /// The node the button is down on when it listens for holds: when it is told next, and what it was told so far.
    held: Option<hold::Held>,
    /// The node the button is down on when it wants to hear the button go up.
    released_on_up: Option<NodeKey>,
    /// Builds of the view wait for `resume_views`; `stale` says one was asked for meanwhile.
    views: views::Views,
    windows: windows::Windows<A::Msg>,
    /// The rows of each virtual list the application was last told about (`Element::on_visible`).
    visible_told: std::collections::BTreeMap<NodeKey, std::ops::Range<usize>>,
    /// The title an update asked the main window to show, until the window took it.
    title: Option<String>,
    /// An update asked to close the application, until the window did.
    quit: bool,
    /// The zoom an update asked for, until the window took it (see [`Task::set_zoom`]).
    zoom: Option<f32>,
    /// What updates asked of the window manager, until the window took them (see [`Task::window`]).
    window_requests: Vec<crate::WindowRequest>,
    /// Where the main window is, as the shell told last.
    placement: Option<WindowPlacement>,
    /// A replay feeds the logged messages itself, so the rows in view are not reported again.
    replaying: bool,
    /// The last update returned `Task::keep_view`.
    kept_view: bool,
    /// Views are checked (`check_views`).
    kept_check: Option<views::KeptCheck>,
}

impl<A: App> Runtime<A> {
    pub fn new(app: A, executor: Box<dyn Executor<Answer<A::Msg>>>, clock: Clock) -> Self {
        Self::start(app, executor, clock, false)
    }

    fn start(app: A, executor: Box<dyn Executor<Answer<A::Msg>>>, clock: Clock, replaying: bool) -> Self {
        let mut runtime = Self {
            app,
            built: Built::hollow(),
            executor,
            ui: UiStore::default(),
            log: MessageLog::default(),
            keep_log: true,
            updates: 0,
            recent: crate::recent::RecentMessages::default(),
            clock,
            cx: ViewCx::default(),
            platform: Box::new(MemoryPlatform::default()),
            task_diagnostics: Diagnostics::default(),
            overrides: Overrides::default(),
            direction: zelazo_ir::WritingDirection::Ltr,
            timers: Vec::new(),
            named: NamedTasks::default(),
            wake_at: None,
            timers_held: Vec::new(),
            theme_revision: 0,
            system: theme::SystemTheme::default(),
            changes: TreeChanges::All,
            view_us: 0,
            view_builds: crate::view_builds::ViewBuilds::default(),
            renames: crate::renamed::Renames::default(),
            update_costs: crate::update_costs::UpdateCosts::default(),
            update_records: None,
            monitor: None,
            inbox: Inbox::new(),
            typed: VecDeque::new(),
            pictures: Vec::new(),
            held: None,
            released_on_up: None,
            views: views::Views::default(),
            windows: windows::Windows::default(),
            visible_told: std::collections::BTreeMap::new(),
            title: None,
            quit: false,
            zoom: None,
            window_requests: Vec::new(),
            placement: None,
            replaying,
            kept_view: false,
            kept_check: None,
        };
        if replaying {
            runtime.rebuild();
        } else {
            let task = runtime.app.init();
            let theme = runtime.run_task(task);
            runtime.show(theme);
        }
        runtime
    }

    /// Deterministic setup for tests and headless runs: tasks run only when `pump` or `settle` is called.
    pub fn with_inline_executor(app: A) -> Self {
        Self::new(app, Box::new(InlineExecutor::new()), Clock::default())
    }

    /// Feeds a recorded log to a fresh application. Task results are in the log as their own entries, so the tasks that
    /// the replayed updates return are dropped instead of being run a second time. Its live changes are not applied.
    pub fn replay(app: A, log: &MessageLog<A::Msg>) -> Self {
        let mut runtime = Self::start(app, Box::new(InlineExecutor::new()), Clock::default(), true);
        runtime.feed(log);
        runtime
    }

    /// Like `replay`, into this runtime: the application, its log and the UI state start over, while the executor,
    /// the clipboard, the theme and the text metrics stay. What a window needs, whose runtime was set up by the shell.
    pub fn replay_into(&mut self, app: A, log: &MessageLog<A::Msg>) {
        self.app = app;
        self.log = MessageLog::default();
        self.ui = UiStore::default();
        self.forget_other_windows();
        self.overrides = Overrides::default();
        self.timers.clear();
        self.named.cancel_all();
        self.visible_told.clear();
        self.replaying = true;
        self.rebuild();
        self.feed(log);
    }

    fn feed(&mut self, log: &MessageLog<A::Msg>) {
        for entry in &log.entries {
            self.clock.set(entry.time_ms);
            self.log.entries.push(entry.clone());
            drop(self.app.update(entry.msg.clone()));
            self.rebuild();
        }
        self.replaying = false;
        self.note_replayed_views();
    }

    /// Counts the themes this runtime has been given: layout that depends on the theme is only reused while it stays.
    pub fn theme_revision(&self) -> u64 {
        self.theme_revision
    }

    /// The theme without copying it: what a frame holds on to while the view may change it.
    pub fn shared_theme(&self) -> std::sync::Arc<Theme> {
        self.cx.shared_theme()
    }

    pub fn theme(&self) -> &Theme {
        self.cx.theme()
    }

    /// Makes the screen stand or move again (`ViewCx::still`) and rebuilds the views when that changes.
    pub fn set_still(&mut self, still: bool) {
        if self.cx.still() == still {
            return;
        }
        for surface in &mut self.windows.others {
            surface.set_still(still);
        }
        self.cx.set_still(still);
        self.rebuild();
    }

    pub fn is_still(&self) -> bool {
        self.cx.still()
    }

    /// Changes a node from outside the application: `patch` is a JSON merge patch of the node's own fields
    /// (`OVERRIDABLE_FIELDS`), kept and applied to every view built from now on.
    pub fn override_node(&mut self, key: &NodeKey, patch: serde_json::Value) -> Result<(), OverrideError> {
        self.overrides.add(&self.built.node, key, patch.clone())?;
        let change = crate::Live::Patch {
            key: key.clone(),
            patch,
        };
        self.log.push_live(self.clock.now_ms(), change);
        self.rebuild_from_nothing();
        Ok(())
    }

    /// Takes back the changes of one node, or of every node; returns whether there was anything to take back.
    pub fn reset_overrides(&mut self, key: Option<&NodeKey>) -> bool {
        let had = if let Some(key) = key {
            self.overrides.remove(key)
        } else {
            let had = !self.overrides.is_empty();
            self.overrides.clear();
            had
        };
        if had {
            let change = crate::Live::Reset { key: key.cloned() };
            self.log.push_live(self.clock.now_ms(), change);
            self.rebuild_from_nothing();
        }
        had
    }

    pub fn overrides(&self) -> &Overrides {
        &self.overrides
    }

    pub fn app(&self) -> &A {
        &self.app
    }

    pub fn into_app(self) -> A {
        self.app
    }

    pub fn node(&self) -> &Node {
        &self.built.node
    }

    /// How the tree differs from the one this was last asked about; whoever keeps answers about the tree between
    /// frames (the layout, the scene) must be the only one asking.
    pub fn take_tree_changes(&mut self) -> TreeChanges {
        std::mem::replace(&mut self.changes, TreeChanges::None)
    }

    pub fn handlers(&self) -> &Handlers<A::Msg> {
        &self.built.handlers
    }

    /// Whether the last build asked where this node is scrolled to (`ViewCx::scroll`).
    pub fn view_reads_scroll_of(&self, key: &NodeKey) -> bool {
        self.cx.reads_scroll_of(key)
    }

    /// Whether the last build asked for the keyboard pan (`ViewCx::keyboard_pan`).
    pub fn view_reads_keyboard_pan(&self) -> bool {
        self.cx.reads_keyboard_pan()
    }

    /// Whether the last build asked where the pointer is (`ViewCx::pointer_over`).
    pub fn view_reads_pointer(&self) -> bool {
        self.cx.reads_pointer()
    }

    /// Whether the last build asked where the pointer is over this node.
    pub fn view_reads_pointer_over(&self, key: &NodeKey) -> bool {
        self.cx.reads_pointer_over(key)
    }

    pub fn view_diagnostics(&self) -> &Diagnostics {
        &self.built.diagnostics
    }

    pub fn task_diagnostics(&self) -> &Diagnostics {
        &self.task_diagnostics
    }

    /// Keeps a problem found while carrying out what an update asked for, next to those of its tasks.
    pub fn report(&mut self, diagnostic: Diagnostic) {
        self.task_diagnostics.push(diagnostic);
    }

    pub fn ui(&self) -> &UiStore {
        &self.ui
    }

    pub fn ui_mut(&mut self) -> &mut UiStore {
        &mut self.ui
    }

    pub fn log(&self) -> &MessageLog<A::Msg> {
        &self.log
    }

    /// Whether messages go to the replayable log (on unless turned off); turning it off forgets the messages kept.
    pub fn keep_log(&mut self, keep: bool) {
        self.keep_log = keep;
        if !keep {
            self.log = MessageLog::default();
        }
    }

    pub fn keeps_log(&self) -> bool {
        self.keep_log
    }

    /// Messages the application took in `update` since it started, kept or not in the log.
    pub fn updates(&self) -> u64 {
        self.updates
    }

    /// The messages taken after the update of that number which may have changed the view, by name; only the last few
    /// dozen are remembered.
    pub fn messages_after(&self, update: u64) -> Vec<crate::RecentMessage> {
        self.recent.after(update)
    }

    /// The nodes that came back under another key when they were used, or again and again by themselves.
    pub fn renamed_nodes(&self) -> Vec<crate::RenamedNode> {
        self.renames.told()
    }

    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// Gives views the text engine of the shell (see `ViewCx::caret_offsets`) and builds the view with it.
    pub fn set_text_metrics(&mut self, metrics: Arc<dyn TextMetrics>) {
        for surface in &mut self.windows.others {
            surface.set_text_metrics(Arc::clone(&metrics));
        }
        self.cx.set_text_metrics(metrics);
        self.rebuild();
    }

    pub fn platform(&mut self) -> &mut dyn Platform {
        self.platform.as_mut()
    }

    pub fn clipboard_route(&self) -> Option<crate::ClipboardRoute> {
        self.platform.clipboard_route()
    }

    /// Swaps the in-memory platform a runtime starts with for another one, such as the system's.
    pub fn set_platform(&mut self, platform: Box<dyn Platform>) {
        self.platform = platform;
    }

    pub fn pending_tasks(&self) -> usize {
        self.executor.pending()
    }

    /// Sends a message that did not come from a node event (a timer, a test, a command from the control protocol).
    pub fn send(&mut self, msg: A::Msg) {
        self.apply(msg, Source::Direct);
    }

    /// Whether an update asked to close the application (see [`Task::quit`]) since the last call; the window closes.
    pub fn take_quit(&mut self) -> bool {
        std::mem::take(&mut self.quit)
    }

    /// The title an update asked for since the last call (see [`Task::set_title`]); the window sets it.
    pub fn take_title(&mut self) -> Option<String> {
        self.title.take()
    }

    /// The zoom (a factor of the display's scale) an update asked for since the last call (see [`Task::set_zoom`]);
    /// the window applies it.
    pub fn take_zoom(&mut self) -> Option<f32> {
        self.zoom.take()
    }

    /// The next input an update asked to be typed into the focused node (see [`Task::type_text`]).
    pub fn take_typed(&mut self) -> Option<Typed> {
        self.typed.pop_front()
    }

    /// When the next timer comes due on the clock, so a window can sleep until then and not a moment longer.
    pub fn next_timer_ms(&self) -> Option<u64> {
        self.timers
            .iter()
            .filter_map(Timer::due)
            .chain(self.wakes_ms())
            .chain(self.held.as_ref().and_then(hold::Held::due_ms))
            .chain(self.other_windows_wake_at())
            .min()
    }
}
