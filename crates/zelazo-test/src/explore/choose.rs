use std::{
    collections::{BTreeSet, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
};

use zelazo_ir::{EventKind, NodeKey, Role, Value};

use crate::{
    explore::{
        Explore,
        action::{Action, Kind, Press},
        rules::{top_modal, usable},
    },
    random::Random,
    tree::{TreeDump, TreeNode},
};

/// Stock text for a field: empty, long, Polish letters, numbers at and past the edges, markup, a tab; scripts the
/// bundled fonts lack (CJK) only through `Explore::texts`.
const EDGE_TEXTS: [&str; 11] = [
    "",
    "a",
    "żółw ŹDŹBŁO",
    "0",
    "-1",
    "99999999999999999999",
    "1.5",
    "   ",
    "<b>&amp;</b>",
    "a very long text that keeps going well past the width of any field it could be typed into, and then some more",
    "\t",
];

/// Zoom steps: a little and a lot, in and out, and past what a zoom allows.
const PINCH_SCALES: [f32; 6] = [0.1, 0.5, 0.8, 1.25, 2.0, 10.0];

/// Where the explorer may act, as index paths of subtrees: never in `denied`, and only in `only` when it has any.
#[derive(Default)]
pub(crate) struct Scope {
    pub(crate) denied: Vec<Vec<u32>>,
    pub(crate) only: Option<Vec<Vec<u32>>>,
}

impl Scope {
    fn admits(&self, idx: &[u32]) -> bool {
        !self.denied.iter().any(|path| idx.starts_with(path))
            && self
                .only
                .as_ref()
                .is_none_or(|only| only.iter().any(|path| idx.starts_with(path)))
    }
}

/// Every action a person can take now, a node and a kind each: controls shown, enabled, in the window, inside the
/// top modal when one is open, not destructive and in scope.
pub(crate) fn choices(tree: &TreeDump, scope: &Scope) -> Vec<(NodeKey, Kind)> {
    let modal = top_modal(tree).map(|modal| modal.idx.as_slice());
    tree.nodes
        .iter()
        .filter(|node| {
            usable(node)
                && !node.destructive
                && node.covered_by.is_none()
                && modal.is_none_or(|modal| node.idx.starts_with(modal))
                && scope.admits(&node.idx)
        })
        .flat_map(|node| {
            let scrollable = node.scroll.as_ref().is_some_and(|s| s.max_x > 0.0 || s.max_y > 0.0);
            let text_field = matches!(node.state.value, Some(Value::Text(_)))
                && !node.state.read_only
                && node
                    .listens
                    .iter()
                    .any(|kind| matches!(kind, EventKind::Change | EventKind::Text));
            Kind::of(&node.listens, scrollable, text_field)
                .into_iter()
                .map(|kind| (node.key.clone(), kind))
        })
        .collect()
}

/// Which screen the choices make: their keys with digits left out, so rows that scroll in are not a new screen.
pub(crate) fn screen_of(choices: &[(NodeKey, Kind)]) -> u64 {
    let shapes: BTreeSet<(String, Kind)> = choices
        .iter()
        .map(|(key, kind)| (key.as_str().chars().filter(|c| !c.is_ascii_digit()).collect(), *kind))
        .collect();
    let mut hasher = DefaultHasher::new();
    for shape in &shapes {
        shape.hash(&mut hasher);
    }
    hasher.finish()
}

/// Whether the two trees look the same to a person: the keys, texts, states, places and scroll of the nodes, not hover
/// or focus. The caret and the selection that a text field shows only while it has the focus are not compared when the
/// focus left it between the two.
pub(crate) fn looks_the_same(before: &TreeDump, after: &TreeDump) -> bool {
    let field = |node: &&TreeNode| node.focused && matches!(node.role, Role::TextInput | Role::TextArea);
    let field_of = |tree: &TreeDump| tree.nodes.iter().find(field).map(|node| node.key.clone());
    let left = field_of(before).filter(|field| field_of(after).as_ref() != Some(field));
    look(before, left.as_ref()) == look(after, left.as_ref())
}

/// A hash of the tree without what is inside the node `without`.
fn look(tree: &TreeDump, without: Option<&NodeKey>) -> u64 {
    let mut hasher = DefaultHasher::new();
    let left_out = without
        .and_then(|key| tree.nodes.iter().position(|node| node.key == *key))
        .map_or(0..0, |field| {
            let after = tree.nodes.iter().skip(field + 1);
            let inside = after.take_while(|node| node.parent.is_some_and(|parent| parent >= field));
            field + 1..field + 1 + inside.count()
        });
    let compared = tree
        .nodes
        .iter()
        .enumerate()
        .filter(|(index, _)| !left_out.contains(index));
    for (_, node) in compared {
        node.key.as_str().hash(&mut hasher);
        node.name.hash(&mut hasher);
        node.text.hash(&mut hasher);
        node.visible.hash(&mut hasher);
        serde_json::to_string(&node.state).unwrap_or_default().hash(&mut hasher);
        for edge in [node.rect.x, node.rect.y, node.rect.width, node.rect.height] {
            edge.to_bits().hash(&mut hasher);
        }
        if let Some(scroll) = &node.scroll {
            scroll.offset_x.to_bits().hash(&mut hasher);
            scroll.offset_y.to_bits().hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// Chooses the next action: untried node actions weigh the most, ones that led to a new screen a little more, and
/// every action less the more it was tried; now and then a key for the whole window, a wait, a theme or a blind step.
#[derive(Default)]
pub(crate) struct Chooser {
    tried: HashMap<(NodeKey, Kind), u32>,
    productive: HashMap<(NodeKey, Kind), u32>,
    last: Option<(NodeKey, Kind)>,
}

impl Chooser {
    pub(crate) fn next(
        &mut self,
        random: &mut Random,
        plan: &Explore,
        tree: &TreeDump,
        choices: &[(NodeKey, Kind)],
    ) -> Action {
        self.last = None;
        if random.below(100) < plan.blind_share() {
            return blind(random, tree);
        }
        if choices.is_empty() || random.below(100) < 10 {
            return window_wide(random, plan);
        }
        let weights: Vec<u32> = choices
            .iter()
            .map(|choice| {
                let tries = self.tried.get(choice).copied().unwrap_or(0);
                let base =
                    if tries == 0 { 24 } else { 4 } + 4 * self.productive.get(choice).copied().unwrap_or(0).min(2);
                (base * 8 / (8 + tries)).max(1)
            })
            .collect();
        let Some((key, kind)) = random.weighted(&weights).and_then(|index| choices.get(index)).cloned() else {
            return window_wide(random, plan);
        };
        *self.tried.entry((key.clone(), kind)).or_insert(0) += 1;
        self.last = Some((key.clone(), kind));
        let node = tree.nodes.iter().find(|node| node.key == key);
        node_action(random, plan, key, kind, node)
    }

    /// Remembers whether the last node action led to a screen not seen before.
    pub(crate) fn learn(&mut self, new_screen: bool) {
        if let Some(choice) = self.last.take()
            && new_screen
        {
            *self.productive.entry(choice).or_insert(0) += 1;
        }
    }
}

fn node_action(random: &mut Random, plan: &Explore, key: NodeKey, kind: Kind, node: Option<&TreeNode>) -> Action {
    let signed = |random: &mut Random, most: u32| (random.below(2 * most) as f32 - most as f32).round();
    match kind {
        Kind::Click => Action::Click { key },
        Kind::DoubleClick => Action::DoubleClick { key },
        Kind::ContextClick => Action::ContextClick { key },
        Kind::Hold => Action::Hold { key },
        Kind::Hover => Action::Hover { key },
        Kind::Scroll => {
            let across = node
                .and_then(|node| node.scroll.as_ref())
                .is_some_and(|scroll| scroll.max_x > 0.0 && (scroll.max_y <= 0.0 || random.below(4) == 0));
            let delta = signed(random, 400);
            let (dx, dy) = if across { (delta, 0.0) } else { (0.0, delta) };
            Action::Scroll { key, dx, dy }
        }
        Kind::Type => {
            let own = plan.texts.get(&key).filter(|values| !values.is_empty());
            let text = match own {
                Some(values) => {
                    let index = random.below(u32::try_from(values.len()).unwrap_or(u32::MAX));
                    values.get(index as usize).cloned().unwrap_or_default()
                }
                None => random.pick(&EDGE_TEXTS).unwrap_or_default().to_owned(),
            };
            Action::Type { key, text }
        }
        Kind::Key => Action::Key {
            press: random.pick(&Press::ON_FOCUSED).unwrap_or(Press::Enter),
            key: Some(key),
        },
        Kind::Drag => Action::Drag {
            dx: signed(random, 200),
            dy: signed(random, 200),
            key,
        },
        Kind::Pinch => Action::Pinch {
            scale: random.pick(&PINCH_SCALES).unwrap_or(2.0),
            key,
        },
    }
}

fn window_wide(random: &mut Random, plan: &Explore) -> Action {
    match random.below(10) {
        0..=3 => Action::Key {
            key: None,
            press: Press::Tab,
        },
        4 => Action::Key {
            key: None,
            press: Press::ShiftTab,
        },
        5 | 6 => Action::Key {
            key: None,
            press: Press::Escape,
        },
        7 | 8 => Action::Wait {
            ms: random.pick(&[16_u64, 120, 600, 2000]).unwrap_or(16),
        },
        _ => match plan
            .themes
            .as_deref()
            .and_then(|themes| themes.get(random.below(u32::try_from(themes.len()).unwrap_or(0)) as usize))
        {
            Some(theme) => Action::Theme {
                name: theme.name.clone(),
            },
            None => Action::Wait { ms: 16 },
        },
    }
}

fn blind(random: &mut Random, tree: &TreeDump) -> Action {
    let window = (tree.window.width, tree.window.height);
    let (x, y) = random.point(window);
    match random.below(4) {
        0 => Action::ClickAt { x, y },
        1 => Action::HoverAt { x, y },
        2 => Action::WheelAt {
            x,
            y,
            dx: 0.0,
            dy: random.below(400) as f32 - 200.0,
        },
        _ => {
            let (to_x, to_y) = random.point(window);
            Action::DragAt { x, y, to_x, to_y }
        }
    }
}
