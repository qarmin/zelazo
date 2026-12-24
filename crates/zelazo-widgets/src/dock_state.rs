//! The arrangement of a dock: a tree of splits whose leaves are groups of tabbed panels, and the changes the dock
//! widget asks for. Panels are named by ids the application chooses; each id appears once.

use zelazo_ir::WindowId;
use zelazo_layout::Rect;

use crate::split::Split;

/// Where on a group a dragged tab lands: among its tabs, or in a new group beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockZone {
    /// After the last tab.
    Center,
    /// Just before the tab of the panel the move names.
    Before,
    /// Just after it.
    After,
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum DockNode {
    Tabs {
        panels: Vec<String>,
        active: usize,
    },
    /// `fraction` of the room goes to `first` (left or top).
    Split {
        split: Split,
        fraction: f32,
        first: Box<Self>,
        second: Box<Self>,
    },
}

impl DockNode {
    pub fn tabs(panels: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::Tabs {
            panels: panels.into_iter().map(Into::into).collect(),
            active: 0,
        }
    }

    pub fn split(split: Split, fraction: f32, first: Self, second: Self) -> Self {
        Self::Split {
            split,
            fraction,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    pub(crate) fn contains(&self, panel: &str) -> bool {
        match self {
            Self::Tabs { panels, .. } => panels.iter().any(|p| p == panel),
            Self::Split { first, second, .. } => first.contains(panel) || second.contains(panel),
        }
    }

    pub(crate) fn group_mut(&mut self, panel: &str) -> Option<(&mut Vec<String>, &mut usize)> {
        match self {
            Self::Tabs { panels, active } => panels.iter().any(|p| p == panel).then_some((panels, active)),
            Self::Split { first, second, .. } => first.group_mut(panel).or_else(|| second.group_mut(panel)),
        }
    }

    fn first_group_mut(&mut self) -> (&mut Vec<String>, &mut usize) {
        match self {
            Self::Tabs { panels, active } => (panels, active),
            Self::Split { first, .. } => first.first_group_mut(),
        }
    }

    /// Takes `panel` out; a group left empty disappears and its sibling takes the split's place. Returns whether
    /// this node is now empty.
    pub(crate) fn remove(&mut self, panel: &str) -> bool {
        match self {
            Self::Tabs { panels, active } => {
                if let Some(index) = panels.iter().position(|p| p == panel) {
                    panels.remove(index);
                    if *active > index || *active >= panels.len() {
                        *active = active.saturating_sub(1);
                    }
                }
                panels.is_empty()
            }
            Self::Split { first, second, .. } => {
                let (first_empty, second_empty) = (first.remove(panel), second.remove(panel));
                match (first_empty, second_empty) {
                    (true, true) => true,
                    (true, false) => {
                        *self = std::mem::replace(second.as_mut(), Self::tabs(Vec::<String>::new()));
                        false
                    }
                    (false, true) => {
                        *self = std::mem::replace(first.as_mut(), Self::tabs(Vec::<String>::new()));
                        false
                    }
                    (false, false) => false,
                }
            }
        }
    }

    /// Puts `panel` into the group holding `onto`, or into a new one beside it, and shows it.
    fn insert(&mut self, onto: &str, panel: String, zone: DockZone) {
        let split = match zone {
            DockZone::Left => (Split::Horizontal, true),
            DockZone::Right => (Split::Horizontal, false),
            DockZone::Top => (Split::Vertical, true),
            DockZone::Bottom => (Split::Vertical, false),
            DockZone::Center | DockZone::Before | DockZone::After => {
                if let Some((panels, active)) = self.group_mut(onto) {
                    let at = panels.iter().position(|p| p == onto).unwrap_or_default();
                    *active = match zone {
                        DockZone::Before => at,
                        DockZone::After => at + 1,
                        _ => panels.len(),
                    };
                    panels.insert(*active, panel);
                }
                return;
            }
        };
        self.split_group(onto, &panel, split);
    }

    /// Replaces the group holding `onto` with a split of it and a new group of `panel`.
    fn split_group(&mut self, onto: &str, panel: &str, (split_way, new_first): (Split, bool)) -> bool {
        match self {
            Self::Tabs { panels, .. } if panels.iter().any(|p| p == onto) => {
                let group = std::mem::replace(self, Self::tabs(Vec::<String>::new()));
                let new = Self::tabs([panel]);
                let (first, second) = if new_first { (new, group) } else { (group, new) };
                *self = Self::split(split_way, 0.5, first, second);
                true
            }
            Self::Tabs { .. } => false,
            Self::Split { first, second, .. } => {
                first.split_group(onto, panel, (split_way, new_first))
                    || second.split_group(onto, panel, (split_way, new_first))
            }
        }
    }

    fn at_path_mut(&mut self, path: &str) -> Option<&mut Self> {
        let mut node = self;
        for step in path.chars() {
            let Self::Split { first, second, .. } = node else {
                return None;
            };
            node = if step == '0' { first } else { second };
        }
        Some(node)
    }
}

/// What the dock asks for. `Move` names the group it lands on by one of that group's other panels.
#[derive(Clone, Debug, PartialEq)]
pub enum DockInput {
    Activate(String),
    /// The panel goes, also one in a window of its own.
    Close(String),
    /// A tab is being dragged; the point is in the dock's coordinates, for the preview of where it would land.
    Drag {
        panel: String,
        x: f32,
        y: f32,
    },
    Move {
        panel: String,
        onto: String,
        zone: DockZone,
    },
    /// A drag ended where nothing can take the tab, or was given up.
    Cancel,
    /// The divider of the split at `path` ('0' first, '1' second from the root) was moved.
    Resize {
        path: String,
        fraction: f32,
    },
    /// The panel leaves the dock for a window of its own (its tab let go outside the dock).
    Undock(String),
    /// The panel's own window was closed: it goes back into the dock, to the group it left.
    Redock(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct DockState {
    pub root: DockNode,
    /// The tab being dragged and where the pointer is, in the dock's coordinates.
    pub dragging: Option<(String, f32, f32)>,
    /// The panels in windows of their own, in the order they left.
    pub floating: Vec<crate::dock_float::Floating>,
    /// The id the first window of a panel gets; the next ones count up from it.
    pub first_window: WindowId,
}

/// The least share of a split a divider leaves to a side.
pub(crate) const LEAST_SHARE: f32 = 0.1;

/// Where the windows of undocked panels start, out of the way of an application's own few windows.
pub const FIRST_DOCK_WINDOW: WindowId = WindowId(1000);

impl DockState {
    pub fn new(root: DockNode) -> Self {
        Self {
            root,
            dragging: None,
            floating: Vec::new(),
            first_window: FIRST_DOCK_WINDOW,
        }
    }

    /// Whether `panel` is in the dock (a floating one is not).
    pub fn contains(&self, panel: &str) -> bool {
        self.root.contains(panel)
    }

    /// Shows `panel`: where it is already, back in the dock when it was in a window of its own, else as the last tab of
    /// the first group.
    pub fn open(&mut self, panel: &str) {
        if self.floating.iter().any(|floating| floating.panel == panel) {
            return self.redock(panel);
        }
        if self.root.contains(panel) {
            return self.apply(DockInput::Activate(panel.to_owned()));
        }
        let (panels, active) = self.root.first_group_mut();
        panels.push(panel.to_owned());
        *active = panels.len() - 1;
    }

    pub fn apply(&mut self, input: DockInput) {
        match input {
            DockInput::Activate(panel) => {
                self.dragging = None;
                if let Some((panels, active)) = self.root.group_mut(&panel) {
                    *active = panels.iter().position(|p| *p == panel).unwrap_or(*active);
                }
            }
            DockInput::Close(panel) => {
                self.floating.retain(|floating| floating.panel != panel);
                if self.root.remove(&panel) {
                    self.root = DockNode::tabs(Vec::<String>::new());
                }
            }
            DockInput::Drag { panel, x, y } => self.dragging = Some((panel, x, y)),
            DockInput::Cancel => self.dragging = None,
            DockInput::Move { panel, onto, zone } => {
                self.dragging = None;
                if panel == onto || !self.root.contains(&panel) || !self.root.contains(&onto) {
                    return;
                }
                // Let go over the content of its own group: the tab is shown, not moved to the end.
                let same_group = self
                    .root
                    .group_mut(&panel)
                    .is_some_and(|(panels, _)| panels.contains(&onto));
                if same_group && zone == DockZone::Center {
                    return self.apply(DockInput::Activate(panel));
                }
                self.root.remove(&panel);
                self.root.insert(&onto, panel, zone);
            }
            DockInput::Resize { path, fraction } if fraction.is_finite() => {
                if let Some(DockNode::Split { fraction: kept, .. }) = self.root.at_path_mut(&path) {
                    *kept = fraction.clamp(LEAST_SHARE, 1.0 - LEAST_SHARE);
                }
            }
            DockInput::Resize { .. } => {}
            DockInput::Undock(panel) => {
                self.dragging = None;
                self.undock(panel);
            }
            DockInput::Redock(panel) => self.redock(&panel),
        }
    }
}

/// A group as laid out: its place in the dock, its panels and which is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupPlace {
    pub path: String,
    pub rect: Rect,
    pub panels: Vec<String>,
    pub active: usize,
}

/// A divider as laid out: the split it belongs to and the room that split shares out.
#[derive(Clone, Debug, PartialEq)]
pub struct DividerPlace {
    pub path: String,
    pub split: Split,
    pub rect: Rect,
    pub room: Rect,
}

/// Every group and divider of `node` placed in `room`; dividers are `divider` thick.
pub fn place(node: &DockNode, room: Rect, divider: f32, path: &mut String) -> (Vec<GroupPlace>, Vec<DividerPlace>) {
    match node {
        DockNode::Tabs { panels, active } => (
            vec![GroupPlace {
                path: path.clone(),
                rect: room,
                panels: panels.clone(),
                active: *active,
            }],
            Vec::new(),
        ),
        DockNode::Split {
            split,
            fraction,
            first,
            second,
        } => {
            let (a, line, b) = match split {
                Split::Horizontal => {
                    let left = ((room.width - divider) * fraction).max(0.0);
                    (
                        Rect::new(room.x, room.y, left, room.height),
                        Rect::new(room.x + left, room.y, divider, room.height),
                        Rect::new(
                            room.x + left + divider,
                            room.y,
                            (room.width - left - divider).max(0.0),
                            room.height,
                        ),
                    )
                }
                Split::Vertical => {
                    let top = ((room.height - divider) * fraction).max(0.0);
                    (
                        Rect::new(room.x, room.y, room.width, top),
                        Rect::new(room.x, room.y + top, room.width, divider),
                        Rect::new(
                            room.x,
                            room.y + top + divider,
                            room.width,
                            (room.height - top - divider).max(0.0),
                        ),
                    )
                }
            };
            let mut dividers = vec![DividerPlace {
                path: path.clone(),
                split: *split,
                rect: line,
                room,
            }];
            path.push('0');
            let (mut groups, more) = place(first, a, divider, path);
            dividers.extend(more);
            path.pop();
            path.push('1');
            let (second_groups, more) = place(second, b, divider, path);
            path.pop();
            groups.extend(second_groups);
            dividers.extend(more);
            (groups, dividers)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ide() -> DockState {
        DockState::new(DockNode::split(
            Split::Horizontal,
            0.25,
            DockNode::tabs(["files"]),
            DockNode::tabs(["main.rs", "lib.rs"]),
        ))
    }

    fn panels(state: &DockState) -> Vec<Vec<String>> {
        let (groups, _) = place(&state.root, Rect::new(0.0, 0.0, 100.0, 100.0), 0.0, &mut String::new());
        groups.into_iter().map(|g| g.panels).collect()
    }

    #[test]
    fn moving_a_tab_joins_a_group_or_splits_one_and_an_emptied_group_disappears() {
        let mut state = ide();
        state.apply(DockInput::Move {
            panel: "lib.rs".into(),
            onto: "main.rs".into(),
            zone: DockZone::Bottom,
        });
        assert_eq!(panels(&state), [vec!["files"], vec!["main.rs"], vec!["lib.rs"]]);
        state.apply(DockInput::Move {
            panel: "files".into(),
            onto: "lib.rs".into(),
            zone: DockZone::Center,
        });
        assert_eq!(panels(&state), [vec!["main.rs"], vec!["lib.rs", "files"]]);
        state.apply(DockInput::Move {
            panel: "lib.rs".into(),
            onto: "files".into(),
            zone: DockZone::Center,
        });
        assert_eq!(
            panels(&state),
            [vec!["main.rs"], vec!["lib.rs", "files"]],
            "its own tabs: shown, not moved"
        );
        let DockNode::Split { split, .. } = &state.root else {
            panic!("still split")
        };
        assert_eq!(*split, Split::Vertical, "the emptied group's split is gone");
        state.apply(DockInput::Close("main.rs".into()));
        assert_eq!(panels(&state), [vec!["lib.rs", "files"]]);
        assert_eq!(
            state.root,
            DockNode::Tabs {
                panels: vec!["lib.rs".into(), "files".into()],
                active: 0
            }
        );
    }

    #[test]
    fn a_tab_moves_beside_another_and_is_shown() {
        let mut state = DockState::new(DockNode::split(
            Split::Horizontal,
            0.5,
            DockNode::tabs(["a", "b", "c"]),
            DockNode::tabs(["d"]),
        ));
        let mut moved = |panel: &str, onto: &str, zone| {
            state.apply(DockInput::Move {
                panel: panel.into(),
                onto: onto.into(),
                zone,
            });
            let (groups, _) = place(&state.root, Rect::default(), 0.0, &mut String::new());
            groups
                .into_iter()
                .map(|group| (group.panels.concat(), group.active))
                .collect::<Vec<_>>()
        };
        let groups = |all: &[(&str, usize)]| all.iter().map(|(p, at)| ((*p).to_owned(), *at)).collect::<Vec<_>>();
        assert_eq!(moved("a", "b", DockZone::After), groups(&[("bac", 1), ("d", 0)]));
        assert_eq!(moved("c", "b", DockZone::Before), groups(&[("cba", 0), ("d", 0)]));
        assert_eq!(moved("b", "d", DockZone::Before), groups(&[("ca", 0), ("bd", 0)]));
        assert_eq!(moved("b", "b", DockZone::After), groups(&[("ca", 0), ("bd", 0)]));
    }

    #[test]
    fn dividers_resize_their_split_and_groups_share_the_room() {
        let mut state = ide();
        state.apply(DockInput::Resize {
            path: String::new(),
            fraction: 0.5,
        });
        let (groups, dividers) = place(&state.root, Rect::new(0.0, 0.0, 206.0, 100.0), 6.0, &mut String::new());
        assert_eq!(groups[0].rect, Rect::new(0.0, 0.0, 100.0, 100.0));
        assert_eq!(groups[1].rect, Rect::new(106.0, 0.0, 100.0, 100.0));
        assert_eq!(dividers[0].rect, Rect::new(100.0, 0.0, 6.0, 100.0));
        state.apply(DockInput::Activate("lib.rs".into()));
        assert_eq!(
            place(&state.root, Rect::new(0.0, 0.0, 1.0, 1.0), 0.0, &mut String::new()).0[1].active,
            1
        );
    }
}
