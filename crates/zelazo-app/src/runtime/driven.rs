//! A runtime with its application's type erased, which the test harness drives: one copy of the harness serves
//! every application instead of one per application type.

use std::{any::Any, sync::Arc, time::Duration};

use zelazo_ir::{Diagnostic, Diagnostics, EventKind, Node, NodeKey, TreeChanges, WindowId, WritingDirection};
use zelazo_theme::{Color, Scheme, TextScale, Theme, ThemeChoice};

use super::{App, DispatchError, Runtime, WindowSpec};
use crate::{
    EventData, HintPoint,
    clock::Clock,
    cx::{LaidReads, LaidSizes, TextMetrics},
    overrides::OverrideError,
    platform::Platform,
    recent::RecentMessage,
    task::{Typed, WindowPicture},
    ui::UiStore,
    update_costs::{UpdateCosts, UpdateRecord},
    view_builds::{BuildCause, ViewBuild},
};

/// A message of the application whose type the driver does not know; it holds the application's `App::Msg`.
pub type AnyMsg = Box<dyn Any + Send>;

/// What [`Runtime`] offers, without its application's type; see its methods.
pub trait Driven {
    fn node(&self) -> &Node;
    fn ui(&self) -> &UiStore;
    fn ui_mut(&mut self) -> &mut UiStore;
    fn clock(&self) -> &Clock;
    fn theme(&self) -> &Theme;
    fn sync_view(&mut self) -> bool;
    fn hold_started(&self) -> bool;
    fn release_held(&mut self, cancelled: bool) -> bool;
    fn forget_release(&mut self);
    fn platform(&mut self) -> &mut dyn Platform;
    /// Wakes the window from any thread, as `Inbox::wake`.
    fn waker(&self) -> crate::Waker;
    fn focus(&mut self, key: &NodeKey) -> Result<(), DispatchError>;
    fn focus_by_pointer(&mut self, key: &NodeKey) -> Result<(), DispatchError>;
    fn blur(&mut self);
    fn lend_focus(&mut self, modal: &NodeKey);
    fn wants_window_picture(&self) -> bool;
    fn give_window_picture(&mut self, picture: &WindowPicture) -> usize;
    fn refresh(&mut self);
    fn rebuild_for(&mut self, cause: BuildCause, key: Option<NodeKey>);
    fn take_view_builds(&mut self) -> Vec<ViewBuild>;
    fn update_costs(&self) -> &UpdateCosts;
    fn take_update_costs(&mut self) -> UpdateCosts;
    fn record_updates(&mut self, on: bool);
    fn take_update_records(&mut self) -> Vec<UpdateRecord>;
    fn code_changed(&mut self);
    fn windows(&self) -> Vec<WindowId>;
    fn active_window(&self) -> WindowId;
    fn window_spec(&self, id: WindowId) -> Option<&WindowSpec>;
    fn select_window(&mut self, id: WindowId) -> bool;
    fn close_window(&mut self, id: WindowId) -> bool;
    fn set_window(&mut self, window: crate::WindowState) -> bool;
    fn set_safe_area(&mut self, area: zelazo_ir::Edges<f32>) -> bool;
    fn viewports_ask_for_a_view(&self, viewports: &LaidSizes) -> bool;
    fn set_viewports(&mut self, viewports: LaidSizes) -> bool;
    fn measured(&self) -> Vec<NodeKey>;
    fn tell_in_view(&mut self, seen: Vec<(NodeKey, bool)>) -> bool;
    fn laid_reads(&self) -> LaidReads;
    fn pictures_read(&self) -> Vec<String>;
    fn set_picture_sizes(&mut self, sizes: std::collections::BTreeMap<String, (u32, u32)>) -> bool;
    fn view_us(&self) -> u64;
    fn check_views(&mut self, check: bool);
    fn check_view_repeats(&mut self);
    fn set_text_metrics(&mut self, metrics: Arc<dyn TextMetrics>);
    fn is_still(&self) -> bool;
    fn set_still(&mut self, still: bool);
    fn view_reads_scroll_of(&self, key: &NodeKey) -> bool;
    fn view_reads_pointer_over(&self, key: &NodeKey) -> bool;
    fn view_reads_keyboard_pan(&self) -> bool;
    fn view_reads_hints(&self) -> bool;
    fn hint_in(&self, line: &[&Node]) -> Option<NodeKey>;
    fn tells_whole_text(&self, line: &[&Node]) -> bool;
    fn point_at_hint(&mut self, over: Option<NodeKey>, at: Option<HintPoint>, busy: bool) -> bool;
    fn dismiss_hints(&mut self) -> bool;
    fn view_diagnostics(&self) -> &Diagnostics;
    fn task_diagnostics(&self) -> &Diagnostics;
    fn report(&mut self, diagnostic: Diagnostic);
    fn theme_revision(&self) -> u64;
    fn shared_theme(&self) -> Arc<Theme>;
    fn set_theme_choice(&mut self, choice: ThemeChoice);
    fn set_system_scheme(&mut self, scheme: Option<Scheme>);
    fn set_system_accent(&mut self, accent: Option<Color>);
    fn reduced_motion(&self) -> bool;
    fn set_high_contrast(&mut self, on: bool);
    fn set_reduced_motion(&mut self, reduced: bool);
    fn set_text_scale(&mut self, scale: TextScale);
    fn text_scale(&self) -> TextScale;
    fn set_longer_texts(&mut self, longer: bool);
    fn set_direction(&mut self, direction: WritingDirection);
    fn direction(&self) -> WritingDirection;
    fn language(&self) -> Option<String>;
    fn take_typed(&mut self) -> Option<Typed>;
    fn take_tree_changes(&mut self) -> TreeChanges;
    fn settle(&mut self, timeout: Duration) -> usize;
    fn tasks_done(&self) -> bool;
    fn pump(&mut self) -> usize;
    fn press_held(&mut self, key: Option<&NodeKey>);
    fn time_hold(&mut self, key: &NodeKey);
    fn hand_over_press(&mut self, heir: &NodeKey);
    fn override_node(&mut self, key: &NodeKey, patch: serde_json::Value) -> Result<(), OverrideError>;
    fn reset_overrides(&mut self, key: Option<&NodeKey>) -> bool;
    fn next_timer_ms(&self) -> Option<u64>;
    fn hold_timers(&mut self, hold: bool);
    fn hold_timers_of(&mut self, id: WindowId, hold: bool);
    fn updates(&self) -> u64;
    fn messages_after(&self, update: u64) -> Vec<RecentMessage>;
    fn renamed_nodes(&self) -> Vec<crate::RenamedNode>;
    /// `Runtime::dispatch`, the message erased.
    fn dispatch_any(&mut self, key: &NodeKey, data: &EventData) -> Result<AnyMsg, DispatchError>;
    /// `Runtime::send` of a message that holds the application's `App::Msg`; any other is dropped.
    fn send_any(&mut self, msg: AnyMsg);
    /// Whether the node has a handler for `kind`.
    fn handles(&self, key: &NodeKey, kind: EventKind) -> bool;
    /// Whether the node's handler for `kind` makes a message of `data`.
    fn answers(&self, key: &NodeKey, kind: EventKind, data: &EventData) -> bool;
    /// The `Runtime<A>` itself, for whoever knows `A`.
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<A: App> Driven for Runtime<A> {
    fn node(&self) -> &Node {
        Self::node(self)
    }

    fn ui(&self) -> &UiStore {
        Self::ui(self)
    }

    fn ui_mut(&mut self) -> &mut UiStore {
        Self::ui_mut(self)
    }

    fn clock(&self) -> &Clock {
        Self::clock(self)
    }

    fn theme(&self) -> &Theme {
        Self::theme(self)
    }

    fn sync_view(&mut self) -> bool {
        Self::sync_view(self)
    }

    fn hold_started(&self) -> bool {
        Self::hold_started(self)
    }

    fn release_held(&mut self, cancelled: bool) -> bool {
        Self::release_held(self, cancelled)
    }

    fn forget_release(&mut self) {
        Self::forget_release(self);
    }

    fn platform(&mut self) -> &mut dyn Platform {
        Self::platform(self)
    }

    fn waker(&self) -> crate::Waker {
        let inbox = self.inbox().clone();
        std::sync::Arc::new(move || inbox.wake())
    }

    fn focus(&mut self, key: &NodeKey) -> Result<(), DispatchError> {
        Self::focus(self, key)
    }

    fn focus_by_pointer(&mut self, key: &NodeKey) -> Result<(), DispatchError> {
        Self::focus_by_pointer(self, key)
    }

    fn blur(&mut self) {
        Self::blur(self);
    }

    fn lend_focus(&mut self, modal: &NodeKey) {
        Self::lend_focus(self, modal);
    }

    fn wants_window_picture(&self) -> bool {
        Self::wants_window_picture(self)
    }

    fn give_window_picture(&mut self, picture: &WindowPicture) -> usize {
        Self::give_window_picture(self, picture)
    }

    fn refresh(&mut self) {
        Self::refresh(self);
    }

    fn code_changed(&mut self) {
        Self::code_changed(self);
    }

    fn windows(&self) -> Vec<WindowId> {
        Self::windows(self)
    }

    fn active_window(&self) -> WindowId {
        Self::active_window(self)
    }

    fn window_spec(&self, id: WindowId) -> Option<&WindowSpec> {
        Self::window_spec(self, id)
    }

    fn select_window(&mut self, id: WindowId) -> bool {
        Self::select_window(self, id)
    }

    fn set_window(&mut self, window: crate::WindowState) -> bool {
        Self::set_window(self, window)
    }

    fn set_safe_area(&mut self, area: zelazo_ir::Edges<f32>) -> bool {
        Self::set_safe_area(self, area)
    }

    fn close_window(&mut self, id: WindowId) -> bool {
        Self::close_window(self, id)
    }

    fn viewports_ask_for_a_view(&self, viewports: &LaidSizes) -> bool {
        Self::viewports_ask_for_a_view(self, viewports)
    }

    fn set_viewports(&mut self, viewports: LaidSizes) -> bool {
        Self::set_viewports(self, viewports)
    }

    fn measured(&self) -> Vec<NodeKey> {
        Self::measured(self)
    }

    fn tell_in_view(&mut self, seen: Vec<(NodeKey, bool)>) -> bool {
        Self::tell_in_view(self, seen)
    }

    fn laid_reads(&self) -> LaidReads {
        Self::laid_reads(self)
    }

    fn pictures_read(&self) -> Vec<String> {
        Self::pictures_read(self)
    }

    fn set_picture_sizes(&mut self, sizes: std::collections::BTreeMap<String, (u32, u32)>) -> bool {
        Self::set_picture_sizes(self, sizes)
    }

    fn rebuild_for(&mut self, cause: BuildCause, key: Option<NodeKey>) {
        Self::rebuild_for(self, cause, key);
    }

    fn take_view_builds(&mut self) -> Vec<ViewBuild> {
        Self::take_view_builds(self)
    }

    fn update_costs(&self) -> &UpdateCosts {
        Self::update_costs(self)
    }

    fn take_update_costs(&mut self) -> UpdateCosts {
        Self::take_update_costs(self)
    }

    fn record_updates(&mut self, on: bool) {
        Self::record_updates(self, on);
    }

    fn take_update_records(&mut self) -> Vec<UpdateRecord> {
        Self::take_update_records(self)
    }

    fn view_us(&self) -> u64 {
        Self::view_us(self)
    }

    fn set_text_metrics(&mut self, metrics: Arc<dyn TextMetrics>) {
        Self::set_text_metrics(self, metrics);
    }

    fn is_still(&self) -> bool {
        Self::is_still(self)
    }

    fn set_still(&mut self, still: bool) {
        Self::set_still(self, still);
    }

    fn view_reads_scroll_of(&self, key: &NodeKey) -> bool {
        Self::view_reads_scroll_of(self, key)
    }

    fn view_reads_pointer_over(&self, key: &NodeKey) -> bool {
        Self::view_reads_pointer_over(self, key)
    }

    fn view_reads_hints(&self) -> bool {
        Self::view_reads_hints(self)
    }

    fn hint_in(&self, line: &[&Node]) -> Option<NodeKey> {
        Self::hint_in(self, line)
    }

    fn tells_whole_text(&self, line: &[&Node]) -> bool {
        Self::tells_whole_text(self, line)
    }

    fn point_at_hint(&mut self, over: Option<NodeKey>, at: Option<HintPoint>, busy: bool) -> bool {
        Self::point_at_hint(self, over, at, busy)
    }

    fn dismiss_hints(&mut self) -> bool {
        Self::dismiss_hints(self)
    }

    fn check_views(&mut self, check: bool) {
        Self::check_views(self, check);
    }

    fn check_view_repeats(&mut self) {
        Self::check_view_repeats(self);
    }

    fn view_reads_keyboard_pan(&self) -> bool {
        Self::view_reads_keyboard_pan(self)
    }

    fn view_diagnostics(&self) -> &Diagnostics {
        Self::view_diagnostics(self)
    }

    fn task_diagnostics(&self) -> &Diagnostics {
        Self::task_diagnostics(self)
    }

    fn report(&mut self, diagnostic: Diagnostic) {
        Self::report(self, diagnostic);
    }

    fn theme_revision(&self) -> u64 {
        Self::theme_revision(self)
    }

    fn shared_theme(&self) -> Arc<Theme> {
        Self::shared_theme(self)
    }

    fn set_theme_choice(&mut self, choice: ThemeChoice) {
        Self::set_theme_choice(self, choice);
    }

    fn set_system_scheme(&mut self, scheme: Option<Scheme>) {
        Self::set_system_scheme(self, scheme);
    }

    fn set_system_accent(&mut self, accent: Option<Color>) {
        Self::set_system_accent(self, accent);
    }

    fn reduced_motion(&self) -> bool {
        Self::reduced_motion(self)
    }

    fn set_high_contrast(&mut self, on: bool) {
        Self::set_high_contrast(self, on);
    }

    fn set_reduced_motion(&mut self, reduced: bool) {
        Self::set_reduced_motion(self, reduced);
    }

    fn set_text_scale(&mut self, scale: TextScale) {
        Self::set_text_scale(self, scale);
    }

    fn text_scale(&self) -> TextScale {
        Self::text_scale(self)
    }

    fn set_longer_texts(&mut self, longer: bool) {
        Self::set_longer_texts(self, longer);
    }

    fn set_direction(&mut self, direction: WritingDirection) {
        Self::set_direction(self, direction);
    }

    fn direction(&self) -> WritingDirection {
        Self::direction(self)
    }

    fn language(&self) -> Option<String> {
        self.app().language()
    }

    fn take_typed(&mut self) -> Option<Typed> {
        Self::take_typed(self)
    }

    fn take_tree_changes(&mut self) -> TreeChanges {
        Self::take_tree_changes(self)
    }

    fn settle(&mut self, timeout: Duration) -> usize {
        Self::settle(self, timeout)
    }

    fn tasks_done(&self) -> bool {
        Self::tasks_done(self)
    }

    fn pump(&mut self) -> usize {
        Self::pump(self)
    }

    fn press_held(&mut self, key: Option<&NodeKey>) {
        Self::press_held(self, key);
    }

    fn time_hold(&mut self, key: &NodeKey) {
        Self::time_hold(self, key);
    }

    fn hand_over_press(&mut self, heir: &NodeKey) {
        Self::hand_over_press(self, heir);
    }

    fn override_node(&mut self, key: &NodeKey, patch: serde_json::Value) -> Result<(), OverrideError> {
        Self::override_node(self, key, patch)
    }

    fn reset_overrides(&mut self, key: Option<&NodeKey>) -> bool {
        Self::reset_overrides(self, key)
    }

    fn next_timer_ms(&self) -> Option<u64> {
        Self::next_timer_ms(self)
    }

    fn hold_timers(&mut self, hold: bool) {
        Self::hold_timers(self, hold);
    }

    fn hold_timers_of(&mut self, id: WindowId, hold: bool) {
        Self::hold_timers_of(self, id, hold);
    }

    fn updates(&self) -> u64 {
        Self::updates(self)
    }

    fn messages_after(&self, update: u64) -> Vec<RecentMessage> {
        Self::messages_after(self, update)
    }

    fn renamed_nodes(&self) -> Vec<crate::RenamedNode> {
        Self::renamed_nodes(self)
    }

    fn dispatch_any(&mut self, key: &NodeKey, data: &EventData) -> Result<AnyMsg, DispatchError> {
        self.dispatch(key, data).map(|msg| Box::new(msg) as AnyMsg)
    }

    fn send_any(&mut self, msg: AnyMsg) {
        if let Ok(msg) = msg.downcast::<A::Msg>() {
            self.send(*msg);
        }
    }

    fn handles(&self, key: &NodeKey, kind: EventKind) -> bool {
        self.handlers().contains_key(&(key.clone(), kind))
    }

    fn answers(&self, key: &NodeKey, kind: EventKind, data: &EventData) -> bool {
        self.handlers()
            .get(&(key.clone(), kind))
            .is_some_and(|handler| handler.call(data).is_some())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
