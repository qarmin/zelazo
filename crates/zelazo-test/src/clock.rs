//! Messages and the clock: a message sent by the test, time moved forward, the results of tasks delivered.

use std::time::Duration;

use zelazo_app::{AnyMsg, Clock, EventData};
use zelazo_ir::EventKind;

use crate::{
    cause::Reason,
    error::HarnessError,
    harness::{HarnessCore, MAX_STOPS},
};

/// How far `wait_still` moves the clock per look: about one frame.
pub const FRAME_MS: u64 = 16;

/// What `HarnessCore::wait_still` saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stillness {
    /// Nothing wants another frame any more; `false` when the limit came first.
    pub still: bool,
    pub elapsed_ms: u64,
    pub applied_messages: usize,
}

/// How long `settle` waits for tasks on threads.
#[derive(Debug)]
pub(crate) struct TaskWait {
    longest: Duration,
    /// The last wait ended with a task still at work.
    ran_out: bool,
}

impl Default for TaskWait {
    fn default() -> Self {
        Self {
            longest: Duration::from_secs(10),
            ran_out: false,
        }
    }
}

impl TaskWait {
    const AGAIN: Duration = Duration::from_millis(50);
    const IN_WINDOW: Duration = Duration::from_secs(1);

    fn limit(&self) -> Duration {
        if self.ran_out { Self::AGAIN } else { self.longest }
    }
}

impl HarnessCore {
    /// A window stands while a request of the control protocol waits for tasks, and hears of the late ones by itself.
    pub fn wait_as_in_window(&mut self) {
        self.task_wait.longest = TaskWait::IN_WINDOW;
    }

    pub fn send(&mut self, msg: AnyMsg) {
        self.runtime.send_any(msg);
        self.typed_after_messages();
        self.dirty.add(Reason::Message);
    }

    /// Moves the application's clock forward and delivers the results of finished tasks. The clock stops at every
    /// timer, hold and delayed view that comes due on the way, earliest first, as a window wakes for each: a timer set
    /// by a delivered message fires within the same advance when its own time comes, so a clock ticking every second
    /// ticks three times in `advance(3000)`. It stops at every frame of a glide too, so the application hears each
    /// step of a sliding value and a timer sees the list where it is at that moment.
    pub fn advance(&mut self, milliseconds: u64) -> usize {
        // A window draws a change before time passes: an entrance or a transition begins with that frame.
        if milliseconds > 0 {
            drop(self.ensure_frame());
        }
        let target = self.runtime.clock().now_ms().saturating_add(milliseconds);
        let mut applied = 0;
        // A timer that comes due at the same moment again and again (a zero delay re-armed) cannot hold the clock.
        let mut stops = 0;
        loop {
            let timer = self.runtime.next_timer_ms();
            let moving = self.next_flight_ms().into_iter().chain(self.next_edge_ms());
            let frame = moving
                .chain(self.next_middle_scroll_ms())
                .chain(self.next_crossing_ms())
                .chain(self.next_drag_rest_ms())
                .chain(self.next_press_rest_ms())
                .min();
            let Some(due) = timer.into_iter().chain(frame).min().filter(|due| *due <= target) else {
                break;
            };
            stops += 1;
            if stops > MAX_STOPS {
                break;
            }
            let now = self.runtime.clock().now_ms();
            self.runtime.clock().set(due.max(now));
            if frame == Some(due) {
                drop(self.fly());
                drop(self.scroll_at_edge());
                drop(self.scroll_by_middle());
                drop(self.end_crossing());
                drop(self.end_drag_rest());
                drop(self.end_press_rest());
                applied += self.pump_tasks();
                if timer != Some(due) {
                    continue;
                }
            }
            let delivered = self.settle();
            applied += delivered;
            self.show_published_video();
            if delivered == 0 && due <= now {
                break;
            }
        }
        self.runtime.clock().set(target);
        drop(self.fly());
        drop(self.scroll_at_edge());
        drop(self.scroll_by_middle());
        drop(self.end_crossing());
        drop(self.end_drag_rest());
        drop(self.end_press_rest());
        let applied = applied + self.settle();
        self.show_published_video();
        applied
    }

    /// A window shows the frames the decoders published at every frame; the advancing clock does the same.
    fn show_published_video(&mut self) {
        drop(self.take_video_frames());
    }

    /// Steps the clock `step_ms` at a time until no glide and no transition wants another frame, at most `limit_ms` of
    /// the application's clock. A popup fades in from invisible once a frame was shown before it, so a picture taken
    /// right after opening one shows it only after this.
    pub fn wait_still(&mut self, step_ms: u64, limit_ms: u64) -> Result<Stillness, HarnessError> {
        let started = self.runtime.clock().now_ms();
        let mut applied_messages = self.pump_tasks();
        loop {
            self.ensure_frame()?;
            let elapsed_ms = self.runtime.clock().now_ms().saturating_sub(started);
            let still = self.next_animation_ms().is_none();
            if still || elapsed_ms >= limit_ms {
                return Ok(Stillness {
                    still,
                    elapsed_ms,
                    applied_messages,
                });
            }
            applied_messages += self.advance(step_ms.max(1));
        }
    }

    /// Applies results of tasks that already finished, without waiting; the frame is stale only when one arrived.
    pub fn pump_tasks(&mut self) -> usize {
        let updates = self.runtime.updates();
        let applied = self.runtime.pump();
        let took_messages = self.runtime.updates() > updates;
        self.apply_started_hold();
        self.typed_after_messages();
        // A field that is gone takes no text.
        drop(self.paste_late());
        let reason = if took_messages { Reason::Message } else { Reason::View };
        self.dirty.add_if(applied > 0, reason);
        applied
    }

    /// Waits for the running tasks, 10 s at most (1 s in a window). Where that was not enough (an application that asks
    /// its service again and again), it waits only 50 ms from then on, until a call finds all of them done.
    /// The clock stands still meanwhile: a list or a dialog that comes in is not yet to be seen in a picture; `advance`
    /// brings it in.
    pub fn settle(&mut self) -> usize {
        self.dirty.add(Reason::Clock);
        let applied = self.runtime.settle(self.task_wait.limit());
        self.task_wait.ran_out = !self.runtime.tasks_done();
        self.apply_started_hold();
        self.typed_after_messages();
        applied
    }

    /// A finger held on a text field gets its word as the hold starts, as on Android, so what the hold opens shows it.
    fn apply_started_hold(&mut self) {
        if !self.runtime.hold_started() {
            return;
        }
        if let Some(late) = self.late_focus.clone().filter(|late| !late.done) {
            drop(self.apply_hold_focus(&late));
            if !self.handles(&late.key, EventKind::Hold) && self.handles(&late.key, EventKind::TextMenu) {
                drop(self.dispatch(&late.key, &EventData::TextMenu));
            }
            if let Some(late) = self.late_focus.as_mut() {
                late.done = true;
            }
            self.dirty.add(Reason::Pointer);
        }
    }

    /// A message that came without an event (a timer, a task, a thread) may ask for typing too; what cannot be typed
    /// is dropped, as there is no caller to tell.
    fn typed_after_messages(&mut self) {
        drop(self.apply_typed());
    }

    pub fn clock(&self) -> &Clock {
        self.runtime.clock()
    }
}
