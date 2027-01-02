use serde::{Deserialize, Serialize};
use serde_json::Value;
use zelazo_ir::Role;
use zelazo_test::{Find, Pose, PoseLook, Selector};

/// Version of the request and response shapes below. A newer server only adds optional fields.
pub const PROTOCOL_FORMAT: u32 = 1;

mod explore;
mod frames;
mod input;
mod lints;
mod screenshot;
mod slow_frames;

pub use explore::{ExploreParams, ExploreResult};
pub use frames::{FramesParams, FramesResult};
pub use input::{ButtonDto, InputDto, KeyDto, ModifiersDto, ValueDto};
pub use lints::{LintDto, LintsParams, LintsResult};
pub use screenshot::{ReferenceDiffDto, ScreenshotParams, ScreenshotResult, ScreenshotSource};
pub use slow_frames::{SlowFramesParams, SlowFramesResult};

/// Names a node: `{"key": "save"}`, `{"idx": [0, 1]}`, `{"point": {"x": 10, "y": 20}}`,
/// `{"at": {"key": "chart", "x": 10, "y": 20}}` (a point of a node, from its top left corner) or
/// `{"find": {"text": "Save", "role": "button"}}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SelectorDto {
    Key(String),
    Idx(Vec<u32>),
    Point { x: f32, y: f32 },
    At { key: String, x: f32, y: f32 },
    Find(FindDto),
}

/// A node by what a user sees of it; exactly one node must fit unless `nth` picks one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FindDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contains: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// The key of the node to search in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nth: Option<usize>,
}

impl From<SelectorDto> for Selector {
    fn from(dto: SelectorDto) -> Self {
        match dto {
            SelectorDto::Key(key) => Self::key(&key),
            SelectorDto::Idx(path) => Self::Idx(path),
            SelectorDto::Point { x, y } => Self::Point(x, y),
            SelectorDto::At { key, x, y } => Self::at(&key, x, y),
            SelectorDto::Find(find) => Self::Find(Find {
                text: find.text,
                contains: find.contains,
                role: find.role,
                within: find.within.as_deref().map(zelazo_ir::NodeKey::new),
                nth: find.nth,
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionDto {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// `tree` without parameters is every node; the parameters cut it to what a reader wants.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TreeParams {
    /// Only this node and what is inside it.
    pub within: Option<SelectorDto>,
    /// Nodes that listen for events; with `text` both kinds are kept.
    pub interactive: bool,
    /// Nodes with a text or a name.
    pub text: bool,
    /// Leave out hidden nodes.
    pub visible: bool,
    /// Keep only nodes a user sees: not hidden and not cut away whole by the boxes they scroll in or by the window.
    pub on_screen: bool,
    /// Add `paint` to every node: the fill, border and text colors of this frame, a transition on its way included.
    pub paint: bool,
    /// Lines to read in place of the nodes (`TreeDump::outline`), a tenth of the size.
    pub outline: bool,
}

/// The answer of `tree`: the nodes, or with `outline` a line for each that says something.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum TreeResult {
    Dump(Box<zelazo_test::TreeDump>),
    Outline { lines: Vec<String> },
}

/// What changed on the screen: since the tree given in `before`, otherwise since the last `tree` or `diff` answer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DiffParams {
    /// A whole (unfiltered) answer of `tree` to compare the screen with.
    pub before: Option<serde_json::Value>,
    /// Also what changed in the colors the nodes are drawn with (a `before` must then be a `tree` with `paint`):
    /// after `clock` moved a little, the steps of a transition.
    pub paint: bool,
    /// Only the sentences: `changes` comes back empty, which halves an answer an agent reads anyway as `lines`.
    pub brief: bool,
}

/// An animation as a tape: an input, then the screen at moments of the application clock after it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SampleParams {
    /// What starts the animation; without it the tape shows what the clock alone does.
    #[serde(default)]
    pub input: Option<InputDto>,
    /// Milliseconds after the input, rising; `0` is the frame of the input itself.
    pub at_ms: Vec<u64>,
    /// Only what changes in this node and inside it (a spinner among a busy screen); a step where the node is not on
    /// screen sees it as empty.
    #[serde(default)]
    pub within: Option<SelectorDto>,
    /// Also the animation as numbers, every moving node's look at each moment, to compare with another run.
    #[serde(default)]
    pub tape: bool,
    /// Writes a PNG here: the part of the screen that moved, at rest and at each moment it changed, side by side;
    /// nothing when nothing moved.
    #[serde(default)]
    pub strip: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleStep {
    pub at_ms: u64,
    /// What changed since the step before (for the first one: since before the input), colors included.
    pub lines: Vec<String>,
    /// Whether a transition or a glide still wants frames after this moment.
    pub animating: bool,
    /// Whether something still glides after a release at speed (a list, a tumbler): the next steps keep moving it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gliding: bool,
    /// How long after this moment the next timer of the application comes due: an animation the application drives
    /// itself (`Task::after` frames) keeps one, while `animating` only knows the transitions of the style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer_in_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SampleResult {
    pub steps: Vec<SampleStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tape: Option<zelazo_test::Tape>,
}

/// Every reachable interactive node put through hover, press and focus on the running application, each taken back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PosesParams {
    /// Only this node and the nodes inside it.
    pub within: Option<SelectorDto>,
    /// The poses to try; all of them when empty.
    pub poses: Vec<Pose>,
    /// Writes `<path>.png` (a row per node: at rest, then each pose) and `<path>.json` (every look).
    pub path: Option<String>,
    /// Only the problems, without what each pose changed.
    pub brief: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PosesResult {
    /// How many node and pose pairs were looked at.
    pub visited: usize,
    /// One sentence per fault: `<key> <pose>: ...`; empty is the pass condition.
    pub problems: Vec<String>,
    /// What each pose changed, in sentences, and its faults; empty with `brief`.
    pub looks: Vec<PoseLook>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiffResult {
    /// True when there was nothing to compare with yet: the screen as it is now is what the next `diff` starts from.
    pub baseline: bool,
    /// One sentence per change, e.g. `button "Save" (save) moved 2 px down`.
    pub lines: Vec<String>,
    pub changes: Vec<zelazo_test::TreeChange>,
}

/// Blocks until `target` names a node (or, with `gone`, no node), applying what background work delivers meanwhile;
/// with `still` instead of a target, until nothing glides and no transition runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaitParams {
    #[serde(default)]
    pub target: Option<SelectorDto>,
    #[serde(default)]
    pub gone: bool,
    /// Moves the application clock a frame (`advance_ms`, 16 when left out) at a time until no glide and no
    /// transition wants another frame; `timeout_ms` and `elapsed_ms` are then milliseconds of that clock.
    #[serde(default)]
    pub still: bool,
    /// Real milliseconds to wait at most; 5000 when left out.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    /// Move the application clock by this much before every look, for applications whose timers run on it.
    #[serde(default)]
    pub advance_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitResult {
    /// The node that appeared; none when the wait was for it to go.
    pub key: Option<String>,
    pub elapsed_ms: u64,
    pub applied_messages: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClockParams {
    /// Move the application clock forward by this many milliseconds and deliver finished tasks.
    pub advance_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockResult {
    pub now_ms: u64,
    pub applied_messages: usize,
}

/// Switches the theme to a built-in one (`"dark"`, `"light"`), `"system"` (light, dark or high contrast as the desktop prefers), `"system-accent"` (the same with the desktop accent color), a
/// theme file in TOML text, or a theme file by its path; a file with `[light]` and `[dark]` follows the desktop too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ThemeDto {
    Builtin(String),
    Toml(String),
    Path(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[derive(Default)]
pub struct SetParams {
    pub theme: Option<ThemeDto>,
    /// Change one node, or take its changes back.
    pub node: Option<NodeSetDto>,
    /// Take back the changes of every node.
    pub reset_nodes: bool,
}

/// `{"target": {"key": "save"}, "patch": {"layout": {"gap": 12}}}` or `{"target": ..., "reset": true}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeSetDto {
    pub target: SelectorDto,
    /// A JSON merge patch of the node's own fields: `name`, `description`, `state`, `layer`, `layout`, `style`,
    /// `cursor`, `kind`. `null` takes a field back to its default.
    #[serde(default)]
    pub patch: Option<Value>,
    #[serde(default)]
    pub reset: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetResult {
    pub ok: bool,
    /// The changed node as it is now, without its children.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputResult {
    /// `Debug` text of every message the application took because of the input, in order.
    pub messages: Vec<String>,
    /// What a key press did: `ignored`, `focus_moved`, `message`, `edited` or `caret_moved`.
    pub outcome: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LogParams {
    /// Only the messages after the one with this `seq`: what came since the last look.
    pub after: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntryDto {
    pub seq: u64,
    pub time_ms: u64,
    pub source: String,
    pub message: String,
}

/// The method only a window answers (`zelazo-shell`); `hello` lists it when the server runs in one.
pub const WINDOW_METHOD: &str = "window";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloResult {
    pub protocol_format: u32,
    pub window: (u32, u32),
    pub theme: String,
    pub methods: Vec<String>,
    /// Every open window, the main one (id 0) first; `params.window` of any request picks one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<OpenWindow>,
}

/// A window of the application: the main one, or one it opened (`App::windows`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenWindow {
    pub id: u32,
    pub title: String,
    pub width: u32,
    pub height: u32,
}

/// Without `screen` and `state` the registered screen states are listed; with both, that state is photographed in the
/// current theme and window without touching the running application.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScreensParams {
    pub screen: Option<String>,
    pub state: Option<String>,
    /// Pixels a unit of layout for the shot; the harness's own scale when left out.
    #[serde(default)]
    pub scale: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenDto {
    pub screen: String,
    pub state: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenShotDto {
    pub screen: String,
    pub state: String,
    pub theme: String,
    pub png: ScreenshotResult,
    pub tree: serde_json::Value,
    pub stats: serde_json::Value,
    pub errors: usize,
    pub warnings: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreensResult {
    List(Vec<ScreenDto>),
    Shot(Box<ScreenShotDto>),
}

/// A log as `record` returned it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayParams {
    pub log: serde_json::Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayResult {
    pub applied: usize,
    /// Nodes changed with `set` while the log was recorded; not applied, so the replayed screen lacks them.
    pub skipped_live: usize,
}

/// With `text` the clipboard of this run is set first; the result is what it holds afterwards.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClipboardParams {
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardResult {
    pub text: Option<String>,
}

zelazo_ir::named_enum! {
    /// The methods the control protocol answers; a request's `method` is parsed into one before anything else.
    pub enum Method: "method" {
        Hello => "hello",
        Tree => "tree",
        Stats => "stats",
        Diagnostics => "diagnostics",
        Screenshot => "screenshot",
        Input => "input",
        Clock => "clock",
        Set => "set",
        Log => "log",
        Screens => "screens",
        Record => "record",
        Replay => "replay",
        Clipboard => "clipboard",
        Ui => "ui",
        Wait => "wait",
        Diff => "diff",
        Sample => "sample",
        Poses => "poses",
        Lints => "lints",
        SlowFrames => "slow_frames",
        Explore => "explore",
        Frames => "frames",
        Tray => "tray",
    }
}

/// `tray`: presses the icon (`"click"`) or an item (`{"item": "quit"}`), then answers what the tray shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TrayParams {
    pub press: Option<zelazo_app::TrayPress>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TrayResult {
    /// `null` when the application keeps nothing in the tray.
    pub tray: Option<zelazo_app::TraySpec>,
}

/// `ui`: without `set` it answers the UI state (focus, carets, scroll offsets) in its own format; with `set` it puts
/// such a state back, which is how a restarted process continues where the old one was.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiParams {
    pub set: Option<Value>,
}

#[cfg(test)]
#[path = "schema_tests.rs"]
mod tests;
