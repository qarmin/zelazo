//! The dock tree under thousands of random operations: every panel stays exactly once, no group but a lone root is
//! empty, active tabs and fractions stay in range, and a saved layout loads back the same.

use zelazo_widgets::{DockInput, DockNode, DockState, DockZone, Split, place};

/// xorshift: the same operations on every run, without a dependency.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0.wrapping_shl(13);
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0.wrapping_shl(17);
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const PANELS: [&str; 6] = ["a", "b", "c", "d", "e", "f"];

fn groups(state: &DockState) -> Vec<(Vec<String>, usize)> {
    let room = zelazo_layout::Rect::new(0.0, 0.0, 1000.0, 800.0);
    place(&state.root, room, 6.0, &mut String::new())
        .0
        .into_iter()
        .map(|group| (group.panels, group.active))
        .collect()
}

fn check(state: &DockState, step: usize) {
    let groups = groups(state);
    let mut seen: Vec<&String> = groups.iter().flat_map(|(panels, _)| panels).collect();
    let count = seen.len();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), count, "step {step}: a panel appears twice: {groups:?}");
    if groups.len() > 1 {
        assert!(
            groups.iter().all(|(panels, _)| !panels.is_empty()),
            "step {step}: an empty group: {groups:?}"
        );
    }
    for (panels, active) in &groups {
        assert!(
            *active < panels.len().max(1),
            "step {step}: active {active} of {panels:?}"
        );
    }
    fn fractions(node: &DockNode) -> bool {
        match node {
            DockNode::Tabs { .. } => true,
            DockNode::Split {
                fraction,
                first,
                second,
                ..
            } => (0.1..=0.9).contains(fraction) && fractions(first) && fractions(second),
        }
    }
    assert!(fractions(&state.root), "step {step}: a fraction out of range");
    let back = DockState::from_layout_json(&state.layout_json()).expect("a saved layout loads");
    assert_eq!(back.root, state.root, "step {step}");
}

#[test]
fn random_moves_closes_and_resizes_keep_the_tree_sound() {
    for seed in 1..=20_u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut state = DockState::new(DockNode::split(
            Split::Horizontal,
            0.5,
            DockNode::tabs(["a", "b"]),
            DockNode::tabs(["c", "d", "e", "f"]),
        ));
        for step in 0..300 {
            let present: Vec<String> = groups(&state).into_iter().flat_map(|(panels, _)| panels).collect();
            let pick = |random: &mut Random| {
                present
                    .get(random.below(present.len()))
                    .cloned()
                    .unwrap_or_else(|| PANELS[random.below(PANELS.len())].to_owned())
            };
            let zones = [
                DockZone::Center,
                DockZone::Before,
                DockZone::After,
                DockZone::Left,
                DockZone::Right,
                DockZone::Top,
                DockZone::Bottom,
            ];
            let input = match random.below(10) {
                0 => DockInput::Close(pick(&mut random)),
                1 => DockInput::Activate(pick(&mut random)),
                2 => DockInput::Resize {
                    path: (0..random.below(4))
                        .map(|_| if random.below(2) == 0 { '0' } else { '1' })
                        .collect(),
                    fraction: random.below(140) as f32 / 100.0 - 0.2,
                },
                3 => DockInput::Drag {
                    panel: pick(&mut random),
                    x: random.below(1000) as f32,
                    y: random.below(800) as f32,
                },
                _ => DockInput::Move {
                    panel: pick(&mut random),
                    onto: pick(&mut random),
                    zone: zones[random.below(zones.len())],
                },
            };
            state.apply(input);
            check(&state, step);
            if present.len() < 2 {
                // Everything closed: start over, so the moves have something to move.
                state = DockState::new(DockNode::tabs(PANELS));
            }
        }
    }
}
