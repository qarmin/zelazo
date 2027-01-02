use std::collections::BTreeMap;

use zelazo_ir::{
    Dimension, Display, Edges, FlexDirection, Layer, LayoutStyle, Node, NodeKey, NodeMark, Overflow, Position, Size,
    Style, WritingDirection,
};

pub(crate) struct Random(pub(crate) u64);

impl Random {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub(crate) fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

#[derive(Clone)]
pub(crate) struct Spec {
    key: String,
    text: Option<String>,
    layout: LayoutStyle,
    typography: Option<&'static str>,
    direction: Option<WritingDirection>,
    /// What placing reads besides the layout style: the layer, a border, a fill, an opacity and whether it overhangs.
    look: Look,
    children: Vec<Self>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Look {
    popup: bool,
    border: bool,
    wide_border: bool,
    fill: bool,
    opacity: Option<u8>,
    overhangs: bool,
    placement: zelazo_ir::Placement,
}

impl Spec {
    pub(crate) fn node(&self) -> Node {
        // A text keeps the children it is given, which the layout leaves unsolved.
        let node = match &self.text {
            Some(text) => Node::text(self.key.as_str(), text.as_str()),
            None => Node::container(self.key.as_str()),
        };
        let node = node.with_children(self.children.iter().map(Self::node));
        let mut style = Style {
            typography: self.typography.map(Into::into),
            border: self.look.border.then(|| "color.border".into()),
            fill: self.look.fill.then(|| "color.surface".into()),
            ..Style::default()
        };
        style.effects.direction = self.direction;
        style.effects.opacity = self.look.opacity;
        style.effects.border_width = self.look.wide_border.then_some(zelazo_ir::Px(3.0));
        let mut node = node.layout(self.layout.clone()).style(style);
        if self.look.popup {
            node.layer = Layer::Popup;
        }
        node.marks.set(NodeMark::Overhangs, self.look.overhangs);
        node.placement = self.look.placement;
        node
    }

    pub(crate) fn keys(&self, into: &mut Vec<String>) {
        into.push(self.key.clone());
        for child in &self.children {
            child.keys(into);
        }
    }

    pub(crate) fn count(&self) -> usize {
        1 + self.children.iter().map(Self::count).sum::<usize>()
    }

    /// The node `n` steps into the pre-order of this tree.
    pub(crate) fn nth(&mut self, n: &mut usize) -> Option<&mut Self> {
        if *n == 0 {
            return Some(self);
        }
        *n -= 1;
        self.children.iter_mut().find_map(|child| child.nth(n))
    }

    /// The parent of the node `n` steps into the pre-order, and the position of the node among its siblings.
    pub(crate) fn parent_of(&mut self, n: &mut usize) -> Option<(&mut Self, usize)> {
        let sizes: Vec<usize> = self.children.iter().map(Self::count).collect();
        let mut start = 0;
        for (position, size) in sizes.into_iter().enumerate() {
            if *n == start + 1 {
                return Some((self, position));
            }
            if *n <= start + size {
                *n -= start + 1;
                return self.children.get_mut(position)?.parent_of(n);
            }
            start += size;
        }
        None
    }
}

pub(crate) fn pick<T: Copy>(random: &mut Random, options: &[T]) -> Option<T> {
    options.get(random.below(options.len())).copied()
}

pub(crate) fn random_layout(random: &mut Random) -> LayoutStyle {
    let width = (random.below(2) == 0).then(|| Dimension::Px(20.0 + random.below(200) as f32));
    let height = (random.below(3) == 0).then(|| Dimension::Px(10.0 + random.below(80) as f32));
    LayoutStyle {
        // Now and then a number that is not finite: the node is solved with the default style and reported.
        gap: match random.below(40) {
            0 => f32::NAN,
            1 => f32::INFINITY,
            other => (other % 12) as f32,
        },
        grow: random.below(3) as f32,
        wrap: random.below(3) == 0,
        direction: pick(random, &[FlexDirection::Row, FlexDirection::Column]).unwrap_or_default(),
        padding: Edges::all(random.below(8) as f32),
        overflow_x: random_overflow(random),
        overflow_y: random_overflow(random),
        display: if random.below(12) == 0 {
            Display::Hidden
        } else {
            Display::default()
        },
        size: Size {
            width: width.unwrap_or(Dimension::Auto),
            height: height.unwrap_or(Dimension::Auto),
        },
        position: match random.below(12) {
            0..=2 => Position::Absolute,
            3 => Position::Fixed,
            _ => Position::Relative,
        },
        inset: random_inset(random),
        ..LayoutStyle::default()
    }
}

/// Offsets as a virtual list moves its rows: now and then from both sides, so the insets give the box its size.
pub(crate) fn random_inset(random: &mut Random) -> Edges<Option<f32>> {
    let mut side = || (random.below(3) == 0).then(|| random.below(60) as f32 - 10.0);
    Edges {
        top: side(),
        right: side(),
        bottom: side(),
        left: side(),
    }
}

pub(crate) fn random_overflow(random: &mut Random) -> Overflow {
    match random.below(8) {
        0 => Overflow::Clip,
        1 | 2 => Overflow::Scroll,
        _ => Overflow::Visible,
    }
}

pub(crate) fn random_look(random: &mut Random) -> Look {
    Look {
        popup: random.below(10) == 0,
        border: random.below(3) == 0,
        wide_border: random.below(3) == 0,
        fill: random.below(3) == 0,
        opacity: pick(random, &[None, None, Some(100), Some(40)]).flatten(),
        overhangs: random.below(6) == 0,
        placement: random_placement(random),
    }
}

pub(crate) fn random_placement(random: &mut Random) -> zelazo_ir::Placement {
    use zelazo_ir::{Anchor, AnchorAlign, AnchorSide, Placement};
    match random.below(24) {
        0 | 1 => Placement::KeptInWindow,
        2 | 3 => {
            let side = pick(
                random,
                &[AnchorSide::Top, AnchorSide::Bottom, AnchorSide::Left, AnchorSide::Right],
            );
            let align = pick(random, &[AnchorAlign::Start, AnchorAlign::Center, AnchorAlign::End]);
            let anchor = Anchor::new(side.unwrap_or_default()).align(align.unwrap_or_default());
            let anchor = if random.below(2) == 0 { anchor } else { anchor.fit() };
            Placement::Anchored(
                anchor
                    .gap(random.below(3) as f32 * 2.5)
                    .margin(random.below(2) as f32 * 4.0),
            )
        }
        _ => Placement::Flow,
    }
}

pub(crate) fn random_text(random: &mut Random) -> String {
    let words = [
        "layout",
        "is",
        "remembered",
        "and",
        "must",
        "not",
        "go",
        "stale",
        "a",
        "b",
    ];
    (0..=random.below(8))
        .filter_map(|_| pick(random, &words))
        .collect::<Vec<_>>()
        .join(" ")
}

fn random_typography(random: &mut Random) -> Option<&'static str> {
    pick(random, &[None, Some("type.body"), Some("type.title")]).flatten()
}

fn random_direction(random: &mut Random) -> Option<WritingDirection> {
    pick(
        random,
        &[None, None, Some(WritingDirection::Ltr), Some(WritingDirection::Rtl)],
    )
    .flatten()
}

pub(crate) fn random_tree(random: &mut Random, next_key: &mut usize, depth: usize) -> Spec {
    *next_key += 1;
    let key = format!("n{next_key}");
    if depth > 0 && random.below(3) != 0 {
        let children = (0..=random.below(4))
            .map(|_| random_tree(random, next_key, depth - 1))
            .collect();
        return Spec {
            key,
            text: None,
            layout: random_layout(random),
            typography: random_typography(random),
            direction: random_direction(random),
            look: random_look(random),
            children,
        };
    }
    Spec {
        key,
        text: Some(random_text(random)),
        layout: random_layout(random),
        typography: random_typography(random),
        direction: random_direction(random),
        look: random_look(random),
        children: Vec::new(),
    }
}

/// One change of the kind a view makes between two frames.
pub(crate) fn mutate(spec: &mut Spec, random: &mut Random, next_key: &mut usize) {
    let total = spec.count();
    let mut at = random.below(total);
    match random.below(16) {
        // A window of rows moved on: some children go at one end, as many or other counts come at the other.
        14 | 15 => {
            if let Some(node) = spec
                .nth(&mut at)
                .filter(|node| node.text.is_none() && node.children.len() > 1)
            {
                let gone = 1 + random.below(node.children.len() - 1);
                let come = random.below(gone + 2);
                let new: Vec<Spec> = (0..come).map(|_| random_tree(random, next_key, 1)).collect();
                if random.below(2) == 0 {
                    node.children.drain(..gone);
                    node.children.extend(new);
                } else {
                    node.children.truncate(node.children.len() - gone);
                    node.children.splice(0..0, new);
                }
            }
        }
        // A node takes its next sibling in as its last child, or lets its last child out to be its next sibling:
        // the nodes stay in the same order, only under other parents.
        11 if total > 1 => {
            let mut n = at.max(1);
            // Now and then into a text, where the sibling and what is under it are not solved until they are let out.
            let into_text = random.below(3) == 0;
            if let Some((parent, position)) = spec.parent_of(&mut n)
                && position + 1 < parent.children.len()
                && parent
                    .children
                    .get(position)
                    .is_some_and(|node| node.text.is_none() || into_text)
            {
                let sibling = parent.children.remove(position + 1);
                if let Some(node) = parent.children.get_mut(position) {
                    node.children.push(sibling);
                }
            }
        }
        12 if total > 1 => {
            let mut n = at.max(1);
            if let Some((parent, position)) = spec.parent_of(&mut n)
                && let Some(child) = parent.children.get_mut(position).and_then(|node| node.children.pop())
            {
                parent.children.insert(position + 1, child);
            }
        }
        0 | 1 => {
            if let Some(node) = spec.nth(&mut at) {
                node.layout = random_layout(random);
            }
        }
        13 => {
            if let Some(node) = spec.nth(&mut at) {
                node.layout.inset = random_inset(random);
            }
        }
        8 | 9 => {
            if let Some(node) = spec.nth(&mut at) {
                node.look = random_look(random);
            }
        }
        10 => {
            if let Some(node) = spec.nth(&mut at) {
                *next_key += 1;
                node.key = format!("n{next_key}");
            }
        }
        2 | 3 => {
            if let Some(node) = spec.nth(&mut at).filter(|node| node.text.is_some()) {
                node.text = Some(random_text(random));
            }
        }
        4 => {
            if let Some(node) = spec.nth(&mut at) {
                node.typography = random_typography(random);
                node.direction = random_direction(random);
            }
        }
        5 => {
            if let Some(node) = spec
                .nth(&mut at)
                .filter(|node| node.text.is_none() || random.below(4) == 0)
            {
                let child = random_tree(random, next_key, 1);
                let position = random.below(node.children.len() + 1);
                node.children.insert(position, child);
            }
        }
        6 => {
            if total > 1 {
                let mut n = 1 + random.below(total - 1);
                if let Some((parent, position)) = spec.parent_of(&mut n) {
                    parent.children.remove(position);
                }
            }
        }
        _ => {
            if let Some(node) = spec.nth(&mut at).filter(|node| node.children.len() > 1) {
                let (a, b) = (random.below(node.children.len()), random.below(node.children.len()));
                node.children.swap(a, b);
            }
        }
    }
}

/// Offsets for some of the tree's nodes, some of them beyond what any node can scroll, and for a key not in it.
pub(crate) fn random_scroll(spec: &Spec, random: &mut Random) -> BTreeMap<NodeKey, (f64, f64)> {
    let mut keys = Vec::new();
    spec.keys(&mut keys);
    let mut scroll = BTreeMap::new();
    for _ in 0..random.below(4) {
        if let Some(key) = keys.get(random.below(keys.len())) {
            let offset = (random.below(60) as f64 * 1.5, random.below(400) as f64 * 0.75);
            scroll.insert(NodeKey::new(key.as_str()), offset);
        }
    }
    if random.below(4) == 0 {
        scroll.insert(NodeKey::new("gone"), (5.0, 5.0));
    }
    scroll
}
