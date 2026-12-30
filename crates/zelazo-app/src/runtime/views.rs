//! Building the view: from the state, again for scroll requests and sizes the layout reports, and less often while a
//! window is set up.

use zelazo_ir::{Capitalize, Code, Diagnostic, EventKind, FocusPlace, NodeKey, TreeChanges, Value, WritingDirection};

use super::{App, Runtime, repeats::first_difference};
use crate::{
    cx::{FocusField, LaidReads, LaidSizes, starts_sentence},
    element::Built,
    event::EventData,
    log::Source,
    ui::UiStore,
    update_costs::{UpdateCosts, UpdateRecord},
    view_builds::{BuildCause, ViewBuild},
    work_monitor::{Work, WorkMonitor},
};

/// How often telling the application the rows in view may change them again within one rebuild.
const MAX_VISIBLE_ROUNDS: usize = 8;

/// How often a view may be built in a row for what it asked of the framework.
const MAX_BUILDS: usize = 3;

/// What telling the application the rows in view did.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Told {
    Nobody,
    /// Every update it caused returned `Task::keep_view`.
    KeptView,
    Changed,
}

/// What a check of `Task::keep_view` compares with.
#[derive(Default)]
pub(super) struct KeptCheck {
    /// The updates that kept the view since it was built, for the report.
    pub(super) messages: Vec<String>,
    /// The clock when the view was built.
    built_ms: u64,
    /// The view was not built again yet to see whether it comes out the same.
    pub(super) unrepeated: bool,
}

/// Whether builds of the view wait for `resume_views`, and whether one was asked for meanwhile.
#[derive(Clone, Copy, Default)]
pub(super) struct Views {
    pub(super) deferred: bool,
    pub(super) stale: bool,
}

impl<A: App> Runtime<A> {
    /// From now on the view is built only when `resume_views` is called, once for everything that asked for it
    /// meanwhile; until then it stays the view built last. Setting a window up (its size, theme, fonts, the first
    /// messages and task results) would otherwise build it once per step.
    pub fn defer_views(&mut self) {
        self.views.deferred = true;
    }

    /// Builds the view once if something asked for it since `defer_views`, and builds it at once again from now on.
    pub fn resume_views(&mut self) {
        let Views { deferred, stale } = std::mem::take(&mut self.views);
        if deferred && stale {
            self.rebuild();
        }
    }

    /// The nodes whose laid out size the view asked for (`ViewCx::size`): the shell hands their sizes over with the
    /// scrolling nodes in `set_viewports`.
    pub fn measured(&self) -> Vec<NodeKey> {
        self.cx.measured()
    }

    /// Which laid out sizes any view has read so far: the shell collects only those for `set_viewports`.
    pub fn laid_reads(&self) -> LaidReads {
        self.cx.laid_reads()
    }

    /// Whether `set_viewports` with these sizes would build the view again.
    pub fn viewports_ask_for_a_view(&self, viewports: &LaidSizes) -> bool {
        self.cx.reads_other_viewports(viewports)
    }

    /// Tells the view how large its scrolling nodes, their contents and the nodes it measures came out of the layout
    /// (see `ViewCx::viewport`, `ViewCx::content`, `ViewCx::size` and `ViewCx::wrap_width`). Returns true when that
    /// made the view build again, which means the layout has to be done once more.
    pub fn set_viewports(&mut self, viewports: LaidSizes) -> bool {
        let resized = self.cx.set_viewports(viewports);
        for (key, first) in &resized {
            self.ui.repeat_scroll_request(key, *first);
        }
        let Some((first, _)) = resized.into_iter().next() else {
            return false;
        };
        self.rebuild_for(BuildCause::Size, Some(first));
        true
    }

    /// The video streams whose picture size a view read (`ViewCx::picture_size`): the shell tells only theirs.
    pub fn pictures_read(&self) -> Vec<String> {
        self.cx.pictures_read()
    }

    /// Tells the views the size the newest frame of each stream they read is shown at; builds the view again when
    /// one of them changed, and returns whether it did.
    pub fn set_picture_sizes(&mut self, sizes: std::collections::BTreeMap<String, (u32, u32)>) -> bool {
        let changed = self.cx.set_picture_sizes(sizes);
        if changed {
            self.rebuild_for(BuildCause::Picture, None);
        }
        changed
    }

    /// Builds the view again when it shows the focus or a caret and they changed since it was built; the shell calls
    /// this before a frame. Returns whether it did.
    pub fn sync_view(&mut self) -> bool {
        let stale = self.cx.focus_is_stale(&self.ui);
        if stale {
            self.rebuild_for(BuildCause::Focus, self.ui.focus.clone());
            // A field that came up in this build got its caret or selection after it.
            if self.cx.focus_is_stale(&self.ui) {
                self.rebuild_for(BuildCause::Focus, self.ui.focus.clone());
            }
        }
        stale
    }

    /// Builds the view again from the current state, theme and scroll offsets.
    pub fn refresh(&mut self) {
        self.rebuild();
    }

    /// [`Runtime::refresh`] by whoever changed something of the node with this key that the view reads.
    pub fn rebuild_for(&mut self, cause: BuildCause, key: Option<NodeKey>) {
        self.view_builds.next_is_for(cause, key);
        self.rebuild();
    }

    /// What the view of the active window was built for since this was last asked.
    pub fn take_view_builds(&mut self) -> Vec<ViewBuild> {
        self.view_builds.take()
    }

    /// From now on `monitor` knows which update or view runs, for a thread that watches it.
    pub fn monitor_work(&mut self, monitor: Option<WorkMonitor>) {
        self.monitor = monitor;
    }

    /// What the updates since `take_update_costs` cost so far.
    pub fn update_costs(&self) -> &UpdateCosts {
        &self.update_costs
    }

    /// What the updates since this was last asked cost.
    pub fn take_update_costs(&mut self) -> UpdateCosts {
        std::mem::take(&mut self.update_costs)
    }

    /// Keeps every update with the start of its message from now on, for `take_update_records`; whoever asks for it
    /// takes them often, since they are kept until then.
    pub fn record_updates(&mut self, on: bool) {
        self.update_records = on.then(Vec::new);
    }

    /// The updates since this was last asked, oldest first; none unless `record_updates` asked for them.
    pub fn take_update_records(&mut self) -> Vec<UpdateRecord> {
        self.update_records.as_mut().map_or_default(std::mem::take)
    }

    /// The application's code changed under it (a hot patch): every view is built anew, remembered subtrees too.
    pub fn code_changed(&mut self) {
        self.rebuild_from_nothing();
    }

    /// Shows the texts of the active window as a longer language would have them ([`zelazo_ir::pseudo_tree`]), to see
    /// what the layout does with them.
    pub fn set_longer_texts(&mut self, longer: bool) {
        if self.overrides.longer_texts != longer {
            self.overrides.longer_texts = longer;
            self.cx.longer_texts = longer;
            self.rebuild_from_nothing();
        }
    }

    /// Which way the views of every window run where they do not say it themselves ([`crate::ViewCx::directed`]): an
    /// application in a language written from the right, or any screen turned round to see what does not turn with it.
    pub fn set_direction(&mut self, direction: WritingDirection) {
        if self.direction != direction {
            self.direction = direction;
            self.rebuild_from_nothing();
        }
    }

    pub fn direction(&self) -> WritingDirection {
        self.direction
    }

    /// A view remembered from before carries the changes set on its nodes from outside, so when those change the
    /// whole view is built.
    pub(super) fn rebuild_from_nothing(&mut self) {
        self.cx.forget_memos();
        self.rebuild();
        self.changes = TreeChanges::All;
    }

    /// Builds the views, and again while telling the application which rows of its virtual lists are in view makes
    /// it change what it shows.
    pub(super) fn rebuild(&mut self) {
        for round in 1..=MAX_VISIBLE_ROUNDS {
            self.rebuild_once();
            // The last round tells nobody: what an update changed would be left unbuilt.
            if self.views.deferred || round == MAX_VISIBLE_ROUNDS {
                break;
            }
            match self.tell_visible() {
                Told::Nobody => break,
                Told::KeptView => {
                    self.keep_view();
                    break;
                }
                Told::Changed => self.view_builds.next_is_for(BuildCause::Visible, None),
            }
        }
    }

    /// The view stays after updates that returned `Task::keep_view`; when kept views are checked it is built anyway
    /// and a difference is reported.
    pub(super) fn keep_view(&mut self) {
        if self.views.deferred {
            return;
        }
        let Some(kept) = self.kept_check.as_mut().map(std::mem::take) else {
            return;
        };
        // a frame builds a view whose focus went stale again first (`sync_view`), so the kept view is that one
        self.sync_view();
        let before = self.built.node.clone();
        let spent = self.view_us;
        self.rebuild();
        // A window without checks would not have built it.
        self.view_us = spent;
        // a view that reads the clock may differ from one built earlier without any update (a timer that kept it)
        let same_time = kept.built_ms == self.clock.now_ms();
        if same_time && let Some(first) = first_difference(&before, &self.built.node) {
            let message = format!(
                "an update returned Task::keep_view, but the view built after it differs from the one before, first \
                 at {first}; the updates that kept it: {}",
                kept.messages.join(", ")
            );
            self.task_diagnostics
                .push(Diagnostic::new(Code::KeptViewChanged, message).hint(
                "return Task::keep_view only when the update changed nothing the view reads (nor the view the clock)",
            ));
        }
    }

    /// Whether every view is checked, which costs further builds: one after an update that kept the view must come out
    /// as the one before (`W-APP-007`), one built again for its frame as it did (`Self::check_view_repeats`). The harness does it for every frame it checks, a window only when asked to.
    pub fn check_views(&mut self, check: bool) {
        if check != self.kept_check.is_some() {
            self.kept_check = check.then(KeptCheck::default);
        }
    }

    /// Hands the rows of each virtual list that changed since the application was told to its `on_visible` handler.
    fn tell_visible(&mut self) -> Told {
        let mut told = Told::Nobody;
        // A list that left the view is told its rows again when it comes back.
        let handlers = &self.built.handlers;
        self.visible_told
            .retain(|key, _| handlers.contains_key(&(key.clone(), EventKind::Visible)));
        for (key, rows) in self.cx.take_visible() {
            let handler = self.built.handlers.get(&(key.clone(), EventKind::Visible));
            if handler.is_none() || self.visible_told.get(&key) == Some(&rows) {
                continue;
            }
            let data = EventData::Visible {
                start: rows.start,
                end: rows.end,
            };
            let msg = handler.and_then(|handler| handler.call(&data));
            self.visible_told.insert(key.clone(), rows);
            if self.replaying {
                continue;
            }
            if let Some(msg) = msg {
                let source = Source::Event {
                    key,
                    event: EventKind::Visible,
                };
                if let Some(theme) = self.update_only(msg, source) {
                    self.set_theme_choice(theme);
                    told = Told::Changed;
                } else if !self.kept_view {
                    told = Told::Changed;
                } else if told == Told::Nobody {
                    told = Told::KeptView;
                }
            }
        }
        told
    }

    fn rebuild_once(&mut self) {
        if self.views.deferred {
            self.views.stale = true;
            self.view_builds.forget_next();
            return;
        }
        if let Some(kept) = &mut self.kept_check {
            kept.messages.clear();
            kept.built_ms = self.clock.now_ms();
        }
        let started = web_time::Instant::now();
        let building = crate::memo::Building::start();
        let running = self.monitor.as_ref().map(|monitor| monitor.begin(Work::View));
        self.build_views();
        self.build_other_windows();
        if self.nest_new_palettes() {
            self.view_builds.next_is_for(BuildCause::Palette, None);
            self.build_views();
            self.build_other_windows();
        }
        self.renames.looked();
        drop(running);
        drop(building);
        let spent = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
        self.view_us = self.view_us.saturating_add(spent);
    }

    /// What building views cost so far; whoever reports the cost of a frame takes the difference.
    pub fn view_us(&self) -> u64 {
        self.view_us
    }

    /// A view's scroll request that moves the offset has the view built again for the new position; the requests of
    /// that second build carry the same numbers, so it settles after one extra build. One for the place the node is at
    /// already (a caret that is in sight, with every letter typed) costs none.
    pub(super) fn build_views(&mut self) {
        for round in 1..=MAX_BUILDS {
            self.cx = self.cx.with_ui(&self.ui, &self.clock);
            let field = self.focus_field();
            self.cx.set_focus_field(field);
            self.cx.begin_view(std::mem::replace(&mut self.built, Built::hollow()));
            let mut built = self.view_of_active().build();
            if !self.windows.building_all {
                self.view_builds.made();
            }
            if let Some(place) = self.ui.focus_place()
                && let Some(place) = self.cx.place_of_gone(place.key(), &built.node)
            {
                self.ui.lost_focus = Some(place);
            }
            if self.renames.wants_a_look() {
                self.cx.with_last(|last| self.renames.look(last, &built.node));
            }
            let changes = self.cx.finish_view(&mut built);
            self.overrides.apply(&mut built.node, &mut built.diagnostics);
            self.changes.then(changes);
            self.built = built;
            // The focused field is read from the last build: one that changed its text is built again for the view
            // that asked about it (a keyboard turning its shift on after a sentence ends).
            let field_moved = self.cx.reads_focus() && self.focus_field() != field;
            let mut rows = self.cx.take_rows_asked();
            let sent = self.ui.scroll_places_asked(self.cx.take_places_asked(), &mut rows);
            let held = self.ui.rows_asked(rows);
            let again = match self.ui.apply_scroll_requests(&self.built.scroll_requests) {
                Some(moved) => (BuildCause::Scroll, Some(moved)),
                None if sent => (BuildCause::ScrollPlace, None),
                None if held => (BuildCause::KeptRows, None),
                None if field_moved => (BuildCause::Field, self.ui.focus.clone()),
                None => break,
            };
            if round < MAX_BUILDS && !self.windows.building_all {
                self.view_builds.next_is_for(again.0, again.1);
            }
        }
        if let Some(check) = &mut self.kept_check {
            check.unrepeated = true;
        }
        self.wake_at = self.cx.take_wake();
        self.cx.end_appearances();
        self.cx.end_measured();
        self.ui.retain_existing(&self.built.node);
        self.ui
            .hints
            .retain(|key| self.cx.hint_in(&self.built.node.lineage(key)).as_ref() == Some(key));
        if let Some(key) = &self.ui.focus
            && !can_hold_focus(&self.built.node, key)
        {
            self.ui.lost_focus = self.ui.focus.take().map(FocusPlace::At);
            self.ui.focus_moves += 1;
        }
        if self.ui.focus.is_none() {
            self.give_focus_back();
        }
        // A node that cannot take the focus (gone, disabled) leaves it where it is.
        if let Some(key) = self.cx.end_focus_on_show(&self.built.node) {
            // Asked while the button is down, it is the press that gives the focus (a thumb of a range slider).
            drop(if self.ui.pressed.is_some() {
                self.focus_by_pointer(&key)
            } else {
                self.focus(&key)
            });
        }
        self.ui.ends_asked(self.cx.take_ends_asked());
        self.ui.far_starts_asked(self.cx.take_far_starts_asked());
        let reveals = self.cx.end_reveal_on_show(&self.built.node);
        // Of several builds before a frame only the last says what shows: a tab selected and left again does not.
        self.ui.reveals.retain(|key| self.cx.asks_to_reveal(key));
        self.ui.reveals.extend(reveals);
        for key in self.cx.end_select_on_show(&self.built.node) {
            if let Some(length) = text_length(&self.built.node, &key) {
                self.ui.set_caret(&key, length, 0);
            }
        }
        for key in self.cx.end_caret_to_end_on_show(&self.built.node) {
            if let Some(length) = text_length(&self.built.node, &key) {
                self.ui.set_caret(&key, length, length);
            }
        }
        if let Some(key) = self.ui.focus.clone() {
            self.caret_to_end(&key);
        }
    }

    /// A focused field that has no caret yet gets it after its text, where typing goes.
    pub(super) fn caret_to_end(&mut self, key: &NodeKey) {
        if !self.ui.text.contains_key(key)
            && let Some(length) = text_length(&self.built.node, key)
        {
            self.ui.set_caret(key, length, length);
        }
    }

    fn focus_field(&self) -> Option<FocusField> {
        focus_field(&self.ui, &self.built.node)
    }
}

/// The bytes of text the field of `key` holds; `None` for a node that holds none.
fn text_length(root: &zelazo_ir::Node, key: &NodeKey) -> Option<usize> {
    match &root.find(key)?.state.value {
        Some(Value::Text(text)) => Some(text.len()),
        _ => None,
    }
}

/// Whether the node of `key` is shown and enabled: one that went disabled or hidden loses the focus, as the HTML focus
/// fixup rule has it, so keys stop going to a control that cannot act on them.
fn can_hold_focus(root: &zelazo_ir::Node, key: &zelazo_ir::NodeKey) -> bool {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.layout.display == zelazo_ir::Display::Hidden {
            continue;
        }
        if node.key == *key {
            return !node.state.disabled;
        }
        stack.extend(node.children.iter());
    }
    false
}

/// The kind of text the node with the focus takes, as the last view built it; `None` when it takes none.
fn focus_field(ui: &UiStore, root: &zelazo_ir::Node) -> Option<FocusField> {
    let key = ui.focus.as_ref()?;
    let node = root.find(key)?;
    let field = matches!(node.role, zelazo_ir::Role::TextInput | zelazo_ir::Role::TextArea)
        && node.state.value.is_some()
        && !node.state.read_only;
    if node.state.disabled || !(field || node.listens.contains(EventKind::Text)) {
        return None;
    }
    let capital = node.capitalize == Capitalize::Sentences && {
        let text = match &node.state.value {
            Some(Value::Text(text)) => text.as_str(),
            _ => "",
        };
        let caret = ui
            .text
            .get(key)
            .map_or(text.len(), |cursor| cursor.caret.min(text.len()));
        starts_sentence(text.get(..caret).unwrap_or(text))
    };
    Some(FocusField {
        mode: node.input_mode,
        capital,
    })
}
