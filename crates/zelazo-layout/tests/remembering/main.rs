//! A layout that remembers the last frame must be exactly the layout from scratch, whatever changed in between.

use std::collections::BTreeMap;

use zelazo_ir::{Node, NodeKey, Size, TreeChanges};
use zelazo_layout::{
    Available, EstimateMeasure, Layout, LayoutMemory, Measure, layout_window_remembering, layout_window_scrolled,
};

mod cases;
mod random;

use random::*;

/// The estimate with a title set wider than any other text, so a text measured in another typography than it is in
/// lands elsewhere.
struct Typed(EstimateMeasure);

impl Measure for Typed {
    fn measure(&self, node: &Node, known: Size<Option<f32>>, available: Size<Available>) -> Size<f32> {
        let titled = node
            .style
            .typography
            .as_ref()
            .is_some_and(|token| token.as_str() == "type.title");
        let wider = if titled { 1.5 } else { 1.0 };
        let measure = EstimateMeasure {
            char_width: self.0.char_width * wider,
            line_height: self.0.line_height * wider,
        };
        measure.measure(node, known, available)
    }

    fn answers_from_the_node(&self) -> bool {
        self.0.answers_from_the_node()
    }

    fn reads_available_height(&self) -> bool {
        self.0.reads_available_height()
    }
}

/// Two memories over the same frames: one told nothing about what changed, one told exactly what did.
#[derive(Default)]
struct Kept {
    untold: LayoutMemory,
    memory: LayoutMemory,
    last: Option<Node>,
}

impl Kept {
    fn lay_out(
        &mut self,
        root: Node,
        viewport: Size<f32>,
        measure: EstimateMeasure,
        scroll: &BTreeMap<NodeKey, (f64, f64)>,
        epoch: u64,
    ) -> Layout {
        let changes = self
            .last
            .as_ref()
            .map_or(TreeChanges::All, |last| TreeChanges::between(last, &root));
        let all = TreeChanges::All;
        let untold = layout_window_remembering(&root, viewport, &Typed(measure), scroll, epoch, &all, &mut self.untold);
        let layout = layout_window_remembering(
            &root,
            viewport,
            &Typed(measure),
            scroll,
            epoch,
            &changes,
            &mut self.memory,
        );
        equal(&untold, &layout, "told what changed or not");
        assert_eq!(untold.stats, layout.stats, "as much is measured either way");
        self.last = Some(root);
        layout
    }
}

fn same(spec: &Spec, viewport: Size<f32>, measure: EstimateMeasure, epoch: u64, memory: &mut Kept, note: &str) {
    same_scrolled(spec, viewport, measure, &BTreeMap::new(), epoch, memory, note);
}

fn same_scrolled(
    spec: &Spec,
    viewport: Size<f32>,
    measure: EstimateMeasure,
    scroll: &BTreeMap<NodeKey, (f64, f64)>,
    epoch: u64,
    memory: &mut Kept,
    note: &str,
) {
    let root = spec.node();
    let fresh = layout_window_scrolled(&root, viewport, &Typed(measure), scroll);
    let kept = memory.lay_out(root, viewport, measure, scroll, epoch);
    equal(&fresh, &kept, note);
}

fn equal(fresh: &Layout, kept: &Layout, note: &str) {
    assert_eq!(fresh.nodes(), kept.nodes(), "{note}");
    assert_eq!(fresh.diagnostics, kept.diagnostics, "{note}");
    // Bit for bit, which `==` is not for a negative zero.
    assert_eq!(
        serde_json::to_string(fresh.nodes()).ok(),
        serde_json::to_string(kept.nodes()).ok(),
        "{note}"
    );
    let order = |layout: &Layout| layout.paint_order().map(|node| node.index).collect::<Vec<_>>();
    assert_eq!(order(fresh), order(kept), "{note}");
    let scrolling = |layout: &Layout| layout.scrolling().map(|node| node.index).collect::<Vec<_>>();
    assert_eq!(scrolling(fresh), scrolling(kept), "{note}");
    for node in fresh.nodes() {
        assert_eq!(
            fresh.get(&node.key).map(|found| found.index),
            kept.get(&node.key).map(|found| found.index),
            "{note}"
        );
    }
}

#[test]
fn a_remembered_layout_equals_the_layout_from_scratch_over_random_changes() {
    for seed in 1..=24_u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut next_key = 0;
        let mut spec = random_tree(&mut random, &mut next_key, 4);
        // A third of the trees start as a single text, which no change can grow.
        while spec.count() < 12 {
            spec = random_tree(&mut random, &mut next_key, 4);
        }
        let measure = EstimateMeasure::default();
        let mut memory = Kept::default();
        let mut viewport = Size {
            width: 800.0,
            height: 600.0,
        };
        let mut scroll = BTreeMap::new();
        for step in 0..150 {
            if random.below(12) == 0 {
                viewport.width = 300.0 + random.below(700) as f32;
            }
            for _ in 0..=random.below(3) {
                mutate(&mut spec, &mut random, &mut next_key);
            }
            if random.below(3) == 0 {
                scroll = random_scroll(&spec, &mut random);
            }
            let note = format!("seed {seed} step {step}");
            same_scrolled(&spec, viewport, measure, &scroll, 0, &mut memory, &note);
            // The same tree again: nothing is dirty and the answer is the same.
            same_scrolled(
                &spec,
                viewport,
                measure,
                &scroll,
                0,
                &mut memory,
                &format!("{note} again"),
            );
            // Only scrolled: what moves with a scroll above it is moved, not placed anew.
            scroll = random_scroll(&spec, &mut random);
            same_scrolled(
                &spec,
                viewport,
                measure,
                &scroll,
                0,
                &mut memory,
                &format!("{note} scrolled"),
            );
        }
    }
}
