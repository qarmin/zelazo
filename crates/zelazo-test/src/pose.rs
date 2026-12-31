use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fmt,
    sync::Arc,
};

use serde::{Deserialize, Serialize};
use zelazo_app::{ScrollOffset, TextCursor};
use zelazo_behavior::is_focusable;
use zelazo_ir::{Diagnostic, DiagnosticGroup, Layer, NodeKey};
use zelazo_layout::Rect;
use zelazo_raster_cpu::Frame;
use zelazo_scene::{Command, DisplayList, FOCUS_RING_WIDTH, Op, Part};

use crate::{HarnessError, TreeDump, cause::Reason, harness::HarnessCore, selector::Selector};

/// An interaction state a node is put in to see how it looks there, through the same input a user gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pose {
    /// The pointer rests on the node's middle.
    Hovered,
    /// The pointer button is held down on the node's middle: what a finger on a touch screen shows.
    Pressed,
    /// Keyboard focus with the ring, as Tab gives it.
    Focused,
}

impl Pose {
    pub const ALL: [Self; 3] = [Self::Hovered, Self::Pressed, Self::Focused];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hovered => "hovered",
            Self::Pressed => "pressed",
            Self::Focused => "focused",
        }
    }
}

/// What is wrong with how a node looks in a pose.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PoseFault {
    /// Diagnostics the frame in the pose has and the frame before it did not.
    Diagnostics { diagnostics: Vec<Diagnostic> },
    /// Something of the node or inside it that the pose changed paints outside the node's rectangle and the room
    /// of a focus ring around it (a shadow and another layer may).
    PaintsOutside {
        by: NodeKey,
        part: Part,
        painted: Rect,
        allowed: Rect,
    },
    /// A press of the pointer shows the focus ring, which only keyboard focus does.
    RingAfterPointer,
    /// A disabled node changed its look under the pointer.
    DisabledReacts,
    /// Nothing on the screen says that the node has the keyboard focus: its ring is hidden or cut off whole, and
    /// nothing else changed.
    UnseenFocus,
    /// A box that clips, or the window, cuts the focus ring off on these sides, and nothing else tells of the focus.
    CutRing { sides: Vec<Side> },
}

/// A side of a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

impl fmt::Display for PoseFault {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Diagnostics { diagnostics } => {
                write!(out, "new diagnostics")?;
                for group in DiagnosticGroup::of(diagnostics) {
                    write!(out, "; {group}")?;
                }
                Ok(())
            }
            Self::PaintsOutside {
                by,
                part,
                painted,
                allowed,
            } => write!(
                out,
                "the {part:?} of {by} is painted at {:.0},{:.0} {:.0}x{:.0}, outside of the node with room for its ring \
                 ({:.0},{:.0} {:.0}x{:.0}); keep what the pose changes inside the node",
                painted.x,
                painted.y,
                painted.width,
                painted.height,
                allowed.x,
                allowed.y,
                allowed.width,
                allowed.height
            ),
            Self::RingAfterPointer => write!(
                out,
                "a press of the pointer shows the focus ring, which is for the keyboard; focus the node by the press itself"
            ),
            Self::DisabledReacts => write!(
                out,
                "it is disabled and changes its look under the pointer; read `is_hovered` and `is_pressed` only while it is enabled"
            ),
            Self::UnseenFocus => write!(
                out,
                "nothing on the screen shows that the keyboard is at it; leave its focus ring on, or change its look while it is focused"
            ),
            Self::CutRing { sides } => {
                let sides: Vec<String> = sides.iter().map(|side| format!("{side:?}").to_lowercase()).collect();
                write!(
                    out,
                    "its focus ring is cut off at the {}; let the focus scroll the whole node into sight, or give the box that clips it room for the ring",
                    sides.join(", ")
                )
            }
        }
    }
}

/// One node in one pose: what changed on the screen, in sentences, and what is wrong with it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PoseLook {
    pub key: NodeKey,
    pub pose: Pose,
    /// What changed in the node's parent and inside it (the line under a field, the field itself), from `tree` with
    /// `paint`, against the frame before the pose.
    pub lines: Vec<String>,
    /// The focus ring shows on the node in the pose.
    pub ring: bool,
    pub faults: Vec<PoseFault>,
}

/// What a pose changes in the UI state and is given back afterwards.
struct Undo {
    focus: Option<NodeKey>,
    focus_visible: bool,
    carets: BTreeMap<NodeKey, TextCursor>,
    scroll: BTreeMap<NodeKey, ScrollOffset>,
}

/// The frame before a pose, which the one after it is compared with; without the focus when the pose is about it.
struct Before {
    tree: TreeDump,
    list: Arc<DisplayList>,
    problems: Vec<Diagnostic>,
}

impl HarnessCore {
    /// The poses a node takes: an enabled interactive node is hovered and pressed, and focused when it takes focus;
    /// a disabled one is hovered and pressed to see that it does not react. Empty for a node nothing can reach.
    pub fn poses_of(&self, key: &NodeKey) -> Vec<Pose> {
        let Some(node) = self.runtime.node().find(key) else {
            return Vec::new();
        };
        if !node.listens.interactive() && !node.state.disabled {
            return Vec::new();
        }
        if node.state.disabled {
            return vec![Pose::Hovered, Pose::Pressed];
        }
        let mut poses = vec![Pose::Hovered, Pose::Pressed];
        if is_focusable(node) {
            poses.push(Pose::Focused);
        }
        poses
    }

    /// Puts the node in `pose` with the input a user gives: the pointer moved to its middle, the button put down
    /// there (a text field takes the caret and the focus, a node with `on_pointer_down` hears it), or the focus
    /// moved to it as Tab moves it. [`HarnessCore::look_at`] undoes it again.
    pub fn pose(&mut self, selector: impl Into<Selector>, pose: Pose) -> Result<(), HarnessError> {
        let key = self.resolve(selector)?;
        if pose == Pose::Focused {
            return self.focus(&key);
        }
        let middle = self.middle_of(&key)?;
        match pose {
            Pose::Hovered => self.hover(middle),
            // The button is down even when the node turns the press away (disabled, a press it does not want).
            _ => match self.press_down(middle) {
                Err(HarnessError::Dispatch(_)) => Ok(()),
                other => other,
            },
        }
    }

    /// Puts the node in `pose`, describes the frame against the one before, and takes the pose back: the pointer
    /// leaves (a press is cancelled, not clicked) and the focus returns to where it was. A node that hears
    /// `PointerDown` hears its `PointerUp` too, so the application sees a press that came to nothing.
    pub fn look_at(&mut self, selector: impl Into<Selector>, pose: Pose) -> Result<PoseLook, HarnessError> {
        let key = self.resolve(selector)?;
        self.look_with_picture(&key, pose, false).map(|(look, _)| look)
    }

    pub(crate) fn look_with_picture(
        &mut self,
        key: &NodeKey,
        pose: Pose,
        picture: bool,
    ) -> Result<(PoseLook, Option<Frame>), HarnessError> {
        let ui = self.runtime.ui();
        let undo = Undo {
            focus: ui.focus.clone(),
            focus_visible: ui.focus_visible,
            carets: ui.text.clone(),
            scroll: ui.scroll.clone(),
        };
        // A node that has the focus already would differ in nothing.
        if pose == Pose::Focused && undo.focus.as_ref() == Some(key) {
            self.runtime.blur();
            self.dirty.add(Reason::Settings);
        }
        let before = Before {
            tree: self.tree_painted()?,
            list: self.shared_display_list()?,
            problems: self.failures()?,
        };
        let looked = self.posed_look(key, pose, before, picture);
        self.undo_pose(undo)?;
        looked
    }

    fn posed_look(
        &mut self,
        key: &NodeKey,
        pose: Pose,
        before: Before,
        picture: bool,
    ) -> Result<(PoseLook, Option<Frame>), HarnessError> {
        let Before {
            tree: before_tree,
            list: before_list,
            problems: before_problems,
        } = before;
        let disabled = self.runtime.node().find(key).is_some_and(|node| node.state.disabled);
        self.pose(key, pose)?;
        let after_tree = self.tree_painted()?;
        let after_list = self.shared_display_list()?;
        let mut faults = Vec::new();
        // By shape: what scrolled along with the focus has the same faults elsewhere.
        let known: HashSet<_> = (before_problems.iter())
            .map(|problem| (problem.key(), problem.shape()))
            .collect();
        let new_problems: Vec<Diagnostic> = self
            .failures()?
            .into_iter()
            .filter(|problem| !known.contains(&(problem.key(), problem.shape())))
            .collect();
        if !new_problems.is_empty() {
            faults.push(PoseFault::Diagnostics {
                diagnostics: new_problems,
            });
        }
        let inside = self.subtree_keys(key);
        let unchanged: HashSet<(&NodeKey, Part, u64)> = before_list
            .commands
            .iter()
            .map(|command| (&command.key, command.part, command.hash))
            .collect();
        let changed: Vec<_> = after_list
            .commands
            .iter()
            .filter(|command| inside.contains(&command.key))
            .filter(|command| !unchanged.contains(&(&command.key, command.part, command.hash)))
            .collect();
        let gone = before_list
            .commands
            .iter()
            .filter(|command| inside.contains(&command.key))
            .count()
            != after_list
                .commands
                .iter()
                .filter(|command| inside.contains(&command.key))
                .count();
        if disabled && (!changed.is_empty() || gone) {
            faults.push(PoseFault::DisabledReacts);
        }
        let had_ring = before_list.commands.iter().any(|command| command.part == Part::Focus);
        let has_ring = after_list.commands.iter().any(|command| command.part == Part::Focus);
        let ring = after_list
            .commands
            .iter()
            .any(|command| command.part == Part::Focus && &command.key == key);
        if pose != Pose::Focused && has_ring && !had_ring {
            faults.push(PoseFault::RingAfterPointer);
        }
        if pose == Pose::Focused {
            let window = Rect::new(0.0, 0.0, self.width as f32, self.height as f32);
            faults.extend(unseen_focus(&before_list, &after_list, window));
        }
        let scale = self.scale;
        let ring_look = self.runtime.theme().focus_ring;
        let layout = self.layout()?;
        if let Some(placed) = layout.get(key) {
            let room = (ring_look.offset + ring_look.width.max(FOCUS_RING_WIDTH)) * scale;
            let allowed = Rect::new(
                placed.rect.x * scale - room,
                placed.rect.y * scale - room,
                placed.rect.width * scale + 2.0 * room,
                placed.rect.height * scale + 2.0 * room,
            );
            let layer = (placed.layer, placed.lift);
            for command in changed {
                let same_layer = layout
                    .get(&command.key)
                    .map_or((Layer::Base, 0), |node| (node.layer, node.lift))
                    == layer;
                let Some(painted) = command.bounds().filter(|_| same_layer && command.part != Part::Shadow) else {
                    continue;
                };
                // The reach of a text's ink is a damage estimate (at least two pixels a side), not what the pose paints.
                let painted = match &command.op {
                    Op::Text { rect, .. } => painted.intersect(*rect).unwrap_or(painted),
                    _ => painted,
                };
                if !contains(allowed, painted) {
                    faults.push(PoseFault::PaintsOutside {
                        by: command.key.clone(),
                        part: command.part,
                        painted,
                        allowed,
                    });
                }
            }
        }
        let around = self.subtree_keys(&self.parent_key(key).unwrap_or_else(|| key.clone()));
        let lines = before_tree
            .diff(&after_tree)
            .lines()
            .into_iter()
            .filter(|line| around.iter().any(|near| line.contains(&format!("({near})"))))
            .collect();
        let picture = if picture { Some(self.picture_of(key)?) } else { None };
        let look = PoseLook {
            key: key.clone(),
            pose,
            lines,
            ring,
            faults,
        };
        Ok((look, picture))
    }

    fn undo_pose(&mut self, undo: Undo) -> Result<(), HarnessError> {
        self.pointer_leave();
        let still_there = undo.focus.filter(|key| self.runtime.node().find(key).is_some());
        match still_there {
            Some(key) if undo.focus_visible => self.runtime.focus(&key)?,
            Some(key) => self.runtime.focus_by_pointer(&key)?,
            None => self.runtime.blur(),
        }
        let ui = self.runtime.ui_mut();
        ui.focus_visible = undo.focus_visible;
        ui.text = undo.carets;
        let posed = std::mem::replace(&mut ui.scroll, undo.scroll);
        let given_back = ui.scroll.clone();
        let keys: BTreeSet<&NodeKey> = posed.keys().chain(given_back.keys()).collect();
        self.rebuild_if_read(keys.into_iter().filter(|key| posed.get(*key) != given_back.get(*key)));
        self.dirty.add(Reason::Settings);
        Ok(())
    }

    /// The node's middle as a point of it, when the node itself is what a press there reaches, or it is disabled
    /// (a press lands wherever it lands); its key otherwise (something lies over its middle).
    fn middle_of(&mut self, key: &NodeKey) -> Result<Selector, HarnessError> {
        let rect = self.rect(key)?;
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        let disabled = self.runtime.node().find(key).is_some_and(|node| node.state.disabled);
        if disabled || self.interactive_at(x, y)?.as_ref() == Some(key) {
            Ok(Selector::At(key.clone(), rect.width / 2.0, rect.height / 2.0))
        } else {
            Ok(Selector::Key(key.clone()))
        }
    }

    fn parent_key(&self, key: &NodeKey) -> Option<NodeKey> {
        let lineage = self.lineage(key);
        lineage
            .len()
            .checked_sub(2)
            .and_then(|parent| lineage.get(parent))
            .map(|node| node.key.clone())
    }

    pub(crate) fn subtree_keys(&self, key: &NodeKey) -> HashSet<NodeKey> {
        let mut keys = HashSet::new();
        if let Some(node) = self.runtime.node().find(key) {
            let mut stack = vec![node];
            while let Some(node) = stack.pop() {
                keys.insert(node.key.clone());
                stack.extend(node.children.iter());
            }
        }
        keys
    }
}

/// Whether a user of the keyboard sees where the focus went: any change in sight tells it, but a ring only with its
/// sides.
fn unseen_focus(before: &DisplayList, after: &DisplayList, window: Rect) -> Option<PoseFault> {
    let seen = |command: &Command| {
        let bounds = command.bounds()?;
        bounds.intersect(window).filter(|part| !part.is_empty())
    };
    let looks = |list: &DisplayList| -> HashSet<(NodeKey, Part, u64)> {
        let others = list.commands.iter().filter(|command| !is_ring(command.part));
        others
            .filter(|command| seen(command).is_some())
            .map(|command| (command.key.clone(), command.part, command.hash))
            .collect()
    };
    if looks(before) != looks(after) {
        return None;
    }
    let mut fewest: Option<Vec<Side>> = None;
    for command in after.commands.iter().filter(|command| command.part == Part::Focus) {
        let Some(part) = seen(command) else { continue };
        let sides = cut_sides(command, part);
        if fewest.as_ref().is_none_or(|fewest| sides.len() < fewest.len()) {
            fewest = Some(sides);
        }
    }
    match fewest {
        Some(sides) if sides.is_empty() => None,
        Some(sides) if sides.len() < 4 => Some(PoseFault::CutRing { sides }),
        _ => Some(PoseFault::UnseenFocus),
    }
}

fn is_ring(part: Part) -> bool {
    matches!(part, Part::Focus | Part::FocusInner)
}

/// The sides whose line is not in the part that is seen, but for less than a pixel of it.
fn cut_sides(ring: &Command, seen: Rect) -> Vec<Side> {
    let (rect, line) = match &ring.op {
        Op::Stroke { rect, width, .. } => (*rect, (width - 1.0).max(0.5)),
        op => (op.rect(), 0.5),
    };
    [
        (Side::Left, seen.x - rect.x),
        (Side::Top, seen.y - rect.y),
        (Side::Right, rect.right() - seen.right()),
        (Side::Bottom, rect.bottom() - seen.bottom()),
    ]
    .into_iter()
    .filter(|(_, lost)| *lost > line)
    .map(|(side, _)| side)
    .collect()
}

fn contains(outer: Rect, inner: Rect) -> bool {
    const SLACK: f32 = 0.5;
    inner.x >= outer.x - SLACK
        && inner.y >= outer.y - SLACK
        && inner.x + inner.width <= outer.x + outer.width + SLACK
        && inner.y + inner.height <= outer.y + outer.height + SLACK
}
