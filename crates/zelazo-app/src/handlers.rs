use std::sync::Arc;

use rustc_hash::FxHashMap;
use zelazo_ir::{EventKind, NodeKey};

use crate::event::Handler;

pub(crate) type Chunk<Msg> = FxHashMap<(NodeKey, EventKind), Handler<Msg>>;

/// The message of every event of every node of a view.
#[derive(Debug)]
pub struct Handlers<Msg> {
    pub(crate) own: Chunk<Msg>,
    /// The handlers under every remembered subtree (`ViewCx::memo`) by the memo's key: a subtree that stays hands
    /// them to the next view in one move, however many they are.
    pub(crate) kept: FxHashMap<Arc<str>, Chunk<Msg>>,
}

impl<Msg> Default for Handlers<Msg> {
    fn default() -> Self {
        Self {
            own: Chunk::default(),
            kept: FxHashMap::default(),
        }
    }
}

impl<Msg> Handlers<Msg> {
    pub fn get(&self, handler: &(NodeKey, EventKind)) -> Option<&Handler<Msg>> {
        self.own
            .get(handler)
            .or_else(|| self.kept.values().find_map(|chunk| chunk.get(handler)))
    }

    pub fn contains_key(&self, handler: &(NodeKey, EventKind)) -> bool {
        self.get(handler).is_some()
    }

    pub fn len(&self) -> usize {
        self.own.len() + self.kept.values().map(FxHashMap::len).sum::<usize>()
    }

    pub fn is_empty(&self) -> bool {
        self.own.is_empty() && self.kept.values().all(FxHashMap::is_empty)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&(NodeKey, EventKind), &Handler<Msg>)> {
        self.own.iter().chain(self.kept.values().flatten())
    }
}
