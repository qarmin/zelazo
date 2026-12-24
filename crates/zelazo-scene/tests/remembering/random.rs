use std::collections::BTreeMap;

use zelazo_ir::{
    Dimension, Display, Edges, EventKind, FlexDirection, Interaction, Layer, LayoutStyle, Node, NodeKey, Overflow,
    Role, Shown, Size, State, Style, TextDecoration,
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

    pub(crate) fn one_in(&mut self, bound: usize) -> bool {
        self.below(bound) == 0
    }

    pub(crate) fn pick<T: Copy>(&mut self, options: &[T]) -> Option<T> {
        options.get(self.below(options.len())).copied()
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Container,
    Text,
    Image,
    Line,
    Shade,
}

#[derive(Clone)]
pub(crate) struct Spec {
    key: String,
    kind: Kind,
    text: String,
    width: Option<f32>,
    height: Option<f32>,
    padding: f32,
    scrolls: bool,
    hidden: bool,
    /// A border three pixels wide and only the left corners round.
    joined: bool,
    popup: bool,
    fill: Option<&'static str>,
    foreground: Option<&'static str>,
    border: Option<&'static str>,
    radius: Option<&'static str>,
    typography: Option<&'static str>,
    elevation: Option<&'static str>,
    motion: Option<&'static str>,
    opacity: Option<u8>,
    /// Bytes of the text in another color, and how far below its box the text is drawn.
    span: Option<(usize, usize, &'static str)>,
    shift: Option<f32>,
    /// How far below its place it appears.
    enter: Option<f32>,
    pixelated: bool,
    /// What lies under it shows blurred.
    frosted: bool,
    /// A text line drawn whole past its box.
    visible: bool,
    decoration: TextDecoration,
    button: bool,
    disabled: bool,
    /// Shows the state of the button above it.
    part: bool,
    shown: Option<Shown>,
    children: Vec<Self>,
}

impl Spec {
    pub(crate) fn node(&self) -> Node {
        let mut node = match self.kind {
            Kind::Container => Node::container(self.key.as_str()).with_children(self.children.iter().map(Self::node)),
            Kind::Text => Node::text(self.key.as_str(), self.text.as_str()),
            Kind::Image => Node::image(self.key.as_str(), self.text.as_str()),
            Kind::Line => Node::polyline(
                self.key.as_str(),
                vec![[0.0, 0.0], [self.padding * 3.0, 9.0], [30.0, self.text.len() as f32]],
                2.0,
            ),
            Kind::Shade => Node::gradient(self.key.as_str(), "color.accent", "color.surface", self.disabled),
        };
        let overflow = if self.scrolls {
            Overflow::Scroll
        } else {
            Overflow::Visible
        };
        node.layout = LayoutStyle {
            size: Size {
                width: self.width.map_or(Dimension::Auto, Dimension::Px),
                height: self.height.map_or(Dimension::Auto, Dimension::Px),
            },
            padding: Edges::all(self.padding),
            direction: FlexDirection::Column,
            overflow_x: overflow,
            overflow_y: overflow,
            shrink: 0.0,
            display: if self.hidden {
                Display::Hidden
            } else {
                Display::default()
            },
            ..LayoutStyle::default()
        };
        node.style = Style {
            fill: self.fill.map(Into::into),
            foreground: self.foreground.map(Into::into),
            border: self.border.map(Into::into),
            radius: self.radius.map(Into::into),
            typography: self.typography.map(Into::into),
            ..Style::default()
        };
        node.style.effects.elevation = self.elevation.map(Into::into);
        node.style.effects.motion = self.motion.map(Into::into);
        node.style.effects.opacity = self.opacity;
        if let Some((start, end, color)) = self.span {
            node.style = node.style.text_color(start..end, color);
        }
        if let Some(shift) = self.shift {
            node.style = node.style.text_shift(shift);
        }
        if let Some(enter) = self.enter {
            node.style = node.style.enter_from(0.0, enter);
        }
        if self.pixelated {
            node.style = node.style.pixelated();
        }
        if self.frosted {
            node.style = node.style.backdrop_blur(3.0);
        }
        if self.visible {
            node.style = node.style.text_overflow(zelazo_ir::TextOverflow::Visible);
        }
        node.style = node.style.text_decoration(TextDecoration::NONE);
        if self.joined {
            node.style = node.style.border_width(3.0).corners(zelazo_ir::Corners::LEFT);
        }
        if self.part {
            node.style = node.style.part();
        }
        if let Some(shown) = self.shown {
            node.style = node.style.shown_as(shown);
        }
        if self.popup {
            node.layer = Layer::Popup;
        }
        if self.button {
            node.role = Role::Button;
            node.listens.insert(EventKind::Press);
        }
        node.state = State {
            disabled: self.disabled,
            ..State::default()
        };
        node
    }

    pub(crate) fn count(&self) -> usize {
        1 + self.children.iter().map(Self::count).sum::<usize>()
    }

    pub(crate) fn nth(&mut self, n: &mut usize) -> Option<&mut Self> {
        if *n == 0 {
            return Some(self);
        }
        *n -= 1;
        self.children.iter_mut().find_map(|child| child.nth(n))
    }

    pub(crate) fn keys(&self, into: &mut Vec<String>) {
        into.push(self.key.clone());
        for child in &self.children {
            child.keys(into);
        }
    }
}

pub(crate) fn look(spec: &mut Spec, random: &mut Random) {
    // A token the theme does not have now and then: the node reports it in every frame.
    spec.fill = random
        .pick(&[
            None,
            None,
            Some("color.surface"),
            Some("color.accent"),
            Some("color.nope"),
        ])
        .flatten();
    spec.foreground = random
        .pick(&[None, None, None, Some("color.on_surface"), Some("color.accent")])
        .flatten();
    spec.border = random.pick(&[None, None, Some("color.border")]).flatten();
    spec.radius = random.pick(&[None, Some("radius.sm"), Some("radius.md")]).flatten();
    spec.typography = random
        .pick(&[None, None, Some("type.body"), Some("type.title"), Some("type.nope")])
        .flatten();
    spec.elevation = random.pick(&[None, None, None, Some("elevation.low")]).flatten();
    spec.motion = random
        .pick(&[None, None, None, Some("motion.quick"), Some("motion.none")])
        .flatten();
    spec.opacity = random.pick(&[None, None, None, Some(100), Some(40)]).flatten();
    spec.span = random
        .pick(&[None, None, Some((0, 3, "color.accent")), Some((2, 9, "color.danger"))])
        .flatten();
    spec.shift = random.pick(&[None, None, Some(1.0), Some(-2.0)]).flatten();
    spec.enter = random.pick(&[None, None, None, Some(20.0)]).flatten();
    spec.pixelated = random.one_in(3);
    spec.frosted = random.one_in(4);
    spec.visible = random.one_in(3);
    spec.decoration = random
        .pick(&[
            TextDecoration::NONE,
            TextDecoration::NONE,
            TextDecoration::UNDERLINE,
            TextDecoration::LINE_THROUGH,
        ])
        .unwrap_or_default();
    spec.disabled = random.one_in(5);
    spec.part = random.one_in(3);
    spec.shown = random
        .pick(&[
            None,
            None,
            None,
            None,
            Some(Shown::Hovered),
            Some(Shown::Pressed),
            Some(Shown::Focused),
        ])
        .flatten();
}

pub(crate) fn place(spec: &mut Spec, random: &mut Random) {
    spec.width = (!random.one_in(3)).then(|| 20.0 + random.below(160) as f32);
    spec.height = (!random.one_in(3)).then(|| 10.0 + random.below(90) as f32);
    spec.padding = random.below(6) as f32;
    spec.scrolls = random.one_in(4);
    spec.hidden = random.one_in(12);
    spec.popup = random.one_in(12);
}

pub(crate) fn random_text(random: &mut Random) -> String {
    let words = ["scene", "kept", "from", "the", "last", "frame", "a"];
    (0..=random.below(5))
        .filter_map(|_| random.pick(&words))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn random_tree(random: &mut Random, next_key: &mut usize, depth: usize) -> Spec {
    *next_key += 1;
    let container = depth > 0 && !random.one_in(3);
    let kind = if container {
        Kind::Container
    } else {
        random
            .pick(&[Kind::Text, Kind::Text, Kind::Text, Kind::Image, Kind::Line, Kind::Shade])
            .unwrap_or(Kind::Text)
    };
    let mut spec = Spec {
        key: format!("n{next_key}"),
        kind,
        text: random_text(random),
        width: None,
        height: None,
        padding: 0.0,
        scrolls: false,
        hidden: false,
        joined: false,
        popup: false,
        fill: None,
        foreground: None,
        border: None,
        radius: None,
        typography: None,
        elevation: None,
        motion: None,
        opacity: None,
        span: None,
        shift: None,
        enter: None,
        pixelated: false,
        frosted: false,
        visible: false,
        decoration: TextDecoration::NONE,
        button: random.one_in(3),
        disabled: false,
        part: false,
        shown: None,
        children: Vec::new(),
    };
    look(&mut spec, random);
    place(&mut spec, random);
    if container {
        spec.children = (0..=random.below(4))
            .map(|_| random_tree(random, next_key, depth - 1))
            .collect();
    }
    spec
}

/// One field of a node: a memory that forgets to look at it keeps a stale command.
pub(crate) fn tweak(node: &mut Spec, random: &mut Random) {
    let toggled = |now: Option<&'static str>, token: &'static str| if now.is_some() { None } else { Some(token) };
    match random.below(20) {
        0 => node.fill = toggled(node.fill, "color.accent"),
        1 => node.foreground = toggled(node.foreground, "color.accent"),
        2 => node.border = toggled(node.border, "color.border"),
        3 => node.radius = toggled(node.radius, "radius.md"),
        4 => node.typography = toggled(node.typography, "type.title"),
        5 => node.elevation = toggled(node.elevation, "elevation.low"),
        6 => node.motion = toggled(node.motion, "motion.quick"),
        7 => node.opacity = if node.opacity.is_some() { None } else { Some(40) },
        8 => node.disabled = !node.disabled,
        9 => node.button = !node.button,
        10 => node.padding = if node.padding == 0.0 { 4.0 } else { 0.0 },
        11 => node.scrolls = !node.scrolls,
        12 => node.hidden = !node.hidden,
        13 => node.joined = !node.joined,
        14 => {
            node.decoration = if node.decoration.is_none() {
                TextDecoration::UNDERLINE
            } else {
                TextDecoration::NONE
            };
        }
        15 => node.enter = if node.enter.is_some() { None } else { Some(20.0) },
        16 => node.pixelated = !node.pixelated,
        17 => node.visible = !node.visible,
        18 => node.frosted = !node.frosted,
        _ => node.popup = !node.popup,
    }
}

/// One change of the kind a view makes between two frames.
pub(crate) fn mutate(spec: &mut Spec, random: &mut Random, next_key: &mut usize) {
    let mut keys = Vec::new();
    spec.keys(&mut keys);
    let mut at = random.below(spec.count());
    let Some(node) = spec.nth(&mut at) else {
        return;
    };
    match random.below(21) {
        0 => look(node, random),
        // A window of rows moved on: some children go at one end, as many or other counts come at the other.
        19 | 20 if matches!(node.kind, Kind::Container) && node.children.len() > 1 => {
            let gone = 1 + random.below(node.children.len() - 1);
            let come = random.below(gone + 2);
            let new = (0..come).map(|_| random_tree(random, next_key, 1)).collect::<Vec<_>>();
            if random.one_in(2) {
                node.children.drain(..gone);
                node.children.extend(new);
            } else {
                node.children.truncate(node.children.len() - gone);
                node.children.splice(0..0, new);
            }
        }
        1 => place(node, random),
        9..=14 => tweak(node, random),
        // A child takes its next sibling in, or lets its last child out to come after it: the same nodes in the
        // same order under other parents, which inherit other colors.
        16 | 17 => {
            let position = random.below(node.children.len().max(1));
            if position + 1 < node.children.len()
                && matches!(
                    node.children.get(position).map(|child| child.kind),
                    Some(Kind::Container)
                )
            {
                let sibling = node.children.remove(position + 1);
                if let Some(child) = node.children.get_mut(position) {
                    child.children.push(sibling);
                }
            }
        }
        18 => {
            let position = random.below(node.children.len().max(1));
            if let Some(grandchild) = node.children.get_mut(position).and_then(|child| child.children.pop()) {
                node.children.insert(position + 1, grandchild);
            }
        }
        // A key another node has: an error the scene still has to paint the way it would from scratch.
        15 if random.one_in(4) => {
            node.key = random
                .pick(&keys.iter().collect::<Vec<_>>())
                .cloned()
                .unwrap_or_default();
        }
        2..=5 | 15 => node.text = random_text(random),
        6 => {
            *next_key += 1;
            node.key = format!("n{next_key}");
        }
        7 if matches!(node.kind, Kind::Container) => {
            let child = random_tree(random, next_key, 1);
            let position = random.below(node.children.len() + 1);
            node.children.insert(position, child);
        }
        _ if node.children.len() > 1 => {
            let gone = random.below(node.children.len());
            node.children.remove(gone);
        }
        _ => {}
    }
}

/// Mostly the nodes that listen, since only those look different under the pointer.
pub(crate) fn random_interaction(spec: &Spec, keys: &[String], random: &mut Random) -> Interaction {
    pub(crate) fn buttons(spec: &Spec, into: &mut Vec<String>) {
        if spec.button {
            into.push(spec.key.clone());
        }
        for child in &spec.children {
            buttons(child, into);
        }
    }
    let mut listening = Vec::new();
    buttons(spec, &mut listening);
    let keys = if listening.is_empty() || random.one_in(4) {
        keys
    } else {
        &listening
    };
    let key = |random: &mut Random| {
        (!random.one_in(3))
            .then(|| keys.get(random.below(keys.len())))
            .flatten()
            .map(|key| NodeKey::new(key.as_str()))
    };
    Interaction {
        hover: key(random),
        scroller: key(random),
        pressed: key(random),
        focus: key(random),
        focus_visible: random.one_in(2),
    }
}

pub(crate) fn random_scroll(keys: &[String], random: &mut Random) -> BTreeMap<NodeKey, (f64, f64)> {
    (0..random.below(4))
        .filter_map(|_| {
            let key = keys.get(random.below(keys.len()))?;
            let offset = (random.below(40) as f64, random.below(120) as f64);
            Some((NodeKey::new(key.as_str()), offset))
        })
        .collect()
}
