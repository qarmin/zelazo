//! Whether the view depends only on what it may depend on. Built once more from the same state, with no subtree
//! remembered, it has to come out as it did.

use zelazo_ir::{Code, Diagnostic, Diagnostics, Node, NodeKey, Primitive, TextContent};

use super::{App, Runtime};

/// How often a view that came out different is built again to see whether it ever comes out the same: an order drawn
/// by chance out of two repeats itself every other time.
const MORE_BUILDS: usize = 4;

impl<A: App> Runtime<A> {
    /// Reports a subtree `ViewCx::memo` kept although it would be built otherwise now (`W-APP-009`), and a view that two
    /// builds in a row make different (`W-APP-010`). The shell asks once per frame it checks; nothing is done for a view
    /// that was checked already, or while `check_views` is off.
    pub fn check_view_repeats(&mut self) {
        let unrepeated = self
            .kept_check
            .as_mut()
            .map(|check| std::mem::take(&mut check.unrepeated));
        if unrepeated != Some(true) {
            return;
        }
        let fresh = self.view_apart();
        let Some(difference) = first_difference(&self.built.node, &fresh) else {
            return;
        };
        let mut last = fresh;
        for _ in 0..MORE_BUILDS {
            let next = self.view_apart();
            if let Some(difference) = first_difference(&last, &next) {
                self.report_once(not_repeatable(&difference));
                return;
            }
            last = next;
        }
        // Another difference that does not come back is a state shared with a thread that changed it meanwhile.
        if let Some(memo) = self.cx.memo_around(&difference.path) {
            self.report_once(stale_memo(&memo, &difference));
        }
    }

    /// The view of the active window as a build from nothing makes it now.
    fn view_apart(&mut self) -> Node {
        let apart = self.cx.apart();
        let kept = std::mem::replace(&mut self.cx, apart);
        let mut node = self.view_of_active().build().node;
        self.cx = kept;
        self.overrides.apply(&mut node, &mut Diagnostics::default());
        node
    }

    fn report_once(&mut self, found: Diagnostic) {
        if self.task_diagnostics.iter().all(|known| *known != found) {
            self.task_diagnostics.push(found);
        }
    }
}

fn not_repeatable(difference: &Difference) -> Diagnostic {
    let message = format!("the view built twice in a row from the same state differs, first at {difference}");
    Diagnostic::new(Code::ViewNotRepeatable, message).hint(
        "a view reads only the state and its ViewCx: walk a sorted list or a BTreeMap instead of a HashMap made in the \
         view, take the time from ViewCx::clock, keep counters and random numbers in the state",
    )
}

fn stale_memo(memo: &str, difference: &Difference) -> Diagnostic {
    let message =
        format!("ViewCx::memo {memo:?} kept a subtree that would be built otherwise now, first at {difference}");
    Diagnostic::new(Code::StaleMemo, message).hint("put everything of the state the subtree shows into its `deps`")
}

/// Where two views differ first, in pre-order.
pub(super) struct Difference {
    pub(super) key: NodeKey,
    /// The child index at every step down to the node.
    path: Vec<u32>,
    /// What the node is in either view, where that is short to say.
    shown: Option<(String, String)>,
}

impl std::fmt::Display for Difference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "`{}`", self.key)?;
        match &self.shown {
            Some((before, after)) => write!(f, " ({before:?}, then {after:?})"),
            None => Ok(()),
        }
    }
}

/// The first node whose content or number of children differs between the two views.
pub(super) fn first_difference(old: &Node, new: &Node) -> Option<Difference> {
    let mut path = Vec::new();
    let mut stack = vec![(old, new, 0, 0)];
    while let Some((before, after, depth, index)) = stack.pop() {
        path.truncate(depth);
        path.push(index);
        if before.children.len() != after.children.len() || !(before.same_content(after) || holds_nan(before)) {
            // The root is the child of nobody.
            path.remove(0);
            return Some(Difference {
                key: after.key.clone(),
                path,
                shown: shown(before, after),
            });
        }
        let children = before.children.iter().zip(&after.children).enumerate().rev();
        stack.extend(children.map(|(index, (old, new))| {
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            (old, new, depth + 1, index)
        }));
    }
    None
}

/// Such a node differs from itself; `E-IR-007` names it.
fn holds_nan(node: &Node) -> bool {
    !node.same_content(node)
}

/// Most characters of a text a message repeats.
const SHOWN_CHARS: usize = 40;

/// The keys of the two nodes when those differ, or what they say.
fn shown(before: &Node, after: &Node) -> Option<(String, String)> {
    let pairs = [(before.key.as_str(), after.key.as_str()), (said(before), said(after))];
    let short = |text: &str| text.chars().take(SHOWN_CHARS).collect::<String>();
    let differing = pairs.into_iter().find(|(before, after)| before != after);
    differing.map(|(before, after)| (short(before), short(after)))
}

fn said(node: &Node) -> &str {
    let content = match &node.kind {
        Primitive::Text(content) => Some(content),
        _ => node.name.as_ref(),
    };
    match content {
        Some(TextContent::Literal(text) | TextContent::Message(text)) => text,
        _ => "",
    }
}
