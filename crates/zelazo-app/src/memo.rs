//! Subtrees of the view that are not built again while what they depend on stays: `ViewCx::memo` moves the subtree
//! out of the last view into the new one, with its handlers, and tells the frame which nodes are the ones it had.

use std::{
    any::Any,
    collections::BTreeMap,
    hash::{Hash, Hasher},
    sync::{
        Arc, LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use rustc_hash::FxHashMap;
use zelazo_ir::{EventKind, FocusPlace, Node, NodeKey, TreeChanges};

use crate::{
    cx::ViewCx,
    element::{Built, Descendants, Element, ScrollRequest},
    handlers::{Chunk, Handlers},
};

/// Where a remembered subtree is in the element that holds it.
#[derive(Debug)]
pub(crate) struct MemoMark {
    pub(crate) key: Arc<str>,
    /// Nodes before its root in the pre-order of the holding element's subtree.
    pub(crate) offset: usize,
    /// The child index at every step down to its root, last step first.
    pub(crate) path: Vec<u32>,
}

struct Entry {
    deps: u64,
    root: NodeKey,
    nodes: usize,
    /// Where the subtree was in the last view.
    offset: usize,
    path: Vec<u32>,
    own_handlers: Vec<EventKind>,
    own_scroll: bool,
    scroll_requests: Vec<NodeKey>,
    suspect: bool,
    /// Its build read something that changes without the view's say (the pointer, the focus, a scroll offset).
    volatile: bool,
    /// What the build that is running did with it.
    now: Now,
    /// The view that was built has it, at `offset`.
    placed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Now {
    Untouched,
    Taken,
    Built,
    /// The key was used for two subtrees: neither is remembered.
    Twice,
}

/// The last view, taken apart as the new one takes its remembered subtrees out of it.
struct Last {
    node: Node,
    handlers: Box<dyn Any + Send>,
    scroll_requests: BTreeMap<NodeKey, ScrollRequest>,
    nodes: usize,
}

#[derive(Default)]
pub(crate) struct MemoStore {
    entries: FxHashMap<Arc<str>, Entry>,
    /// Set while the runtime builds a view; a view built any other way remembers nothing.
    last: Option<Last>,
    /// How many `memo` closures are running: a memo inside one is built with it.
    inside: usize,
}

/// Where what is left of the last view goes to be freed: thousands of nodes, off the thread that builds the next
/// one. At most two views wait; with no thread to send to, or a full queue, the view is freed where it is.
static DISCARDED: LazyLock<Option<std::sync::mpsc::SyncSender<Last>>> = LazyLock::new(|| {
    let (sender, receiver) = std::sync::mpsc::sync_channel::<Last>(2);
    let thread = std::thread::Builder::new().name("zelazo-discard".to_owned());
    thread
        .spawn(move || receiver.into_iter().for_each(free_between_builds))
        .ok()
        .map(|_| sender)
});

/// Views being built now in the process. The allocator frees a block into the arena of the thread that allocated
/// it, under that arena's lock, which every allocation of a view being built takes too: freeing the last view while
/// the next one is built would make both threads queue on the lock, so the discard thread frees between builds.
static BUILDING: AtomicUsize = AtomicUsize::new(0);

/// How long the discard thread waits for a pause in building before it frees anyway, a step at a time: runtimes on
/// other threads (tests in parallel) may never pause together.
const PATIENCE: Duration = Duration::from_millis(20);
const STEP: Duration = Duration::from_micros(100);

/// Marks a view being built while it lives.
pub(crate) struct Building;

impl Building {
    pub(crate) fn start() -> Self {
        BUILDING.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for Building {
    fn drop(&mut self) {
        BUILDING.fetch_sub(1, Ordering::Relaxed);
    }
}

fn wait_for_a_pause() {
    let mut waited = Duration::ZERO;
    while BUILDING.load(Ordering::Relaxed) > 0 && waited < PATIENCE {
        std::thread::sleep(STEP);
        waited += STEP;
    }
}

fn free_between_builds(last: Last) {
    let Last {
        node,
        handlers,
        scroll_requests,
        nodes: _,
    } = last;
    free_node(node);
    wait_for_a_pause();
    drop((handlers, scroll_requests));
}

/// Frees a subtree a child at a time, pausing while a view is built; a child with many children of its own is taken
/// apart the same way.
fn free_node(mut node: Node) {
    let children = std::mem::take(&mut node.children);
    drop(node);
    for child in children {
        wait_for_a_pause();
        if child.children.len() > 16 {
            free_node(child);
        } else {
            drop(child);
        }
    }
}

fn discard(last: Last) {
    if let Some(sender) = &*DISCARDED {
        drop(sender.try_send(last));
    }
}

static HOLLOW: LazyLock<NodeKey> = LazyLock::new(|| NodeKey::new("-"));

pub(crate) fn hollow() -> Node {
    Node::container(HOLLOW.clone())
}

fn hash_of<D: Hash + ?Sized>(deps: &D) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    deps.hash(&mut hasher);
    hasher.finish()
}

impl MemoStore {
    pub(crate) fn forget(&mut self) {
        self.entries.clear();
    }

    /// The innermost remembered subtree of the last view that holds the node at `path`.
    fn around(&self, path: &[u32]) -> Option<Arc<str>> {
        let holds = |entry: &(&Arc<str>, &Entry)| path.starts_with(&entry.1.path);
        let entries = self.entries.iter();
        let around = entries.filter(holds).max_by_key(|(_, entry)| entry.path.len());
        around.map(|(key, _)| Arc::clone(key))
    }

    fn begin<Msg: Send + 'static>(&mut self, last: Built<Msg>) {
        self.inside = 0;
        self.last = Some(Last {
            node: last.node,
            handlers: Box::new(last.handlers),
            scroll_requests: last.scroll_requests,
            nodes: last.nodes,
        });
    }

    /// Records where every remembered subtree ended up and answers which nodes are the ones the last view had.
    fn finish(&mut self, marks: Vec<MemoMark>, nodes: usize) -> TreeChanges {
        let last = self.last.take();
        let same_size = last.as_ref().is_some_and(|last| last.nodes == nodes);
        if let Some(last) = last {
            discard(last);
        }
        let mut kept: Vec<(usize, usize)> = Vec::new();
        for mut mark in marks {
            let Some(entry) = self.entries.get_mut(&mark.key) else {
                continue;
            };
            if entry.now == Now::Taken && entry.offset == mark.offset {
                kept.push((mark.offset, entry.nodes));
            }
            mark.path.reverse();
            entry.offset = mark.offset;
            entry.path = mark.path;
            entry.placed = true;
        }
        // What the view did not place this time has no known place in it.
        self.entries.retain(|_, entry| {
            let keep = entry.placed && entry.now != Now::Twice;
            entry.placed = false;
            entry.now = Now::Untouched;
            keep
        });
        if !same_size || kept.is_empty() {
            return TreeChanges::All;
        }
        let mut changed = vec![true; nodes];
        for (offset, len) in kept {
            if let Some(range) = changed.get_mut(offset..offset + len) {
                range.fill(false);
            }
        }
        TreeChanges::Nodes(changed)
    }

    /// Takes the subtree out of the last view when it was built from the same `deps`.
    fn take<Msg: 'static>(&mut self, key: &str, deps: u64) -> Option<Element<Msg>> {
        let last = self.last.as_mut()?;
        let (key, entry) = self.entries.get_key_value(key)?;
        let key = Arc::clone(key);
        if entry.deps != deps || entry.volatile || entry.now != Now::Untouched {
            return None;
        }
        let handlers = last.handlers.downcast_mut::<Handlers<Msg>>()?;
        let mut node = &mut last.node;
        for &index in &entry.path {
            node = node.children.get_mut(usize::try_from(index).ok()?)?;
        }
        let own = entry.own_handlers.iter().map(|kind| (entry.root.clone(), *kind));
        let own: Vec<(NodeKey, EventKind)> = own.collect();
        let all_there = node.key == entry.root
            && own.iter().all(|handler| handlers.own.contains_key(handler))
            && (!entry.own_scroll || last.scroll_requests.contains_key(&entry.root));
        if !all_there {
            return None;
        }
        let chunk = handlers.kept.remove(&key)?;
        // Its key stays behind, to tell where in the last view a node was that is gone now.
        let left = Node::container(node.key.clone());
        let element = Element {
            node: std::mem::replace(node, left),
            handlers: own
                .iter()
                .filter_map(|handler| Some((handler.1, handlers.own.remove(handler)?)))
                .collect(),
            scroll_to: last
                .scroll_requests
                .get(&entry.root)
                .copied()
                .filter(|_| entry.own_scroll),
            descendants: Descendants {
                handlers: Vec::new(),
                scroll_requests: entry
                    .scroll_requests
                    .iter()
                    .filter_map(|key| Some((key.clone(), *last.scroll_requests.get(key)?)))
                    .collect(),
                suspect: entry.suspect,
                nodes: entry.nodes - 1,
                memos: vec![(
                    MemoMark {
                        key: Arc::clone(&key),
                        offset: 0,
                        path: Vec::new(),
                    },
                    chunk,
                )],
            },
        };
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.now = Now::Taken;
        }
        Some(element)
    }

    fn record<Msg>(&mut self, key: &str, deps: u64, volatile: bool, element: &mut Element<Msg>) {
        let key: Arc<str> = match self.entries.get_key_value(key) {
            Some((key, _)) => Arc::clone(key),
            None => Arc::from(key),
        };
        if let Some(entry) = self.entries.get_mut(&key).filter(|entry| entry.now != Now::Untouched) {
            entry.now = Now::Twice;
            return;
        }
        let descendants = &mut element.descendants;
        let mut chunk = Chunk::with_capacity_and_hasher(descendants.handlers.len(), Default::default());
        for (node, kind, handler) in std::mem::take(&mut descendants.handlers) {
            chunk.entry((node, kind)).or_insert(handler);
        }
        // A subtree remembered before this one was built, put into it: its handlers are this one's now.
        for (_, inner) in std::mem::take(&mut descendants.memos) {
            for (handler, message) in inner {
                chunk.entry(handler).or_insert(message);
            }
        }
        let entry = Entry {
            deps,
            root: element.node.key.clone(),
            nodes: descendants.nodes + 1,
            offset: 0,
            path: Vec::new(),
            own_handlers: element.handlers.iter().map(|(kind, _)| *kind).collect(),
            own_scroll: element.scroll_to.is_some(),
            scroll_requests: descendants.scroll_requests.iter().map(|(key, _)| key.clone()).collect(),
            suspect: descendants.suspect,
            volatile,
            now: Now::Built,
            placed: false,
        };
        self.entries.insert(Arc::clone(&key), entry);
        let mark = MemoMark {
            key,
            offset: 0,
            path: Vec::new(),
        };
        element.descendants.memos.push((mark, chunk));
    }
}

impl ViewCx {
    /// The element `build` makes, built again only when `deps` differ from the ones it was last built from under
    /// `key` (any key unique among the view's memos); otherwise the subtree of the last view is moved into this one
    /// as it is, and the frame neither lays it out nor paints it again. `deps` must hold everything of the
    /// application's state the subtree shows. What `build` reads from this context is looked after: a subtree that
    /// asked for the pointer, the focus, a caret, a scroll offset or a viewport is built every time, and a new theme
    /// builds everything. A memo inside `build` is built with it.
    pub fn memo<Msg: 'static, D: Hash + ?Sized>(
        &self,
        key: &str,
        deps: &D,
        build: impl FnOnce() -> Element<Msg>,
    ) -> Element<Msg> {
        let scoped = self.scope().map(|_| self.key(key));
        let key = scoped.as_ref().map_or(key, NodeKey::as_str);
        let deps = hash_of(&(self.direction(), hash_of(deps)));
        {
            let mut store = self.memo.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if store.inside > 0 || store.last.is_none() {
                drop(store);
                return build();
            }
            if let Some(element) = store.take(key, deps) {
                return element;
            }
            store.inside += 1;
        }
        let reads = self.reads.load(Ordering::Relaxed);
        let mut element = build();
        if let Some(scope) = self.scope() {
            element.enter_scope(scope);
        }
        let volatile = self.reads.load(Ordering::Relaxed) != reads;
        let mut store = self.memo.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        store.inside = store.inside.saturating_sub(1);
        store.record(key, deps, volatile, &mut element);
        element
    }

    /// Hands the last view over, for `memo` to take its subtrees from while the next one is built.
    pub(crate) fn begin_view<Msg: Send + 'static>(&self, last: Built<Msg>) {
        self.memo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .begin(last);
    }

    /// Where the node `key` of the view that was handed over was, when `new` has it no more. Before `finish_view`.
    pub(crate) fn place_of_gone(&self, key: &NodeKey, new: &Node) -> Option<FocusPlace> {
        if new.find(key).is_some() {
            return None;
        }
        let store = self.memo.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        FocusPlace::of_gone(key, &store.last.as_ref()?.node, new)
    }

    /// Shows `look` the view that was handed over, without the subtrees the new one took out of it. Before `finish_view`.
    pub(crate) fn with_last(&self, look: impl FnOnce(&Node)) {
        let store = self.memo.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(last) = &store.last {
            look(&last.node);
        }
    }

    /// Ends what `begin_view` began; how `built` differs from the view that was handed over.
    pub(crate) fn finish_view<Msg>(&self, built: &mut Built<Msg>) -> TreeChanges {
        self.memo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .finish(std::mem::take(&mut built.memos), built.nodes)
    }

    pub(crate) fn memo_around(&self, path: &[u32]) -> Option<Arc<str>> {
        let store = self.memo.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        store.around(path)
    }

    pub(crate) fn forget_memos(&self) {
        self.memo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .forget();
    }
}
