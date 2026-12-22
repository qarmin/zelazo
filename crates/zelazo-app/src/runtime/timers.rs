//! Timers and holds coming due on the clock, and holding them back while a window owes a frame: a timer whose view
//! takes longer to build than its period would otherwise keep the window building views and never drawing one.
//! The application's timers are shared, so any window owing a frame holds them; the holds of a press belong to a
//! window, and only that window holds them.

use zelazo_ir::WindowId;

use super::{App, Runtime};
use crate::{
    event::{EventData, Hold},
    log::Source,
};

impl<A: App> Runtime<A> {
    /// Holds timers back while the active window owes a frame (or lets them go again); task results still arrive
    /// while they wait.
    pub fn hold_timers(&mut self, hold: bool) {
        self.hold_timers_of(self.windows.active, hold);
    }

    /// Like [`Self::hold_timers`] for any open window.
    pub fn hold_timers_of(&mut self, id: WindowId, hold: bool) {
        let open = self.windows().contains(&id);
        set_hold(&mut self.timers_held, id, hold && open);
    }

    /// The windows holding timers back now, in the order they started.
    pub fn timer_holds(&self) -> &[WindowId] {
        &self.timers_held
    }

    pub(super) fn forget_timer_holds_of_closed(&mut self) {
        let open = self.windows();
        keep_open(&mut self.timers_held, &open);
    }

    /// Delivers the holds and timers that are due, earliest first; one set by a delivered message waits for its own
    /// time.
    pub(super) fn fire_timers(&mut self) -> usize {
        let mut fired = self.fire_holds_of_every_window();
        if !self.timers_held.is_empty() {
            return fired;
        }
        while let Some(index) = self
            .timers
            .iter()
            .enumerate()
            .filter_map(|(index, timer)| timer.due().map(|due| (index, due)))
            .filter(|&(_, due)| due <= self.clock.now_ms())
            .min_by_key(|&(_, due)| due)
            .map(|(index, _)| index)
        {
            let msg = self.timers.remove(index).msg;
            self.apply_keeping(msg, Source::Timer);
            fired += 1;
        }
        fired
    }

    fn fire_holds_of_every_window(&mut self) -> usize {
        let active = self.windows.active;
        let mut fired = 0;
        if !self.timers_held.contains(&active) {
            fired += self.fire_holds();
        }
        let now = self.clock.now_ms();
        let due: Vec<WindowId> = self
            .windows
            .others
            .iter()
            .filter(|surface| surface.hold_due().is_some_and(|due| due <= now))
            .map(super::windows::Surface::id)
            .filter(|id| !self.timers_held.contains(id))
            .collect();
        for id in due {
            if self.select_window(id) {
                fired += self.fire_holds();
            }
        }
        // The active window may have closed meanwhile; then the main one stays active.
        self.select_window(active);
        fired
    }

    /// Tells the held node of the active window what is due: that the hold started, then each repeat the clock has
    /// passed.
    fn fire_holds(&mut self) -> usize {
        let mut fired = 0;
        while let Some(held) = self.held.as_mut().filter(|held| held.due_ms() <= self.clock.now_ms()) {
            let hold = match held.told {
                0 => Hold::Started,
                told => Hold::Repeat(told),
            };
            held.told += 1;
            let key = held.key.clone();
            if self.built.node.find(&key).is_none_or(|node| node.state.disabled) {
                self.held = None;
                break;
            }
            self.fire_if_handled(&key, &EventData::Hold(hold));
            fired += 1;
        }
        fired
    }
}

/// `id` holds the timers back, last, or not at all.
fn set_hold(held: &mut Vec<WindowId>, id: WindowId, hold: bool) {
    held.retain(|held| *held != id);
    if hold {
        held.push(id);
    }
}

fn keep_open(held: &mut Vec<WindowId>, open: &[WindowId]) {
    held.retain(|id| open.contains(id));
}
