use std::{
    collections::{BTreeMap, HashMap, HashSet},
    num::NonZeroU16,
};

use serde::{Deserialize, Serialize};
use zelazo_app::{UiStore, ViewBuild};
use zelazo_behavior::is_focusable;
use zelazo_ir::{
    Code, Cursor, Diagnostics, EventKind, InputMode, Interaction, Layer, Node, NodeKey, NodeMark, NodePath, Primitive,
    Role, State, TextContent,
};
use zelazo_layout::{Layout, Rect};
use zelazo_scene::{Damage, DisplayList, Op, Part, SceneDiff, SceneStats, TextStyle};

use crate::{
    cause::FrameCauses,
    video_stats::{VideoDevice, VideoStreamStats},
    window_stats::WindowStats,
};

pub const TREE_FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScrollInfo {
    pub offset_x: f64,
    pub offset_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

/// Everything known about one node in one flat entry, so a reader never has to walk a hierarchy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeNode {
    pub key: NodeKey,
    /// Keys from the window root down to the node, joined by `/`; a prefix of it selects a whole subtree.
    pub path: String,
    /// Child index taken at each step from the root; with `key` it addresses the node from the control protocol.
    pub idx: Vec<u32>,
    pub parent: Option<usize>,
    pub role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What the tooltip of the node says, or what else a screen reader tells about it after its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The text of a text node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The points of a polyline in window coordinates, like `rect`: what a chart drew, readable without the pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<Vec<[f32; 2]>>,
    pub state: State,
    /// The kind of text a field takes; `password` marks a secret, whose value a screen reader is not given.
    #[serde(default, skip_serializing_if = "is_plain_text")]
    pub input_mode: InputMode,
    /// How long a press here has to last to be a hold, when it is not the usual time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_ms: Option<NonZeroU16>,
    /// Alt and this letter press the node or give it the focus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_key: Option<char>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listens: Vec<EventKind>,
    pub rect: Rect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<Rect>,
    pub layer: Layer,
    /// The pointer shape the node asks for; without one it has its parent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<Cursor>,
    /// Not hidden; whether it is scrolled or pushed out of sight is `on_screen`.
    pub visible: bool,
    /// False when the boxes it scrolls in or the window cut the node away whole, hidden or not (a user sees a node
    /// that is `visible` and `on_screen`: AT-SPI's SHOWING); only written when false.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub on_screen: bool,
    pub opaque: bool,
    pub z: usize,
    pub interactive: bool,
    pub focusable: bool,
    /// The node or one above it is marked destructive (`Element::destructive`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub destructive: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hovered: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pressed: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub focused: bool,
    /// The opaque node painted over this one, if any: the answer to "what hides this?".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covered_by: Option<NodeKey>,
    /// Whether any drawing of this node changed since the previous frame.
    pub repainted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll: Option<ScrollInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typography: Option<String>,
    /// Only in a dump made with the colors of the frame (`Harness::tree_painted`, `tree` with `paint`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paint: Option<Paint>,
    /// Codes of the diagnostics reported at this node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<String>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_false(value: &bool) -> bool {
    !*value
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_true(value: &bool) -> bool {
    *value
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "the signature serde calls")]
fn is_plain_text(mode: &InputMode) -> bool {
    *mode == InputMode::Text
}

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
    /// The frame in physical pixels.
    pub width: u32,
    pub height: u32,
    /// Physical pixels per unit of layout; rects in the tree are in units of layout.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f32,
}

impl WindowInfo {
    /// The window in units of layout.
    pub fn area(self) -> Rect {
        let scale = self.scale.max(f32::MIN_POSITIVE);
        Rect::new(0.0, 0.0, self.width as f32 / scale, self.height as f32 / scale)
    }
}

fn one() -> f32 {
    1.0
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "the signature serde calls")]
fn is_one(value: &f32) -> bool {
    value.to_bits() == 1.0_f32.to_bits()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeDump {
    pub format: u32,
    pub window: WindowInfo,
    pub theme: String,
    /// The language of its texts, when the application says it (`App::language`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub interaction: Interaction,
    pub nodes: Vec<TreeNode>,
    pub diagnostics: Diagnostics,
}

pub struct TreeInput<'a> {
    pub root: &'a Node,
    pub layout: &'a Layout,
    pub ui: &'a UiStore,
    pub text_styles: &'a [TextStyle],
    pub diff: Option<&'a SceneDiff>,
    pub list: &'a DisplayList,
    pub diagnostics: &'a Diagnostics,
    pub window: WindowInfo,
    pub theme: &'a str,
    pub language: Option<String>,
}

/// The colors a node was drawn with in one frame, after the theme, its state and a running transition: `#rrggbb`,
/// or `#rrggbbaa` when not opaque. What a color token cannot say: the value half way through an animation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<String>,
    /// The color of its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink: Option<String>,
}

/// What a node can be used by from the keyboard once it has the focus: a press by Enter or Space, typing, its own
/// keys, the menu key.
const KEYBOARD_EVENTS: [EventKind; 8] = [
    EventKind::Press,
    EventKind::DoublePress,
    EventKind::ContextMenu,
    EventKind::Hold,
    EventKind::Change,
    EventKind::Submit,
    EventKind::Key,
    EventKind::Text,
];

impl TreeDump {
    /// The node with this key; keys inside a scope have its name before them.
    pub fn node(&self, key: &str) -> Option<&TreeNode> {
        self.nodes.iter().find(|node| node.key.as_str() == key)
    }

    /// Nodes Tab stops at that hear nothing a keyboard sends (only the pointer, a drag): the focus lands there and
    /// no key does anything. A node that listens to no input at all is a part of the control around it (a thumb of a
    /// range slider), whose keys go up to its parent, and one with a caret has the keys of its role.
    pub fn deaf_tab_stops(&self) -> Vec<&TreeNode> {
        let hears = |node: &TreeNode| node.listens.iter().any(|kind| KEYBOARD_EVENTS.contains(kind));
        let parent_hears = |node: &TreeNode| {
            node.parent
                .and_then(|parent| self.nodes.get(parent))
                .is_some_and(|parent| parent.listens.contains(&EventKind::Key))
        };
        self.nodes
            .iter()
            .filter(|node| node.focusable && !hears(node) && !node.role.holds_caret())
            .filter(|node| node.interactive || !parent_hears(node))
            .collect()
    }

    /// The dump with what every node was drawn with in `list`.
    #[must_use]
    pub fn painted(mut self, list: &DisplayList) -> Self {
        let mut paints: HashMap<&NodeKey, Paint> = HashMap::new();
        for command in &list.commands {
            let (slot, color): (fn(&mut Paint) -> &mut Option<String>, _) = match (&command.op, command.part) {
                (Op::Fill { color, .. }, Part::Fill) => (|paint| &mut paint.fill, color),
                (Op::Stroke { color, .. }, Part::Border) => (|paint| &mut paint.border, color),
                (Op::Text { color, .. }, Part::Content) => (|paint| &mut paint.ink, color),
                _ => continue,
            };
            slot(paints.entry(&command.key).or_default()).get_or_insert_with(|| color.to_string());
        }
        for node in &mut self.nodes {
            node.paint = Some(paints.remove(&node.key).unwrap_or_default());
        }
        self
    }

    /// The dump as `Harness::tree` gives it.
    #[must_use]
    pub fn unpainted(mut self) -> Self {
        for node in &mut self.nodes {
            node.paint = None;
        }
        self
    }
}

pub fn build_tree(input: &TreeInput<'_>) -> TreeDump {
    let window = input.window.area();
    let mut sources: Vec<&Node> = Vec::with_capacity(input.layout.nodes().len());
    input.root.visit_indexed(|node, _| sources.push(node));
    let interaction = input.ui.interaction();
    let changed: HashSet<&NodeKey> = input
        .diff
        .map_or_default(|diff| diff.changes.iter().map(|change| &change.key).collect());
    let drawn: HashSet<&NodeKey> = input.list.commands.iter().map(|command| &command.key).collect();
    let covers = input.layout.covers();
    let mut reported: HashMap<&[u32], Vec<(&NodePath, Code)>> = HashMap::new();
    for found in input.diagnostics {
        if let Some(path) = found.node.as_deref() {
            reported.entry(path.idx()).or_default().push((path, found.code));
        }
    }
    let mut nodes: Vec<TreeNode> = sources
        .iter()
        .zip(input.layout.nodes())
        .enumerate()
        .map(|(index, (source, placed))| {
            let repainted = match input.diff {
                Some(_) => changed.contains(&placed.key),
                None => drawn.contains(&placed.key),
            };
            let style = input.text_styles.get(index);
            TreeNode {
                key: placed.key.clone(),
                path: placed.path.to_string(),
                idx: placed.path.idx().to_vec(),
                parent: placed.parent,
                role: source.role,
                name: source.name.as_ref().map(text_of),
                description: source.description.as_deref().map(text_of),
                text: match &source.kind {
                    Primitive::Text(content) => Some(text_of(content)),
                    _ => None,
                },
                points: match &source.kind {
                    Primitive::Polyline(line) => {
                        Some(line.placed([placed.rect.x, placed.rect.y], [placed.rect.width, placed.rect.height]))
                    }
                    _ => None,
                },
                state: source.state.clone(),
                input_mode: source.input_mode,
                hold_ms: source.hold_ms,
                access_key: source.access_key,
                listens: source.listens.iter().collect(),
                rect: placed.rect,
                clip: placed.clip.map(|clip| clip.told_within(window)),
                layer: placed.layer,
                cursor: source.cursor,
                visible: placed.visible,
                on_screen: on_screen(placed.rect, placed.clip, window),
                opaque: placed.opaque,
                z: placed.z,
                interactive: source.listens.interactive(),
                focusable: is_focusable(source),
                destructive: source.marks.contains(NodeMark::Destructive),
                hovered: interaction.hover.as_ref() == Some(&placed.key),
                pressed: interaction.pressed.as_ref() == Some(&placed.key),
                focused: interaction.focus.as_ref() == Some(&placed.key),
                covered_by: covers.over(placed).map(|cover| cover.key.clone()),
                repainted,
                scroll: scroll_info(input.ui, placed),
                foreground: style.and_then(|s| s.foreground.as_ref()).map(|t| t.as_str().to_owned()),
                typography: style.and_then(|s| s.typography.as_ref()).map(|t| t.as_str().to_owned()),
                paint: None,
                diagnostics: reported
                    .get(placed.path.idx())
                    .into_iter()
                    .flatten()
                    .filter(|(path, _)| **path == *placed.path)
                    .map(|(_, code)| code.as_str().to_owned())
                    .collect(),
            }
        })
        .collect();
    let mut marked: Vec<bool> = Vec::with_capacity(nodes.len());
    for node in &mut nodes {
        node.destructive |= node
            .parent
            .and_then(|parent| marked.get(parent).copied())
            .unwrap_or(false);
        marked.push(node.destructive);
    }
    TreeDump {
        format: TREE_FORMAT,
        window: input.window,
        theme: input.theme.to_owned(),
        language: input.language.clone(),
        interaction,
        nodes,
        diagnostics: input.diagnostics.clone(),
    }
}

/// Whether any of `rect` lies in `clip` and the window; an empty box (a spacer, an empty text) by its corner.
fn on_screen(rect: Rect, clip: Option<Rect>, window: Rect) -> bool {
    let Some(area) = clip.map_or(Some(window), |clip| clip.intersect(window)) else {
        return false;
    };
    if rect.is_empty() {
        return rect.x >= area.x && rect.x < area.right() && rect.y >= area.y && rect.y < area.bottom();
    }
    rect.intersect(area).is_some()
}

fn text_of(content: &TextContent) -> String {
    match content {
        TextContent::Literal(text) | TextContent::Message(text) => text.clone(),
        _ => String::new(),
    }
}

fn scroll_info(ui: &UiStore, placed: &zelazo_layout::NodeLayout) -> Option<ScrollInfo> {
    let range = placed.scroll_range();
    let scrollable = range.width > 0.0 || range.height > 0.0 || ui.scroll.contains_key(&placed.key);
    scrollable.then(|| {
        let offset = ui.scroll.get(&placed.key).copied().unwrap_or_default();
        ScrollInfo {
            offset_x: offset.x,
            offset_y: offset.y,
            max_x: range.width,
            max_y: range.height,
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DamageKind {
    Initial,
    None,
    Regions,
    Full,
}

/// Numbers of one frame for `stats.json`: what was drawn, how much of the window was repainted, what was reported.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameStats {
    pub format: u32,
    pub nodes: usize,
    pub scene: SceneStats,
    /// Commands the repaint of the damaged area drew and skipped; a full render for the first frame or full damage.
    pub drawn: usize,
    pub skipped: usize,
    pub glyphs: usize,
    pub damage: DamageKind,
    pub damage_regions: usize,
    pub damage_area_percent: f64,
    pub errors: usize,
    pub warnings: usize,
    /// Only when the harness drives a window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowStats>,
    #[serde(default)]
    pub kept: Kept,
    /// Why the frame was drawn.
    #[serde(default)]
    pub causes: FrameCauses,
    /// How often the view of the window was built since the frame before, and what for; empty for a frame of the same
    /// view (a caret, a transition, a scroll the view does not read).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<ViewBuild>,
    /// Every video stream the harness was given, by source.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub videos: BTreeMap<String, VideoStreamStats>,
    /// What draws the video, once a window has told the streams.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_device: Option<VideoDevice>,
}

/// What the frame took over from the frame before it instead of working it out again: how to see that a view
/// which changes little costs little.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// Nodes whose own content is not what it was a frame before; every node for a first frame.
    pub changed_nodes: usize,
    /// Nodes whose box the layout worked out again: none for a text that changed and takes the room it took.
    #[serde(default)]
    pub solved_nodes: usize,
    /// Nodes the layout placed again.
    pub placed_nodes: usize,
    /// Commands of the display list that are the very commands of the last frame's list.
    pub kept_commands: usize,
    /// The display list was written into the list of an earlier frame, not made anew (`SceneMemory::recycle`).
    #[serde(default)]
    pub recycled_list: bool,
}

pub fn damage_kind(diff: Option<&SceneDiff>) -> (DamageKind, Vec<Rect>) {
    match diff.map(|d| &d.damage) {
        None => (DamageKind::Initial, Vec::new()),
        Some(Damage::None) => (DamageKind::None, Vec::new()),
        Some(Damage::Full) => (DamageKind::Full, Vec::new()),
        Some(Damage::Regions(regions)) => (DamageKind::Regions, regions.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_is_on_screen_when_some_of_it_lies_in_its_clip_and_the_window() {
        let window = Rect::new(0.0, 0.0, 100.0, 100.0);
        let clip = Some(Rect::new(0.0, 0.0, 100.0, 40.0));
        assert!(on_screen(Rect::new(10.0, 30.0, 20.0, 20.0), clip, window));
        assert!(
            !on_screen(Rect::new(10.0, 40.0, 20.0, 20.0), clip, window),
            "scrolled out of its box"
        );
        assert!(
            !on_screen(Rect::new(10.0, 120.0, 20.0, 20.0), None, window),
            "below the window"
        );
        assert!(
            on_screen(Rect::new(10.0, 10.0, 0.0, 0.0), clip, window),
            "an empty spacer inside"
        );
        assert!(!on_screen(Rect::new(10.0, 50.0, 0.0, 0.0), clip, window));
    }

    #[test]
    fn damage_kinds_map_from_the_diff() {
        assert_eq!(damage_kind(None).0, DamageKind::Initial);
        let none = SceneDiff {
            damage: Damage::None,
            changes: Vec::new(),
            scroll: None,
        };
        assert_eq!(damage_kind(Some(&none)).0, DamageKind::None);
        let full = SceneDiff {
            damage: Damage::Full,
            changes: Vec::new(),
            scroll: None,
        };
        assert_eq!(damage_kind(Some(&full)).0, DamageKind::Full);
        let region = Rect::new(1.0, 2.0, 3.0, 4.0);
        let some = SceneDiff {
            damage: Damage::Regions(vec![region]),
            changes: Vec::new(),
            scroll: None,
        };
        assert_eq!(damage_kind(Some(&some)), (DamageKind::Regions, vec![region]));
    }
}
