//! Windows besides the main one. Every window has a view of its own built from the one application state, with its
//! own UI state (focus, scroll, hover, carets), what its last build read, and its own changes from outside; the
//! messages, the clock, the timers and the log are shared. The runtime works on one window at a time, the active
//! one, whose state sits in its own fields; the others wait in `Surface`s and trade places with it.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use zelazo_ir::{TreeChanges, WindowId, WritingDirection};
use zelazo_theme::Theme;

use super::{App, Runtime, hold::Held};
use crate::{cx::ViewCx, element::Built, log::Source, overrides::Overrides, task::Typed, ui::UiStore};

/// A window the application wants open besides the main one (see [`App::windows`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowSpec {
    pub id: WindowId,
    pub title: String,
    /// The size it opens at, in logical pixels.
    pub width: u32,
    pub height: u32,
}

impl WindowSpec {
    pub fn new(id: WindowId, title: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            id,
            title: title.into(),
            width,
            height,
        }
    }
}

/// The state of a window that is not the active one.
pub(super) struct Surface<Msg> {
    id: WindowId,
    built: Built<Msg>,
    ui: UiStore,
    cx: ViewCx,
    changes: TreeChanges,
    wake_at: Option<u64>,
    held: Option<Held>,
    released_on_up: Option<zelazo_ir::NodeKey>,
    overrides: Overrides,
    typed: VecDeque<Typed>,
}

impl<Msg> Surface<Msg> {
    fn new(id: WindowId, cx: ViewCx) -> Self {
        Self {
            id,
            built: Built::hollow(),
            ui: UiStore::default(),
            cx,
            changes: TreeChanges::All,
            wake_at: None,
            held: None,
            released_on_up: None,
            overrides: Overrides::default(),
            typed: VecDeque::new(),
        }
    }

    pub(super) fn id(&self) -> WindowId {
        self.id
    }

    pub(super) fn ui_mut(&mut self) -> &mut UiStore {
        &mut self.ui
    }

    pub(super) fn hold_due(&self) -> Option<u64> {
        self.held.as_ref().and_then(Held::due_ms)
    }

    fn wakes_ms(&self) -> Option<u64> {
        super::hints::wakes_ms(self.wake_at, &self.cx, &self.ui)
    }

    pub(super) fn set_theme(&mut self, theme: &Theme) {
        self.cx = self.cx.with_theme(theme.clone());
    }

    pub(super) fn set_still(&mut self, still: bool) {
        self.cx.set_still(still);
    }

    pub(super) fn set_text_metrics(&mut self, metrics: std::sync::Arc<dyn crate::cx::TextMetrics>) {
        self.cx.set_text_metrics(metrics);
    }
}

/// The windows the runtime keeps besides the active one, and whether it is building all of them right now.
pub(super) struct Windows<Msg> {
    pub(super) active: WindowId,
    pub(super) others: Vec<Surface<Msg>>,
    pub(super) specs: Vec<WindowSpec>,
    pub(super) building_all: bool,
}

impl<Msg> Default for Windows<Msg> {
    fn default() -> Self {
        Self {
            active: WindowId::MAIN,
            others: Vec::new(),
            specs: Vec::new(),
            building_all: false,
        }
    }
}

impl<A: App> Runtime<A> {
    /// The open windows, the main one first, then in the order the application listed them.
    pub fn windows(&self) -> Vec<WindowId> {
        open_windows(&self.windows.specs)
    }

    /// What the application asked of an open window besides the main one.
    pub fn window_spec(&self, id: WindowId) -> Option<&WindowSpec> {
        self.windows.specs.iter().find(|spec| spec.id == id)
    }

    /// The window the runtime works on: events, focus, the view and the UI state are this window's.
    pub fn active_window(&self) -> WindowId {
        self.windows.active
    }

    /// Makes `id` the active window; false, and nothing changes, when it is not open.
    pub fn select_window(&mut self, id: WindowId) -> bool {
        if id == self.windows.active {
            return true;
        }
        let Some(index) = self.windows.others.iter().position(|surface| surface.id == id) else {
            return false;
        };
        self.trade(index);
        true
    }

    /// The user asked to close a window besides the main one: the application's answer to it is sent as a message,
    /// and the window goes when the application stops listing it. Returns whether it answered.
    pub fn close_window(&mut self, id: WindowId) -> bool {
        if id == WindowId::MAIN {
            return false;
        }
        match self.app.window_closed(id) {
            Some(msg) => {
                self.apply(msg, Source::Direct);
                true
            }
            None => false,
        }
    }

    /// The trees of every open window.
    pub fn document(&self) -> zelazo_ir::Document {
        let mut windows = Vec::with_capacity(1 + self.windows.others.len());
        let mut push = |id: WindowId, node: &zelazo_ir::Node| {
            windows.push(zelazo_ir::Window {
                id,
                title: self
                    .windows
                    .specs
                    .iter()
                    .find(|spec| spec.id == id)
                    .map(|spec| zelazo_ir::TextContent::from(spec.title.clone())),
                root: node.clone(),
            });
        };
        push(self.windows.active, &self.built.node);
        for surface in &self.windows.others {
            push(surface.id, &surface.built.node);
        }
        windows.sort_by_key(|window| window.id.0);
        zelazo_ir::Document::new(windows)
    }

    /// Swaps the active window's state with the one waiting at `index`.
    fn trade(&mut self, index: usize) {
        let Some(surface) = self.windows.others.get_mut(index) else {
            return;
        };
        std::mem::swap(&mut self.windows.active, &mut surface.id);
        std::mem::swap(&mut self.built, &mut surface.built);
        std::mem::swap(&mut self.ui, &mut surface.ui);
        std::mem::swap(&mut self.cx, &mut surface.cx);
        std::mem::swap(&mut self.changes, &mut surface.changes);
        std::mem::swap(&mut self.wake_at, &mut surface.wake_at);
        std::mem::swap(&mut self.held, &mut surface.held);
        std::mem::swap(&mut self.released_on_up, &mut surface.released_on_up);
        std::mem::swap(&mut self.overrides, &mut surface.overrides);
        std::mem::swap(&mut self.typed, &mut surface.typed);
    }

    /// The view of the active window.
    pub(super) fn view_of_active(&self) -> crate::element::Element<A::Msg> {
        let view = |cx: &crate::ViewCx| match self.windows.active {
            WindowId::MAIN => crate::hot::view(&self.app, cx),
            id => crate::hot::window_view(&self.app, id, cx),
        };
        match self.direction {
            WritingDirection::Ltr => view(&self.cx),
            WritingDirection::Rtl => self.cx.wholly_directed(WritingDirection::Rtl, view),
        }
    }

    /// After the active window was built: opens and closes windows as the application lists them, and builds every
    /// other one; a build that a build of another window starts builds only the active one.
    pub(super) fn build_other_windows(&mut self) {
        if self.windows.building_all {
            return;
        }
        self.windows.building_all = true;
        self.sync_windows();
        for index in 0..self.windows.others.len() {
            self.trade(index);
            self.build_views();
            self.trade(index);
        }
        self.windows.building_all = false;
    }

    fn sync_windows(&mut self) {
        let wanted = wanted_windows(self.app.windows());
        if self.windows.active != WindowId::MAIN && !wanted.iter().any(|spec| spec.id == self.windows.active) {
            self.select_window(WindowId::MAIN);
        }
        self.windows
            .others
            .retain(|surface| surface.id == WindowId::MAIN || wanted.iter().any(|spec| spec.id == surface.id));
        for spec in &wanted {
            let open =
                self.windows.active == spec.id || self.windows.others.iter().any(|surface| surface.id == spec.id);
            if !open {
                let cx = self.cx.for_another_window();
                self.windows.others.push(Surface::new(spec.id, cx));
            }
        }
        self.windows.specs = wanted;
        self.forget_timer_holds_of_closed();
    }

    /// When any window other than the active one asked to be built again, or the next hold of it is due.
    pub(super) fn other_windows_wake_at(&self) -> Option<u64> {
        self.windows
            .others
            .iter()
            .flat_map(|surface| surface.wakes_ms().into_iter().chain(surface.hold_due()))
            .min()
    }

    pub(super) fn other_windows_due(&self, now_ms: u64) -> bool {
        self.windows
            .others
            .iter()
            .any(|surface| surface.wakes_ms().is_some_and(|due| due <= now_ms))
    }

    pub(super) fn forget_other_windows(&mut self) {
        if self.windows.active != WindowId::MAIN {
            self.select_window(WindowId::MAIN);
        }
        self.windows.others.clear();
        self.windows.specs.clear();
        self.forget_timer_holds_of_closed();
    }
}

// The helpers below take no application type, so a program with many applications (a test binary) has one copy.

/// The open windows, the main one first, then in the order the application listed them.
fn open_windows(specs: &[WindowSpec]) -> Vec<WindowId> {
    std::iter::once(WindowId::MAIN)
        .chain(specs.iter().map(|spec| spec.id))
        .collect()
}

/// The windows an application listed besides the main one, each once.
fn wanted_windows(mut wanted: Vec<WindowSpec>) -> Vec<WindowSpec> {
    wanted.retain(|spec| spec.id != WindowId::MAIN);
    let mut seen = std::collections::HashSet::new();
    wanted.retain(|spec| seen.insert(spec.id));
    wanted
}
