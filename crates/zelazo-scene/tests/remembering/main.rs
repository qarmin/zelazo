//! A scene that remembers the last frame must be exactly the scene built from scratch, whatever changed in between.

use std::{collections::BTreeMap, sync::Arc};

use zelazo_ir::{Interaction, Node, NodeKey, Size, TreeChanges};
use zelazo_layout::{EstimateMeasure, Layout, LayoutMemory, layout_frame};
use zelazo_scene::{NoInk, Scene, SceneMemory, build_scene_with, diff};
use zelazo_theme::Theme;

mod cases;
mod random;
mod rings;

use random::*;

fn same(fresh: &Scene, kept: &Scene, note: &str) {
    assert_eq!(fresh.list.commands.len(), kept.list.commands.len(), "{note}");
    for (index, (fresh, kept)) in fresh.list.commands.iter().zip(&kept.list.commands).enumerate() {
        assert_eq!(fresh, kept, "{note}, command {index}");
    }
    assert_eq!(fresh.list.to_json().ok(), kept.list.to_json().ok(), "{note}");
    assert_eq!(fresh.diagnostics, kept.diagnostics, "{note}");
    assert_eq!(fresh.motions, kept.motions, "{note}");
}

/// The layout and two scene memories over the same frames: one told what changed in the tree, one told nothing.
struct Frames {
    layout: LayoutMemory,
    told: SceneMemory,
    untold: SceneMemory,
    last: Option<Node>,
    shown: Option<Scene>,
    shared: usize,
    /// Frames whose tree was the last one with a run of nodes replaced.
    spliced: usize,
}

impl Frames {
    fn new() -> Self {
        Self {
            layout: LayoutMemory::default(),
            told: SceneMemory::default(),
            untold: SceneMemory::default(),
            last: None,
            shown: None,
            shared: 0,
            spliced: 0,
        }
    }

    fn frame(
        &mut self,
        root: Node,
        theme: &Arc<Theme>,
        interaction: &Interaction,
        scroll: &BTreeMap<NodeKey, (f64, f64)>,
        note: &str,
    ) -> Layout {
        let viewport = Size {
            width: 500.0,
            height: 400.0,
        };
        let changes = self
            .last
            .as_ref()
            .map_or(TreeChanges::All, |last| TreeChanges::between(last, &root));
        let measure = EstimateMeasure::default();
        // As a window does: the layout finds what changed (also a run of nodes that came or went), the scene is told.
        let laid = layout_frame(&root, viewport, &measure, scroll, 0, &changes, &mut self.layout);
        let layout = laid.layout;
        self.spliced += usize::from(laid.changes.splice().is_some());
        let fresh = build_scene_with(&root, &layout, theme, interaction);
        let told = self.told.build(
            &root,
            &layout,
            (theme, &NoInk),
            interaction,
            (&laid.changes, laid.placed.as_deref()),
        );
        let untold = self
            .untold
            .build(&root, &layout, (theme, &NoInk), interaction, (&TreeChanges::All, None));
        same(&fresh, &told, &format!("{note} told"));
        same(&fresh, &untold, &format!("{note} untold"));
        // What the window repaints is the same whether the lists share their commands or not.
        if let Some(shown) = &self.shown {
            let between = |next: &Scene| diff(&shown.list, &next.list);
            assert_eq!(between(&fresh), between(&told), "{note}");
            self.shared += shown
                .list
                .commands
                .iter()
                .zip(&told.list.commands)
                .filter(|(before, after)| Arc::ptr_eq(before, after))
                .count();
        }
        self.shown = Some(told);
        self.last = Some(root);
        layout
    }
}

#[test]
fn a_remembered_scene_equals_the_scene_from_scratch_over_random_changes() {
    let themes = [Arc::new(Theme::dark()), Arc::new(Theme::light())];
    let (mut shared, mut spliced) = (0, 0);
    for seed in 1..=20_u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut next_key = 0;
        let mut spec = random_tree(&mut random, &mut next_key, 4);
        while spec.count() < 40 {
            spec = random_tree(&mut random, &mut next_key, 4);
        }
        let mut frames = Frames::new();
        let mut theme = 0;
        let mut interaction = Interaction::default();
        let mut scroll = BTreeMap::new();
        for step in 0..120 {
            let mut keys = Vec::new();
            spec.keys(&mut keys);
            match random.below(10) {
                0..=4 => {
                    for _ in 0..=random.below(2) {
                        mutate(&mut spec, &mut random, &mut next_key);
                    }
                }
                5 | 6 => interaction = random_interaction(&spec, &keys, &mut random),
                7 => scroll = random_scroll(&keys, &mut random),
                8 if random.one_in(4) => theme = 1 - theme,
                _ => {}
            }
            let Some(colors) = themes.get(theme) else {
                continue;
            };
            let note = format!("seed {seed} step {step}");
            drop(frames.frame(spec.node(), colors, &interaction, &scroll, &note));
        }
        shared += frames.shared;
        spliced += frames.spliced;
    }
    assert!(
        shared > 10_000,
        "only {shared} commands were kept from one frame to the next"
    );
    assert!(
        spliced > 30,
        "only {spliced} frames took the last tree with a run of nodes replaced"
    );
}
