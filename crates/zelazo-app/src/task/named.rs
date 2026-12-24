//! Tasks and timers a later update can find by name, and how a cancelled one keeps its late answer to itself.

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use super::Task;

/// The name of a task ([`Task::named`]) or of a timer ([`Task::timer`]), by which a later update replaces or cancels
/// it. Tasks and timers are named apart: a timer and a task of one name do not touch each other.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskName(Arc<str>);

impl TaskName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for TaskName {
    fn from(name: &str) -> Self {
        Self(name.into())
    }
}

impl From<String> for TaskName {
    fn from(name: String) -> Self {
        Self(name.into())
    }
}

impl std::fmt::Display for TaskName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Whether the answers of one named task are still wanted; its clones go with everything the task started.
#[derive(Clone, Debug)]
pub(crate) struct Ticket(Arc<TicketState>);

#[derive(Debug)]
struct TicketState {
    cancelled: AtomicBool,
    /// The named task this one was started in: cancelled with it.
    outer: Option<Ticket>,
}

impl Ticket {
    fn new(outer: Option<Self>) -> Self {
        Self(Arc::new(TicketState {
            cancelled: AtomicBool::new(false),
            outer,
        }))
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Relaxed) || self.0.outer.as_ref().is_some_and(Self::is_cancelled)
    }

    /// Whether this is `other` or a task started somewhere inside it.
    fn is_within(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.outer.as_ref().is_some_and(|outer| outer.is_within(other))
    }

    fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Relaxed);
    }

    /// Nothing the task started is left, so nobody else holds the ticket.
    fn is_finished(&self) -> bool {
        Arc::strong_count(&self.0) == 1
    }
}

pub(crate) fn is_cancelled(ticket: Option<&Ticket>) -> bool {
    ticket.is_some_and(Ticket::is_cancelled)
}

/// A message on its way to `update`, dropped at the door when the task it answers was cancelled meanwhile. What the
/// executor of a [`Runtime`](crate::Runtime) carries.
pub struct Answer<Msg> {
    /// `None` when the task was cancelled before it began.
    msg: Option<Msg>,
    ticket: Option<Ticket>,
}

impl<Msg> Answer<Msg> {
    pub(crate) fn new(msg: Msg, ticket: Option<Ticket>) -> Self {
        Self { msg: Some(msg), ticket }
    }

    /// Does the work, unless nobody waits for it any more.
    pub(crate) fn of(work: impl FnOnce() -> Msg, ticket: Option<Ticket>) -> Self {
        let msg = (!is_cancelled(ticket.as_ref())).then(work);
        Self { msg, ticket }
    }

    /// The message, if it is still wanted now.
    pub(crate) fn wanted(self) -> Option<Msg> {
        self.msg.filter(|_| !is_cancelled(self.ticket.as_ref()))
    }
}

/// The tickets of the named tasks a runtime started last under each name.
#[derive(Default)]
pub(crate) struct NamedTasks(BTreeMap<TaskName, Ticket>);

impl NamedTasks {
    /// A ticket for a new task of that name; the one before it is cancelled. A name given again inside the task that has
    /// it already is the same task.
    pub fn begin(&mut self, name: TaskName, outer: Option<Ticket>) -> Ticket {
        if let Some(outer) = &outer
            && self.0.get(&name).is_some_and(|named| outer.is_within(named))
        {
            return outer.clone();
        }
        self.0.retain(|_, ticket| !ticket.is_finished());
        let ticket = Ticket::new(outer);
        if let Some(older) = self.0.insert(name, ticket.clone()) {
            older.cancel();
        }
        ticket
    }

    /// Cancels the task of that name, unless `by`, the task that asks for it, is that one or inside it.
    pub fn cancel(&mut self, name: &TaskName, by: Option<&Ticket>) {
        let own = |ticket: &mut Ticket| by.is_some_and(|by| by.is_within(ticket));
        if let Some(ticket) = self
            .0
            .extract_if(.., |of, ticket| of == name && !own(ticket))
            .next()
            .map(|(_, ticket)| ticket)
        {
            ticket.cancel();
        }
    }

    pub fn cancel_all(&mut self) {
        for ticket in std::mem::take(&mut self.0).into_values() {
            ticket.cancel();
        }
    }
}

impl<Msg: Send + 'static> Task<Msg> {
    /// Gives the task a name: from now on it is the only one of that name whose answer the application hears. An
    /// older one still running is cancelled, so the slow answer to a search the user has already changed never
    /// arrives, and [`Task::cancel`] cancels it without a successor.
    ///
    /// ```
    /// # use zelazo_app::Task;
    /// # enum Msg { Found(Vec<String>) }
    /// # fn look_for(query: &str) -> Vec<String> { vec![query.to_owned()] }
    /// fn search(query: String) -> Task<Msg> {
    ///     Task::run(move || Msg::Found(look_for(&query))).named("search")
    /// }
    /// ```
    ///
    /// Cancelling holds back every message the task has not delivered yet, those of its [`Task::stream`], its
    /// [`Task::after`] and the tasks batched in it too. Work that has not begun is skipped; work that runs goes on to
    /// its end on its thread, unless it is a stream that asks [`Sender::is_cancelled`](crate::Sender::is_cancelled).
    /// What a task does at once (copying to the clipboard, setting the title) is done already.
    #[must_use]
    pub fn named(self, name: impl Into<TaskName>) -> Self {
        Self::effect(super::Effect::Named(name.into(), Box::new(self)))
    }

    /// Cancels the task of that name (see [`Task::named`]); nothing when none runs. A timer set with [`Task::timer`]
    /// is cancelled by [`Task::cancel_timer`].
    pub fn cancel(name: impl Into<TaskName>) -> Self {
        Self::effect(super::Effect::Cancel(name.into()))
    }

    fn effect(effect: super::Effect<Msg>) -> Self {
        Self {
            jobs: Vec::new(),
            effects: vec![effect],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_belongs_to_the_newest_task_and_finished_ones_are_forgotten() {
        let mut named = NamedTasks::default();
        let first = named.begin("search".into(), None);
        let second = named.begin("search".into(), None);
        assert!(first.is_cancelled());
        assert!(!second.is_cancelled());
        drop(second);
        let _other = named.begin("load".into(), None);
        assert_eq!(named.0.keys().map(TaskName::as_str).collect::<Vec<_>>(), ["load"]);
    }

    #[test]
    fn a_task_inside_a_cancelled_one_is_cancelled_with_it_but_not_the_other_way() {
        let mut named = NamedTasks::default();
        let outer = named.begin("page".into(), None);
        let inner = named.begin("thumbnails".into(), Some(outer.clone()));
        named.cancel(&"thumbnails".into(), None);
        assert!(inner.is_cancelled() && !outer.is_cancelled());
        let inner = named.begin("thumbnails".into(), Some(outer));
        named.cancel(&"page".into(), None);
        assert!(inner.is_cancelled());
    }

    #[test]
    fn work_cancelled_before_it_begins_does_not_run() {
        let mut named = NamedTasks::default();
        let ticket = named.begin("search".into(), None);
        named.cancel_all();
        let answer = Answer::of(|| panic!("nobody waits for this"), Some(ticket));
        assert_eq!(answer.wanted(), None::<u8>);
    }
}
