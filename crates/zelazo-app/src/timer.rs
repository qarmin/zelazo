use crate::task::{TaskName, Ticket, is_cancelled};

/// What an update does to a named timer that waits; nothing when none of that name waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerControl {
    /// Stops its clock: it keeps the time it had left (a snackbar under the pointer).
    Pause,
    /// Starts its clock again with the time it had left.
    Resume,
    /// Drops it without its message.
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimerClock {
    Due(u64),
    Paused { left: u64 },
}

/// A message waiting for the runtime's clock.
pub(crate) struct Timer<Msg> {
    pub name: Option<TaskName>,
    pub clock: TimerClock,
    pub msg: Msg,
    /// The named task that set it, which takes it along when it is cancelled.
    pub ticket: Option<Ticket>,
}

impl<Msg> Timer<Msg> {
    pub fn due(&self) -> Option<u64> {
        match self.clock {
            TimerClock::Due(due) => Some(due),
            TimerClock::Paused { .. } => None,
        }
    }

    pub fn control(&mut self, control: TimerControl, now: u64) {
        self.clock = match (self.clock, control) {
            (TimerClock::Due(due), TimerControl::Pause) => TimerClock::Paused {
                left: due.saturating_sub(now),
            },
            (TimerClock::Paused { left }, TimerControl::Resume) => TimerClock::Due(now.saturating_add(left)),
            (clock, _) => clock,
        };
    }
}

/// Sets a timer: one with a name takes the place of a waiting timer of the same name.
pub(crate) fn set<Msg>(timers: &mut Vec<Timer<Msg>>, timer: Timer<Msg>) {
    if let Some(name) = &timer.name {
        timers.retain(|waiting| waiting.name.as_ref() != Some(name));
    }
    timers.push(timer);
}

/// Drops the timers of cancelled tasks, so nothing wakes up for them.
pub(crate) fn forget_cancelled<Msg>(timers: &mut Vec<Timer<Msg>>) {
    timers.retain(|timer| !is_cancelled(timer.ticket.as_ref()));
}

pub(crate) fn control<Msg>(timers: &mut Vec<Timer<Msg>>, name: &TaskName, control: TimerControl, now: u64) {
    if control == TimerControl::Cancel {
        timers.retain(|waiting| waiting.name.as_ref() != Some(name));
        return;
    }
    for timer in timers.iter_mut().filter(|timer| timer.name.as_ref() == Some(name)) {
        timer.control(control, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str, due: u64, msg: u8) -> Timer<u8> {
        Timer {
            name: Some(name.into()),
            clock: TimerClock::Due(due),
            msg,
            ticket: None,
        }
    }

    #[test]
    fn a_paused_timer_keeps_the_time_it_had_left() {
        let mut timers = vec![named("snack", 4000, 1)];
        control(&mut timers, &"snack".into(), TimerControl::Pause, 1000);
        assert_eq!(timers[0].due(), None);
        control(&mut timers, &"snack".into(), TimerControl::Pause, 2500);
        control(&mut timers, &"snack".into(), TimerControl::Resume, 9000);
        assert_eq!(timers[0].due(), Some(12_000), "3000 ms were left when it was paused");
        control(&mut timers, &"snack".into(), TimerControl::Resume, 9500);
        assert_eq!(
            timers[0].due(),
            Some(12_000),
            "resuming a running timer changes nothing"
        );
    }

    #[test]
    fn a_name_set_again_replaces_its_timer_and_cancel_drops_it() {
        let mut timers = vec![named("a", 10, 1)];
        set(&mut timers, named("b", 20, 2));
        set(&mut timers, named("a", 30, 3));
        let seen: Vec<_> = timers.iter().map(|timer| (timer.msg, timer.due())).collect();
        assert_eq!(seen, [(2, Some(20)), (3, Some(30))]);
        control(&mut timers, &"b".into(), TimerControl::Cancel, 0);
        assert_eq!(timers.len(), 1);
        control(&mut timers, &"missing".into(), TimerControl::Pause, 0);
        assert_eq!(timers[0].due(), Some(30));
    }
}
