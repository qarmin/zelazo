//! The scene of a frame built from the scene of the frame before it: a node whose own content, placing and
//! inherited style are what they were keeps its commands, shared with the last list, so the diff of the two lists
//! does not even read them. `build_scene_with` stays the reference this must equal.

use std::{collections::HashMap, sync::Arc};

use zelazo_ir::{
    Code, Diagnostic, Diagnostics, Interaction, Marks, Node, NodeKey, PlacedRun, Splice, TreeChanges, set_indices,
};
use zelazo_layout::{Layout, NodeLayout};
use zelazo_theme::{Motion, Theme};

use crate::{
    builder::{OverlayKind, Ring, Scene, bar_look, hover_chain, scroll_bar_commands},
    fade::Fade,
    inherit::TextStyle,
    ink::TextInk,
    list::DisplayList,
    op::Command,
};

mod look;

/// What painting reads from the layout of a node, as bits.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Placement {
    rect: [u32; 4],
    exact_width: u32,
    clip: Option<[u32; 4]>,
    visible: bool,
}

impl Placement {
    fn of(placed: &NodeLayout) -> Self {
        let bits = |rect: zelazo_layout::Rect| {
            [
                rect.x.to_bits(),
                rect.y.to_bits(),
                rect.width.to_bits(),
                rect.height.to_bits(),
            ]
        };
        Self {
            rect: bits(placed.rect),
            exact_width: placed.exact_width.to_bits(),
            clip: placed.clip.map(bits),
            visible: placed.visible,
        }
    }
}

/// What the last frame painted a node from, and where its commands are.
struct Seen {
    key: NodeKey,
    parent: Option<usize>,
    /// Hash of everything painting reads from the node itself.
    digest: u64,
    placement: Placement,
    text_style: TextStyle,
    /// The opacity, the motion and the transform that reach the node from above, its own included.
    fade: Fade,
    /// Which node the parts of a control under this one show the state of, and what of it they read; 0 for none.
    owner: u64,
    /// What its colors move with: in the scene's `motions` unless it is `None`.
    motion: Motion,
    start: usize,
    count: usize,
    /// It has a transform, a motion or round corners that clip: when it moves it hands its subtree something else.
    boxes: bool,
    /// It has a focus ring in `Kept::rings`, which `count` does not hold.
    ringed: bool,
}

impl Seen {
    fn drew_nothing(&self) -> bool {
        self.count == 0 && !self.ringed
    }
}

struct Kept {
    theme: Arc<Theme>,
    /// The `TextInk::revision` the texts were inked at.
    ink: u64,
    interaction: Interaction,
    nodes: Vec<Seen>,
    /// Per node, painting it reported something, so it is painted every frame to report it again.
    noisy: Vec<bool>,
    /// Per node, where the nodes under it end in tree order; of the tree `nodes` were last all looked at.
    ends: Vec<usize>,
    /// The paint order `commands` are in, and the layout's own list it was last found equal to.
    order: Vec<usize>,
    order_of: Option<Arc<Vec<usize>>>,
    /// Every node's commands, without the scroll bars and the `rings`.
    commands: Vec<Arc<Command>>,
    /// The focus rings of the nodes that clip their content; one of a hidden node may still be here.
    rings: Vec<Ring>,
    motions: Arc<HashMap<NodeKey, Motion>>,
    /// How many nodes are in a turned subtree: only then are the commands grouped into turned layers.
    turned: usize,
}

/// What a window's scene leaves for its next frame.
#[derive(Default)]
pub struct SceneMemory {
    kept: Option<Kept>,
    /// A list nobody holds any more, whose places the next list is written into.
    spare: Option<Vec<Arc<Command>>>,
}

impl SceneMemory {
    pub fn forget(&mut self) {
        self.kept = None;
    }

    /// Takes back a list of an earlier frame once nothing else holds it: the next list is written into it, and only
    /// the places that differ change, where a new list would count every command up and the old one every command
    /// down (40 000 commands touch 40 000 cache lines twice).
    /// Returns whether it was taken: nothing else held it.
    pub fn recycle(&mut self, list: Arc<DisplayList>) -> bool {
        let taken = Arc::try_unwrap(list).map(|list| self.recycle_commands(list.commands));
        taken.is_ok()
    }

    /// `recycle` for the commands of a list already taken apart.
    pub fn recycle_commands(&mut self, commands: Vec<Arc<Command>>) {
        self.spare = Some(commands);
    }

    /// The scene `build_scene_with` would build. `changes` say how `root` differs from the tree of the last call: a
    /// node they leave unmarked is not read again, and when they say nothing each node is compared with what was
    /// kept for it. `placed` are the nodes whose place in `layout` may differ from their place in the layout of
    /// the last call (`Frame::placed`, of every layout made since then): the place of the others is not looked at.
    /// `None` compares the place of every node.
    pub fn build(
        &mut self,
        root: &Node,
        layout: &Layout,
        (theme, ink): (&Arc<Theme>, &dyn TextInk),
        interaction: &Interaction,
        (changes, placed): (&TreeChanges, Option<&[usize]>),
    ) -> Scene {
        let sources = root.preorder(layout.nodes().len());
        self.build_from(&sources, layout, (theme, ink), interaction, (changes, placed))
    }

    /// `build` for a tree already listed in pre-order (`Node::preorder`).
    pub fn build_from(
        &mut self,
        sources: &[&Node],
        layout: &Layout,
        (theme, ink): (&Arc<Theme>, &dyn TextInk),
        interaction: &Interaction,
        (changes, placed): (&TreeChanges, Option<&[usize]>),
    ) -> Scene {
        let mut diagnostics = Diagnostics::default();
        let nodes = layout.nodes();
        // A run of nodes that came or went moves what was kept for the nodes after it, and the marks then say
        // which nodes of the new tree to look at.
        let spliced = changes.splice().filter(|splice| {
            let fits = |kept: &Kept| kept.nodes.len() + splice.inserted() == nodes.len() + splice.removed();
            splice.changed.len() == nodes.len() && self.kept.as_ref().is_some_and(fits)
        });
        let dropped = match (spliced, self.kept.as_mut()) {
            (Some(splice), Some(kept)) => kept.splice(splice, nodes),
            _ => false,
        };
        let marks = spliced.map_or_else(|| changes.marks(nodes.len()), |splice| Marks::Some(&splice.changed));
        let same_key = |index: usize| match (sources.get(index), nodes.get(index)) {
            (Some(source), Some(placed)) => source.key == placed.key,
            _ => false,
        };
        let together = sources.len() == nodes.len()
            && match marks {
                Marks::None => true,
                Marks::Some(changed) if changed.len() == nodes.len() => set_indices(changed).all(same_key),
                _ => sources
                    .iter()
                    .zip(nodes)
                    .all(|(source, placed)| source.key == placed.key),
            };
        if !together {
            self.kept = None;
            let message = format!(
                "the layout has {} nodes but the tree has {}, or their keys differ",
                nodes.len(),
                sources.len()
            );
            diagnostics.push(
                Diagnostic::new(Code::LayoutMismatch, message)
                    .hint("lay out the same tree you paint, after every change to it"),
            );
            return Scene {
                list: DisplayList::default(),
                diagnostics,
                motions: Arc::default(),
            };
        }
        // Keys used twice share one motion and one hover: such a tree (an error by itself) is painted whole, and
        // so is the one after it, since what was kept by key may belong to either of the two nodes.
        let unique = layout.has_unique_keys();
        let kept = self.kept.take().filter(|kept| {
            unique && Arc::ptr_eq(&kept.theme, theme) && kept.ink == ink.revision() && kept.nodes.len() == nodes.len()
        });
        let fresh = kept.is_none();
        let mut kept = kept.unwrap_or_else(|| Kept {
            theme: Arc::clone(theme),
            ink: ink.revision(),
            interaction: interaction.clone(),
            nodes: nodes.iter().map(unseen).collect(),
            noisy: vec![false; nodes.len()],
            ends: Vec::new(),
            order: Vec::new(),
            order_of: None,
            commands: Vec::new(),
            rings: Vec::new(),
            motions: Arc::default(),
            turned: 0,
        });
        let mut frame = Frame {
            sources,
            layout,
            theme,
            ink,
            fresh,
            repaint: vec![fresh; nodes.len()],
            scrollers: Vec::new(),
            resized: fresh || dropped,
        };
        // Only a tree with every node that may sit elsewhere named is looked at in parts.
        let told = !matches!(marks, Marks::Every);
        let named = placed.filter(|_| told && !fresh && kept.ends.len() == nodes.len());
        frame.find_changed(&mut kept, marks, named);
        if !fresh && kept.interaction != *interaction {
            let touched = [
                &kept.interaction.hover,
                &kept.interaction.pressed,
                &kept.interaction.focus,
                &interaction.hover,
                &interaction.pressed,
                &interaction.focus,
            ];
            for key in touched.into_iter().flatten() {
                if let Some(node) = layout.get(key) {
                    frame.repaint_with_parts(node.index);
                    frame.repaint_boxes_of(node);
                }
            }
            kept.interaction = interaction.clone();
        }
        frame.paint(&mut kept, interaction, &mut diagnostics);
        let commands = frame.with_overlays(&kept, interaction.hover.as_ref(), self.spare.take().unwrap_or_default());
        let commands = crate::turn::group_turned(commands, kept.turned > 0);
        let motions = Arc::clone(&kept.motions);
        self.kept = unique.then_some(kept);
        Scene {
            list: DisplayList { commands },
            diagnostics,
            motions,
        }
    }
}

impl Kept {
    /// Makes room for the new nodes where the removed ones were, so every kept entry is at its node's new place.
    /// Returns whether a removed node had painted commands: the list must then be put together again, even when
    /// the new nodes paint nothing and the paint order looks the same.
    fn splice(&mut self, splice: &Splice, placed: &[NodeLayout]) -> bool {
        let runs: Vec<PlacedRun> = splice.placed_runs().collect();
        let mut dropped = false;
        for run in &runs {
            for gone in self.nodes.iter().take(run.old_end()).skip(run.run.at) {
                dropped |= gone.count > 0;
                self.turned -= usize::from(gone.fade.turn.is_some());
                if gone.motion != Motion::None {
                    Arc::make_mut(&mut self.motions).remove(&gone.key);
                }
            }
        }
        // From the last run back, so the old places of the runs before it stay where they were.
        for run in runs.iter().rev() {
            let old_end = run.old_end();
            self.nodes.splice(
                run.run.at.min(self.nodes.len())..old_end.min(self.nodes.len()),
                placed.iter().take(run.new_end()).skip(run.new_at).map(unseen),
            );
            self.noisy.splice(
                run.run.at.min(self.noisy.len())..old_end.min(self.noisy.len()),
                std::iter::repeat_n(false, run.run.inserted),
            );
        }
        for (index, seen) in self.nodes.iter_mut().enumerate().skip(splice.at()) {
            if splice.before(index).is_none() {
                continue;
            }
            // A parent that is gone is no parent the node can have now, so it inherits anew.
            seen.parent = seen.parent.map(|parent| splice.after(parent).unwrap_or(usize::MAX));
        }
        self.rings.retain_mut(|ring| {
            let after = splice.after(ring.index);
            ring.index = after.unwrap_or(ring.index);
            after.is_some()
        });
        self.ends = look::subtree_ends(placed);
        dropped
    }
}

fn unseen(placed: &NodeLayout) -> Seen {
    Seen {
        key: placed.key.clone(),
        parent: placed.parent,
        digest: 0,
        placement: Placement::default(),
        text_style: TextStyle::default(),
        fade: Fade::default(),
        owner: 0,
        motion: Motion::None,
        start: 0,
        count: 0,
        boxes: false,
        ringed: false,
    }
}

struct Frame<'a> {
    sources: &'a [&'a Node],
    layout: &'a Layout,
    theme: &'a Theme,
    ink: &'a dyn TextInk,
    /// Nothing is kept: every node is painted.
    fresh: bool,
    repaint: Vec<bool>,
    /// Visible nodes that show a scroll bar.
    scrollers: Vec<usize>,
    /// Some node has another number of commands or another place in the paint order.
    resized: bool,
}

impl Frame<'_> {
    /// Marks a node whose hover, press or focus changed, and the parts under it that show its state.
    fn repaint_with_parts(&mut self, index: usize) {
        if let Some(slot) = self.repaint.get_mut(index) {
            *slot = true;
        }
        // In tree order a subtree is the run of nodes after its root whose parents are inside it.
        let subtree = self
            .layout
            .nodes()
            .iter()
            .zip(self.sources)
            .enumerate()
            .skip(index + 1)
            .take_while(|(_, (node, _))| node.parent.is_some_and(|parent| parent >= index));
        for (at, (_, source)) in subtree {
            if source.style.effects.part
                && let Some(slot) = self.repaint.get_mut(at)
            {
                *slot = true;
            }
        }
    }

    /// Marks the nodes around `target` that show its states, as they take the focus for it.
    fn repaint_boxes_of(&mut self, target: &NodeLayout) {
        let mut above = target.parent;
        while let Some(index) = above {
            let forwards = self
                .sources
                .get(index)
                .and_then(|source| source.forward_focus.as_deref());
            if forwards == Some(&target.key)
                && let Some(slot) = self.repaint.get_mut(index)
            {
                *slot = true;
            }
            above = self.layout.nodes().get(index).and_then(|node| node.parent);
        }
    }

    /// The frame's list: the kept commands with each scroll bar and ring after everything its node's subtree paints on
    /// the node's own layer (a popup in the subtree paints later anyway, above them).
    fn with_overlays(
        &self,
        kept: &Kept,
        hover: Option<&zelazo_ir::NodeKey>,
        mut into: Vec<Arc<Command>>,
    ) -> Vec<Arc<Command>> {
        let nodes = self.layout.nodes();
        let rings = kept.rings.iter().enumerate().filter_map(|(at, ring)| {
            let node = nodes.get(ring.index).filter(|node| node.visible)?;
            Some((self.end_of_subtree(kept, node), OverlayKind::Ring, ring.index, at))
        });
        let bars = self.scrollers.iter().filter_map(|&index| {
            let end = self.end_of_subtree(kept, nodes.get(index)?);
            Some((end, OverlayKind::Bars, index, index))
        });
        let mut overlays: Vec<(usize, OverlayKind, usize, usize)> = rings.chain(bars).collect();
        overlays.sort_unstable();
        let look = bar_look(self.theme);
        let chain = hover_chain(self.layout, hover);
        let mut written = 0;
        let mut copied = 0;
        for (end, kind, index, at) in overlays {
            let end = end.min(kept.commands.len());
            crate::shared::write_shared(
                &mut into,
                &mut written,
                kept.commands.get(copied..end).unwrap_or_default(),
            );
            copied = copied.max(end);
            if kind == OverlayKind::Ring {
                let ring = kept.rings.get(at).map_or(&[][..], |ring| ring.commands.as_slice());
                crate::shared::write_shared(&mut into, &mut written, ring);
            } else if let Some(node) = nodes.get(index) {
                let turn = kept.nodes.get(index).and_then(|seen| seen.fade.turn.as_ref());
                let bars: Vec<Arc<Command>> = scroll_bar_commands(node, look, turn, chain.contains(&index)).collect();
                crate::shared::write_shared(&mut into, &mut written, &bars);
            }
        }
        crate::shared::write_shared(&mut into, &mut written, kept.commands.get(copied..).unwrap_or_default());
        into.truncate(written);
        into
    }

    /// Where in the kept commands the subtree of `node` ends on the node's own layer. In paint order a layer's nodes
    /// follow each other in tree order, so the node's descendants on its layer are a run right after it.
    fn end_of_subtree(&self, kept: &Kept, node: &NodeLayout) -> usize {
        let nodes = self.layout.nodes();
        let below = |position: usize| {
            kept.order
                .get(position)
                .and_then(|&index| nodes.get(index))
                .is_some_and(|other| {
                    (other.layer, other.lift) == (node.layer, node.lift) && is_under(nodes, node.index, other.index)
                })
        };
        let (mut low, mut high) = (node.z, kept.order.len());
        while low < high {
            let middle = low + (high - low) / 2;
            if below(middle) {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        kept.order
            .get(low)
            .and_then(|&index| kept.nodes.get(index))
            .map_or(kept.commands.len(), |next| next.start)
    }
}

fn is_under(nodes: &[NodeLayout], ancestor: usize, node: usize) -> bool {
    let mut at = nodes.get(node).and_then(|node| node.parent);
    while let Some(index) = at {
        if index == ancestor {
            return true;
        }
        // Parents come first in tree order.
        if index < ancestor {
            return false;
        }
        at = nodes.get(index).and_then(|node| node.parent);
    }
    false
}
