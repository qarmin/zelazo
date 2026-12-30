use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use rustc_hash::FxHashSet;
use zelazo_ir::{InputMode, Node, NodeKey, Room, Size, TextAlign, WritingDirection};
use zelazo_theme::{Color, ControlSizes, Theme, Typography};

mod apart;
mod direction;
mod laid;
mod on_show;
mod palettes;
mod pictures;
mod pointer;
mod scales;
mod scope;
mod text;
mod visible;
mod window;

use laid::Laid;
pub use laid::{LaidReads, LaidSizes};
use on_show::Asked;
use pictures::Pictures;
use scales::scales;
pub use scales::{Radius, Space};

use crate::{
    clock::Clock,
    memo::MemoStore,
    scroll_request::AppliedScroll,
    ui::{Composition, ScrollOffset, TextCursor, UiStore},
};

/// Text measuring for views that place things inside text (a caret, a selection, a click). The shell brings the
/// engine that also shapes the text for painting, so a view and the picture always agree.
pub trait TextMetrics: Send + Sync {
    /// Where a caret stands before each `char` of the one-line `text` and after the last: `chars + 1` offsets.
    /// `direction` is that of the area the text is painted in, here and below.
    fn caret_offsets(&self, text: &str, typography: &Typography, direction: WritingDirection) -> Arc<[f32]>;

    /// Where a caret stands in `text` wrapped at `width`: `chars + 1` places, each `(x, line)`. `None` from metrics
    /// that cannot wrap.
    fn wrapped_carets(
        &self,
        _text: &str,
        _typography: &Typography,
        _width: f32,
        _align: TextAlign,
        _direction: WritingDirection,
    ) -> Option<Arc<[(f32, u32)]>> {
        None
    }

    /// The parts of its lines the `chars` of `text` cover, each `(line, left, right)`, from left to right on a line:
    /// several where the text changes its direction. `wrapped` is as for `wrapped_carets`; without it there is one
    /// line. `None` from metrics that do not know.
    fn selected_spans(
        &self,
        _text: &str,
        _typography: &Typography,
        _chars: &Range<usize>,
        _wrapped: Option<(f32, TextAlign)>,
        _direction: WritingDirection,
    ) -> Option<Vec<(u32, f32, f32)>> {
        None
    }

    /// Where `parts` (byte ranges) of `text` stand in a text node `width` wide that breaks words: for each piece of a line
    /// a part covers, which part it is and its left, top, right and bottom edge. `None` from metrics that do not know.
    fn part_boxes(
        &self,
        _text: &str,
        _typography: &Typography,
        _parts: &[Range<u32>],
        _placed: (f32, TextAlign, WritingDirection),
    ) -> Option<Vec<(usize, [f32; 4])>> {
        None
    }

    /// How large a tree is in `room` with the type of `theme` (see `ViewCx::measure`). `None` from metrics that
    /// cannot lay out.
    fn tree_size(&self, _root: &Node, _theme: &Arc<Theme>, _room: Room) -> Option<Size<f32>> {
        None
    }
}

/// The node with the keyboard focus as a view sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Focused<'a> {
    pub key: &'a str,
    pub takes_text: bool,
    /// The kind of text the node asks for (`Element::input_mode`).
    pub input_mode: InputMode,
    /// The next letter typed here starts the text or a sentence of a field with `Capitalize::Sentences`: a keyboard
    /// offers it as a capital.
    pub capital: bool,
}

/// What the view sees of the focused node that takes text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FocusField {
    pub mode: InputMode,
    pub capital: bool,
}

/// Whether the next letter after `before` starts a sentence: nothing before it, or a sentence end and a space.
pub(crate) fn starts_sentence(before: &str) -> bool {
    before.trim_start().is_empty() || [". ", "! ", "? "].iter().any(|end| before.ends_with(end))
}

/// How often a view that animates is built again, on the application clock.
const FRAME_MS: u64 = 16;

#[derive(Default)]
struct Appearances {
    /// What the last finished build asked about, and since when.
    shown: BTreeMap<NodeKey, u64>,
    /// What the build under way asked about so far.
    asked: BTreeMap<NodeKey, u64>,
}

#[derive(Default)]
struct Measured {
    /// What the last finished build asked the size of.
    last: BTreeSet<NodeKey>,
    /// What the build under way asked so far.
    asked: BTreeSet<NodeKey>,
}

/// What a view may read besides the application state: the active theme, so widgets can use its spacing and radii.
/// Changing the theme rebuilds the view, which is how a style changes on the fly without touching the state.
#[derive(Clone)]
pub struct ViewCx {
    theme: Arc<Theme>,
    /// The spacing and radii of the theme by token, so that asking for one does not hash a string (a tree asks per row).
    spaces: [f32; 5],
    radii: [f32; 4],
    controls: ControlSizes,
    /// The direction of the subtree being built (`directed`).
    direction: zelazo_ir::WritingDirection,
    /// What stands before the keys of the subtree being built, its separator included (`scoped`).
    scope: Option<Arc<str>>,
    pub(crate) scroll: Arc<BTreeMap<NodeKey, ScrollOffset>>,
    /// The last scroll request applied per node (see `Element::scroll_to`).
    scroll_requests: Arc<BTreeMap<NodeKey, AppliedScroll>>,
    pub(crate) ends: Arc<crate::ends::Ends>,
    /// The nodes the build under way keeps at their end; shared by every clone.
    pub(crate) ends_asked: Arc<Mutex<BTreeMap<NodeKey, crate::ends::Ask>>>,
    /// What the build says its scrolling nodes show (`ViewCx::scroll_place`).
    pub(crate) places_asked: Arc<Mutex<BTreeMap<NodeKey, String>>>,
    pub(crate) held_rows: Arc<BTreeMap<NodeKey, crate::held_rows::Held>>,
    /// The rows the lists of the build under way built (`ViewCx::hold_rows`).
    pub(crate) rows_asked: Arc<Mutex<BTreeMap<NodeKey, crate::held_rows::Ask>>>,
    pub(crate) far_starts_asked: Arc<Mutex<std::collections::BTreeSet<NodeKey>>>,
    laid: Laid,
    pictures: Pictures,
    /// The nodes a view asks `size` of, whose laid out sizes join `LaidSizes::boxes`; shared by every clone.
    measured: Arc<Mutex<Measured>>,
    /// The themes subtrees are built in (`themed`); shared by every clone and every window.
    palettes: Arc<Mutex<palettes::Palettes>>,
    /// What a view asks for once, when a node shows; shared by every clone.
    asked: Arc<Asked>,
    text_metrics: Option<Arc<dyn TextMetrics>>,
    /// The texts are shown as a longer language would have them once the view is built, which `measure` has to know.
    pub(crate) longer_texts: bool,
    focus: Option<NodeKey>,
    /// The focus ring shows: the keyboard moved the focus (see `UiStore::focus_visible`).
    focus_visible: bool,
    /// What an open menu took the focus from.
    menu_opener: Option<NodeKey>,
    focus_field: Option<FocusField>,
    keyboard_pan: f32,
    /// Set once a view asks for the keyboard pan: only then is the pan worked out and its change built again.
    pan_read: Arc<AtomicBool>,
    text: Arc<BTreeMap<NodeKey, TextCursor>>,
    typed_in: Option<NodeKey>,
    composition: Option<Composition>,
    /// Set once a view reads the focus or a caret: only then do their changes build the view again.
    focus_read: Arc<AtomicBool>,
    hover: Option<NodeKey>,
    /// Set once a view asks what is hovered: only then does the pointer moving between nodes build it again.
    hover_read: Arc<AtomicBool>,
    pressed: Option<NodeKey>,
    /// Set once a view asks what is pressed: only then does a press going down or up build it again.
    pressed_read: Arc<AtomicBool>,
    hover_since_ms: u64,
    hints: crate::hints::Hints,
    /// The nodes a view asks `shows_hint` of: only a pointer over them builds the view again.
    hints_asked: Arc<Mutex<BTreeSet<NodeKey>>>,
    pointer: Option<(f32, f32)>,
    carried: Option<crate::Carried>,
    /// Set once a view asks what is dragged: only then does a step of the drag build it again.
    carried_read: Arc<AtomicBool>,
    /// The nodes a view asks where the pointer is over: only a move over one of them builds the view again.
    pointer_read: Arc<Mutex<BTreeSet<NodeKey>>>,
    /// The nodes whose scroll offset the build asked: only their scrolling builds the view again. Hashed: every text
    /// field asks for its own in every build, and a page has a thousand of them.
    scroll_read: Arc<Mutex<FxHashSet<NodeKey>>>,
    now_ms: u64,
    clock: Clock,
    /// The earliest time a view asked to be built again (a tooltip that is not due yet); shared by every clone, so
    /// the runtime reads what the build asked for.
    wake_at: Arc<Mutex<Option<u64>>>,
    /// When the nodes a view asks `appearing` about came into it; shared by every clone.
    appearances: Arc<Mutex<Appearances>>,
    /// The subtrees `memo` keeps from one view to the next; shared by every clone.
    pub(crate) memo: Arc<Mutex<MemoStore>>,
    /// Counts what views read that changes without the application's say: a `memo` that reads any is not kept.
    pub(crate) reads: Arc<AtomicU64>,
    /// The rows virtual lists showed in the builds since the runtime last took them; shared by every clone.
    visible: Arc<Mutex<BTreeMap<NodeKey, std::ops::Range<usize>>>>,
    still: bool,
    window: crate::WindowState,
    safe_area: zelazo_ir::Edges<f32>,
    system_accent: Option<Color>,
    /// Set once a view asks for the window or the safe area: only then does a change build it again.
    window_read: Arc<AtomicBool>,
}

impl ViewCx {
    pub fn new(theme: Theme) -> Self {
        let (spaces, radii) = scales(&theme);
        Self {
            controls: ControlSizes::of(&theme),
            direction: zelazo_ir::WritingDirection::Ltr,
            scope: None,
            theme: Arc::new(theme),
            spaces,
            radii,
            scroll: Arc::default(),
            scroll_requests: Arc::default(),
            ends: Arc::default(),
            ends_asked: Arc::default(),
            places_asked: Arc::default(),
            held_rows: Arc::default(),
            rows_asked: Arc::default(),
            far_starts_asked: Arc::default(),
            laid: Laid::default(),
            pictures: Pictures::default(),
            measured: Arc::default(),
            palettes: Arc::default(),
            asked: Arc::default(),
            text_metrics: None,
            longer_texts: false,
            focus: None,
            focus_visible: false,
            menu_opener: None,
            focus_field: None,
            keyboard_pan: 0.0,
            pan_read: Arc::default(),
            text: Arc::default(),
            typed_in: None,
            composition: None,
            focus_read: Arc::default(),
            hover: None,
            hover_read: Arc::default(),
            pressed: None,
            pressed_read: Arc::default(),
            hover_since_ms: 0,
            hints: crate::hints::Hints::default(),
            hints_asked: Arc::default(),
            pointer: None,
            carried: None,
            carried_read: Arc::default(),
            pointer_read: Arc::default(),
            scroll_read: Arc::default(),
            now_ms: 0,
            clock: Clock::default(),
            wake_at: Arc::default(),
            appearances: Arc::default(),
            memo: Arc::default(),
            reads: Arc::default(),
            visible: Arc::default(),
            still: false,
            window: crate::WindowState::default(),
            safe_area: zelazo_ir::Edges::all(0.0),
            system_accent: None,
            window_read: Arc::default(),
        }
    }

    /// The same context with the current scroll offsets, focus and carets of the UI store, so a view can build
    /// only what is visible and show where the caret is.
    #[must_use]
    pub(crate) fn with_ui(&self, ui: &UiStore, clock: &Clock) -> Self {
        Self {
            hover_since_ms: ui.hover_since_ms,
            hints: ui.hints.clone(),
            hints_asked: Arc::default(),
            now_ms: clock.now_ms(),
            clock: clock.clone(),
            scroll: Arc::new(ui.scroll.clone()),
            scroll_requests: Arc::new(ui.scroll_requests.clone()),
            ends: Arc::new(ui.ends.clone()),
            held_rows: Arc::clone(&ui.held_rows),
            focus: ui.focus.clone(),
            focus_visible: ui.focus_visible,
            menu_opener: ui.menu_opener().cloned(),
            keyboard_pan: ui.keyboard_pan,
            text: Arc::new(ui.text.clone()),
            typed_in: ui.typed_in.clone(),
            composition: ui.composition.clone(),
            hover: ui.hover.clone(),
            pressed: ui.pressed.clone(),
            pointer: ui.pointer,
            carried: ui.carried.clone(),
            // What the build about to run asks for, not what an earlier one did: a page without a chart, a tooltip
            // or a caret stops being built on every move of the pointer or the focus.
            pointer_read: Arc::default(),
            scroll_read: Arc::default(),
            hover_read: Arc::default(),
            carried_read: Arc::default(),
            pressed_read: Arc::default(),
            focus_read: Arc::default(),
            pan_read: Arc::default(),
            window_read: Arc::default(),
            laid: self.laid.for_a_build(),
            ..self.clone()
        }
    }

    /// Whether a view that looked at the focus, a caret or the hovered node was built from other values than the
    /// store has now.
    pub(crate) fn focus_is_stale(&self, ui: &UiStore) -> bool {
        let focus = self.focus_read.load(Ordering::Relaxed)
            && (self.focus != ui.focus
                || self.focus_visible != ui.focus_visible
                || self.menu_opener.as_ref() != ui.menu_opener()
                || *self.text != ui.text
                || self.typed_in != ui.typed_in
                || self.composition != ui.composition);
        let pan = self.pan_read.load(Ordering::Relaxed) && self.keyboard_pan.to_bits() != ui.keyboard_pan.to_bits();
        let pointer = self.reads_pointer() && self.pointer != ui.pointer;
        let pressed = self.pressed_read.load(Ordering::Relaxed) && self.pressed != ui.pressed;
        let carried = self.carried_read.load(Ordering::Relaxed) && self.carried != ui.carried;
        carried
            || pointer
            || focus
            || pressed
            || pan
            || (self.reads_hints() && self.hints.shown(self.now_ms) != ui.hints.shown(self.clock.now_ms()))
            || (self.hover_read.load(Ordering::Relaxed) && self.hover != ui.hover)
    }

    /// Whether the last build asked where this node is scrolled to, so scrolling it is worth building the view again.
    pub fn reads_scroll_of(&self, key: &NodeKey) -> bool {
        self.scroll_read
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains(key)
    }

    /// Whether a view asked for the keyboard pan, so it is worth working out after a layout.
    pub fn reads_keyboard_pan(&self) -> bool {
        self.pan_read.load(Ordering::Relaxed)
    }

    /// The nodes the build just done asked `size` of are the ones measured after the next layouts.
    pub(crate) fn end_measured(&self) {
        let mut measured = self.measured.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        measured.last = std::mem::take(&mut measured.asked);
    }

    /// The nodes whose laid out size the last finished build asked for.
    pub(crate) fn measured(&self) -> Vec<NodeKey> {
        let measured = self.measured.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        measured.last.iter().cloned().collect()
    }

    /// The application's clock, for a handler that puts the time of an event into its message. A view that shows the
    /// time needs a timer: nothing builds it again when the clock moves.
    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    fn wake_at(&self, due: u64) {
        let mut wake = self.wake_at.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *wake = Some(wake.map_or(due, |earlier| earlier.min(due)));
    }

    /// Takes the earliest time a build asked to be built again.
    pub(crate) fn take_wake(&self) -> Option<u64> {
        self.wake_at
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    /// Whether `request` is one the framework has not applied to this node yet. A view that keeps something in sight
    /// must place its content for the revealed position only then; afterwards the offset (and the user's wheel) rule.
    pub fn is_new_scroll_request(&self, key: &str, request: u64) -> bool {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.scroll_requests.get(&self.key(key)).map(|last| last.request) != Some(request)
    }

    pub(crate) fn set_focus_field(&mut self, field: Option<FocusField>) {
        self.focus_field = field;
    }

    pub(crate) fn reads_focus(&self) -> bool {
        self.focus_read.load(Ordering::Relaxed)
    }

    /// The same context for another theme; what is known about scrolling and sizes stays.
    #[must_use]
    pub(crate) fn with_theme(&self, theme: Theme) -> Self {
        self.forget_memos();
        let (spaces, radii) = scales(&theme);
        Self {
            controls: ControlSizes::of(&theme),
            theme: Arc::new(theme),
            spaces,
            radii,
            ..self.clone()
        }
    }

    /// A context for a window just opened: the theme and the text engine of this one, nothing a view read.
    pub(crate) fn for_another_window(&self) -> Self {
        Self {
            theme: Arc::clone(&self.theme),
            spaces: self.spaces,
            radii: self.radii,
            controls: self.controls,
            palettes: Arc::clone(&self.palettes),
            text_metrics: self.text_metrics.clone(),
            still: self.still,
            system_accent: self.system_accent,
            ..Self::default()
        }
    }

    /// Whether the screen is to stand: a picture (`--png`), a window opened with `--still` or told `window {still}`.
    /// What animates by itself (a spinner, a pulsing progress bar, a clock on screen) shows its first frame then, so
    /// two pictures of the same state are the same pixels. Motions that answer input still run.
    pub fn still(&self) -> bool {
        self.still
    }

    pub(crate) fn set_still(&mut self, still: bool) {
        self.forget_memos();
        self.still = still;
    }

    pub(crate) fn shared_theme(&self) -> Arc<Theme> {
        Arc::clone(&self.theme)
    }

    /// Where the node with this key is scrolled to right now; zero for a node that was never scrolled. A view that
    /// asks is built again when that node scrolls, one that never asks is not (the offset moves the laid out nodes).
    pub fn scroll(&self, key: &str) -> ScrollOffset {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let key = self.key(key);
        let offset = self.scroll.get(&key).copied().unwrap_or_default();
        self.scroll_read
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key);
        offset
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }
}

impl Default for ViewCx {
    fn default() -> Self {
        Self::new(Theme::dark())
    }
}

impl std::fmt::Debug for ViewCx {
    // Reads the fields directly: the getters would mark them as read and make the view rebuild on their changes.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewCx")
            .field("theme", &self.theme.name)
            .field("focus", &self.focus)
            .field("hover", &self.hover)
            .field("pressed", &self.pressed)
            .field("now_ms", &self.now_ms)
            .field("still", &self.still)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_shows_cheap_fields_without_marking_them_read() {
        let cx = ViewCx::default();
        let shown = format!("{cx:?}");
        assert!(shown.starts_with("ViewCx { theme: \"dark\", focus: None"), "{shown}");
        assert!(shown.ends_with(", .. }"), "{shown}");
        assert!(!cx.focus_read.load(Ordering::Relaxed));
    }
}
