//! Panels undocked into windows of their own: a tab let go outside the dock opens its panel in a new window (the
//! application lists them in `App::windows`), and closing that window puts the panel back into its group.

use zelazo_app::WindowSpec;
use zelazo_ir::WindowId;

use crate::dock_state::{DockNode, DockState};

/// A panel in a window of its own, and a panel of the group it left, to go back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Floating {
    pub panel: String,
    pub window: WindowId,
    pub back_to: Option<String>,
}

impl DockState {
    /// The windows of the undocked panels, `size` units each, for `App::windows`.
    pub fn windows(&self, title: impl Fn(&str) -> String, size: (u32, u32)) -> Vec<WindowSpec> {
        self.floating
            .iter()
            .map(|floating| WindowSpec::new(floating.window, title(&floating.panel), size.0, size.1))
            .collect()
    }

    /// The panel shown in `window`, for `App::window_view` and `App::window_closed`.
    pub fn floating_panel(&self, window: WindowId) -> Option<&str> {
        self.floating
            .iter()
            .find(|floating| floating.window == window)
            .map(|floating| floating.panel.as_str())
    }

    pub(crate) fn undock(&mut self, panel: String) {
        if !self.root.contains(&panel) {
            return;
        }
        let back_to = self
            .root
            .group_mut(&panel)
            .and_then(|(panels, _)| panels.iter().find(|other| **other != panel).cloned());
        if self.root.remove(&panel) {
            self.root = DockNode::tabs(Vec::<String>::new());
        }
        self.float(panel, back_to);
    }

    /// Puts `panel` into a window of its own, with the next free window id.
    pub(crate) fn float(&mut self, panel: String, back_to: Option<String>) {
        let window = self
            .floating
            .iter()
            .map(|floating| floating.window.0 + 1)
            .max()
            .unwrap_or(self.first_window.0)
            .max(self.first_window.0);
        self.floating.push(Floating {
            panel,
            window: WindowId(window),
            back_to,
        });
    }

    pub(crate) fn redock(&mut self, panel: &str) {
        let Some(at) = self.floating.iter().position(|floating| floating.panel == panel) else {
            return;
        };
        let floating = self.floating.remove(at);
        let group = floating
            .back_to
            .as_deref()
            .filter(|back| self.root.contains(back))
            .map(str::to_owned)
            .or_else(|| first_panel(&self.root));
        match group.and_then(|back| self.root.group_mut(&back)) {
            Some((panels, active)) => {
                panels.push(floating.panel);
                *active = panels.len() - 1;
            }
            None => self.root = DockNode::tabs([floating.panel]),
        }
    }
}

fn first_panel(node: &DockNode) -> Option<String> {
    match node {
        DockNode::Tabs { panels, .. } => panels.first().cloned(),
        DockNode::Split { first, second, .. } => first_panel(first).or_else(|| first_panel(second)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DockInput, Split};

    #[test]
    fn a_panel_in_a_window_of_its_own_is_opened_and_closed_only_once() {
        let mut state = DockState::new(DockNode::tabs(["a", "b"]));
        state.apply(DockInput::Undock("b".into()));
        state.open("b");
        assert_eq!(state.floating, [], "back in the dock, its window goes");
        let both = DockNode::Tabs {
            panels: vec!["a".into(), "b".into()],
            active: 1,
        };
        assert_eq!(state.root, both);
        DockState::from_layout_json(&state.layout_json()).unwrap();
        state.apply(DockInput::Undock("b".into()));
        state.apply(DockInput::Close("b".into()));
        assert_eq!((state.floating.len(), &state.root), (0, &DockNode::tabs(["a"])));
        state.apply(DockInput::Redock("b".into()));
        assert_eq!(state.root, DockNode::tabs(["a"]), "a closed panel does not come back");
    }

    #[test]
    fn undocked_panels_get_windows_of_their_own_and_find_their_way_back() {
        let mut state = DockState::new(DockNode::split(
            Split::Horizontal,
            0.5,
            DockNode::tabs(["a", "b"]),
            DockNode::tabs(["c"]),
        ));
        state.apply(DockInput::Undock("b".into()));
        state.apply(DockInput::Undock("c".into()));
        assert_eq!(state.root, DockNode::tabs(["a"]), "an emptied group goes");
        let windows = state.windows(str::to_uppercase, (300, 200));
        assert_eq!(
            windows
                .iter()
                .map(|window| (window.id, window.title.as_str()))
                .collect::<Vec<_>>(),
            [(WindowId(1000), "B"), (WindowId(1001), "C")]
        );
        assert_eq!(state.floating_panel(WindowId(1001)), Some("c"));
        let saved = state.layout_json();
        let restored = DockState::from_layout_json(&saved).unwrap();
        assert_eq!(
            restored.floating,
            state
                .floating
                .iter()
                .map(|f| Floating {
                    back_to: None,
                    ..f.clone()
                })
                .collect::<Vec<_>>()
        );
        state.apply(DockInput::Redock("b".into()));
        assert_eq!(
            state.root,
            DockNode::Tabs {
                panels: vec!["a".into(), "b".into()],
                active: 1
            }
        );
        state.apply(DockInput::Undock("a".into()));
        state.apply(DockInput::Undock("b".into()));
        assert_eq!(state.root, DockNode::tabs(Vec::<String>::new()));
        state.apply(DockInput::Redock("a".into()));
        assert_eq!(state.root, DockNode::tabs(["a"]), "into an empty dock");
        assert_eq!(
            state.floating.iter().map(|f| f.window).collect::<Vec<_>>(),
            [WindowId(1001), WindowId(1003)],
            "ids are not given twice while their windows are open"
        );
        state.apply(DockInput::Undock("nowhere".into()));
        assert_eq!(state.floating.len(), 2);
        DockState::from_layout_json(r#"{"format":1,"root":{"tabs":{"panels":["a"],"active":0}},"floating":["a"]}"#)
            .unwrap_err();
    }
}
