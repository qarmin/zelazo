use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use rustc_hash::FxHashSet;
use zelazo_ir::{InputMode, NodeKey};
use zelazo_theme::{Color, ControlSizes, Theme, Typography};

mod direction;
mod laid;
mod palettes;
mod pictures;
mod pointer;
mod text;
mod visible;
mod window;

use laid::Laid;
pub use laid::{LaidReads, LaidSizes};
use pictures::Pictures;

use crate::{
    memo::MemoStore,
    ui::{Composition, ScrollOffset, TextCursor, UiStore},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
}

impl Space {
    pub const fn token_name(self) -> &'static str {
        match self {
            Self::Xs => "xs",
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radius {
    Sm,
    Md,
    Lg,
    Full,
}

impl Radius {
    pub const fn token_name(self) -> &'static str {
        match self {
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Full => "full",
        }
    }
}

/// Text measuring for views that place things inside text (a caret, a selection, a click). The shell brings the
/// engine that also shapes the text for painting, so a view and the picture always agree.
pub trait TextMetrics: Send + Sync {
    /// Where a caret stands before each `char` of the one-line `text` and after the last: `chars + 1` offsets.
    fn caret_offsets(&self, text: &str, typography: &Typography) -> Arc<[f32]>;

    /// Where a caret stands in `text` wrapped at `width`: `chars + 1` places, each `(x, line)`. `None` from metrics
    /// that cannot wrap.
    fn wrapped_carets(&self, _text: &str, _typography: &Typography, _width: f32) -> Option<Arc<[(f32, u32)]>> {
        None
    }
}

/// What a view may read besides the application state: the active theme, so widgets can use its spacing and radii.
/// Changing the theme rebuilds the view, which is how a style changes on the fly without touching the state.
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

#[derive(Default)]
struct FocusOnShow {
    /// What the last finished build asked.
    last: BTreeSet<NodeKey>,
    /// What the build under way asked so far, in order.
    asked: Vec<NodeKey>,
}

#[derive(Clone)]
pub struct ViewCx {
    theme: Arc<Theme>,
    /// The spacing and radii of the theme by token, so that asking for one does not hash a string (a tree asks per row).
    spaces: [f32; 5],
    radii: [f32; 4],
    controls: ControlSizes,
    /// The direction of the subtree being built (`directed`).
    direction: zelazo_ir::WritingDirection,
    scroll: Arc<BTreeMap<NodeKey, ScrollOffset>>,
    /// The last scroll request applied per node (see `Element::scroll_to`).
    scroll_requests: Arc<BTreeMap<NodeKey, u64>>,
    laid: Laid,
    pictures: Pictures,
    /// The nodes a view asks `size` of, whose laid out sizes join `LaidSizes::boxes`; shared by every clone.
    measured: Arc<Mutex<Measured>>,
    /// The themes subtrees are built in (`themed`); shared by every clone and every window.
    palettes: Arc<Mutex<palettes::Palettes>>,
    /// The nodes a view asks to have the focus when they show, in the order asked; shared by every clone.
    focus_on_show: Arc<Mutex<FocusOnShow>>,
    text_metrics: Option<Arc<dyn TextMetrics>>,
    focus: Option<NodeKey>,
    /// The focus ring shows: the keyboard moved the focus (see `UiStore::focus_visible`).
    focus_visible: bool,
    focus_field: Option<FocusField>,
    keyboard_pan: f32,
    /// Set once a view asks for the keyboard pan: only then is the pan worked out and its change built again.
    pan_read: Arc<AtomicBool>,
    text: Arc<BTreeMap<NodeKey, TextCursor>>,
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
    pointer: Option<(f32, f32)>,
    /// The nodes a view asks where the pointer is over: only a move over one of them builds the view again.
    pointer_read: Arc<Mutex<BTreeSet<NodeKey>>>,
    /// The nodes whose scroll offset the build asked: only their scrolling builds the view again. Hashed: every text
    /// field asks for its own in every build, and a page has a thousand of them.
    scroll_read: Arc<Mutex<FxHashSet<NodeKey>>>,
    now_ms: u64,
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
    window: (f32, f32),
    safe_area: zelazo_ir::Edges<f32>,
    system_accent: Option<Color>,
    window_frame: crate::WindowFrame,
    /// Set once a view asks for the window size or the safe area: only then does a change build it again.
    window_read: Arc<AtomicBool>,
}

impl ViewCx {
    pub fn new(theme: Theme) -> Self {
        let (spaces, radii) = scales(&theme);
        Self {
            controls: ControlSizes::of(&theme),
            direction: zelazo_ir::WritingDirection::Ltr,
            theme: Arc::new(theme),
            spaces,
            radii,
            scroll: Arc::default(),
            scroll_requests: Arc::default(),
            laid: Laid::default(),
            pictures: Pictures::default(),
            measured: Arc::default(),
            palettes: Arc::default(),
            focus_on_show: Arc::default(),
            text_metrics: None,
            focus: None,
            focus_visible: false,
            focus_field: None,
            keyboard_pan: 0.0,
            pan_read: Arc::default(),
            text: Arc::default(),
            composition: None,
            focus_read: Arc::default(),
            hover: None,
            hover_read: Arc::default(),
            pressed: None,
            pressed_read: Arc::default(),
            hover_since_ms: 0,
            pointer: None,
            pointer_read: Arc::default(),
            scroll_read: Arc::default(),
            now_ms: 0,
            wake_at: Arc::default(),
            appearances: Arc::default(),
            memo: Arc::default(),
            reads: Arc::default(),
            visible: Arc::default(),
            still: false,
            window: (0.0, 0.0),
            safe_area: zelazo_ir::Edges::all(0.0),
            system_accent: None,
            window_frame: crate::WindowFrame::default(),
            window_read: Arc::default(),
        }
    }

    /// The same context with the current scroll offsets, focus and carets of the UI store, so a view can build
    /// only what is visible and show where the caret is.
    #[must_use]
    pub(crate) fn with_ui(&self, ui: &UiStore, now_ms: u64) -> Self {
        Self {
            hover_since_ms: ui.hover_since_ms,
            now_ms,
            scroll: Arc::new(ui.scroll.clone()),
            scroll_requests: Arc::new(ui.scroll_requests.clone()),
            focus: ui.focus.clone(),
            focus_visible: ui.focus_visible,
            keyboard_pan: ui.keyboard_pan,
            text: Arc::new(ui.text.clone()),
            composition: ui.composition.clone(),
            hover: ui.hover.clone(),
            pressed: ui.pressed.clone(),
            pointer: ui.pointer,
            // What the build about to run asks for, not what an earlier one did: a page without a chart, a tooltip
            // or a caret stops being built on every move of the pointer or the focus.
            pointer_read: Arc::default(),
            scroll_read: Arc::default(),
            hover_read: Arc::default(),
            pressed_read: Arc::default(),
            focus_read: Arc::default(),
            pan_read: Arc::default(),
            window_read: Arc::default(),
            ..self.clone()
        }
    }

    /// Whether a view that looked at the focus, a caret or the hovered node was built from other values than the
    /// store has now.
    pub(crate) fn focus_is_stale(&self, ui: &UiStore) -> bool {
        let focus = self.focus_read.load(Ordering::Relaxed)
            && (self.focus != ui.focus
                || self.focus_visible != ui.focus_visible
                || *self.text != ui.text
                || self.composition != ui.composition);
        let pan = self.pan_read.load(Ordering::Relaxed) && self.keyboard_pan.to_bits() != ui.keyboard_pan.to_bits();
        let pointer = self.reads_pointer() && self.pointer != ui.pointer;
        let pressed = self.pressed_read.load(Ordering::Relaxed) && self.pressed != ui.pressed;
        pointer || focus || pressed || pan || (self.hover_read.load(Ordering::Relaxed) && self.hover != ui.hover)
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

    /// Moves the keyboard focus to the node with this key on the first build that asks for it, as an HTML
    /// `autofocus` or a dialog that focuses its first field: the field of a dialog that opens, the selected date of a
    /// calendar. A build that stops asking forgets the key, so the next one that asks moves the focus again.
    pub fn focus_on_show(&self, key: &str) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let mut focus = self
            .focus_on_show
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let key = NodeKey::new(key);
        if !focus.asked.contains(&key) {
            focus.asked.push(key);
        }
    }

    /// The first node the build just done asked to focus that the build before did not ask; the next builds compare
    /// with this one.
    pub(crate) fn end_focus_on_show(&self) -> Option<NodeKey> {
        let mut focus = self
            .focus_on_show
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let asked = std::mem::take(&mut focus.asked);
        let shown = asked.iter().find(|key| !focus.last.contains(*key)).cloned();
        focus.last = asked.into_iter().collect();
        shown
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
        self.scroll_requests.get(&NodeKey::new(key)) != Some(&request)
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
        let key = NodeKey::new(key);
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

    /// Spacing in pixels; every validated theme defines all five, 0 only appears for a hand-built `Theme`.
    pub fn space(&self, space: Space) -> f32 {
        self.spaces.get(space as usize).copied().unwrap_or(0.0)
    }

    /// How large the stock controls are in this theme.
    pub fn controls(&self) -> ControlSizes {
        self.controls
    }

    pub fn radius(&self, radius: Radius) -> f32 {
        self.radii.get(radius as usize).copied().unwrap_or(0.0)
    }
}

fn scales(theme: &Theme) -> ([f32; 5], [f32; 4]) {
    let space = |space: Space| theme.space.get(space.token_name()).copied().unwrap_or(0.0);
    let radius = |radius: Radius| theme.radius.get(radius.token_name()).copied().unwrap_or(0.0);
    (
        [Space::Xs, Space::Sm, Space::Md, Space::Lg, Space::Xl].map(space),
        [Radius::Sm, Radius::Md, Radius::Lg, Radius::Full].map(radius),
    )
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
    fn spacing_and_radii_come_from_the_theme() {
        let cx = ViewCx::default();
        assert_eq!(
            (cx.space(Space::Xs), cx.space(Space::Md), cx.space(Space::Xl)),
            (4.0, 12.0, 24.0)
        );
        assert_eq!(
            (cx.radius(Radius::Sm), cx.radius(Radius::Md), cx.radius(Radius::Full)),
            (4.0, 6.0, 9999.0)
        );
    }

    #[test]
    fn debug_shows_cheap_fields_without_marking_them_read() {
        let cx = ViewCx::default();
        let shown = format!("{cx:?}");
        assert!(shown.starts_with("ViewCx { theme: \"dark\", focus: None"), "{shown}");
        assert!(shown.ends_with(", .. }"), "{shown}");
        assert!(!cx.focus_read.load(Ordering::Relaxed));
    }

    #[test]
    fn a_theme_without_a_token_gives_zero_instead_of_failing() {
        let mut theme = Theme::dark();
        theme.space.clear();
        assert_eq!(ViewCx::new(theme).space(Space::Md), 0.0);
    }
}
