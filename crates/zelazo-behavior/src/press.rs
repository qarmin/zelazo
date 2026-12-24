use zelazo_ir::{Interaction, NodeKey};

/// Turns pointer movements into hover, pressed and "activated". The target is always the interactive node under the
/// pointer (the caller picks it from the hit chain), so a label inside a button counts as the button.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PressTracker {
    hover: Option<NodeKey>,
    pressed: Option<NodeKey>,
}

impl PressTracker {
    pub fn hover(&self) -> Option<&NodeKey> {
        self.hover.as_ref()
    }

    pub fn pressed(&self) -> Option<&NodeKey> {
        self.pressed.as_ref()
    }

    /// True when the hovered node changed, so the caller knows a repaint is needed.
    pub fn pointer_move(&mut self, target: Option<&NodeKey>) -> bool {
        let changed = self.hover.as_ref() != target;
        self.hover = target.cloned();
        changed
    }

    pub fn pointer_down(&mut self, target: Option<&NodeKey>) {
        self.hover = target.cloned();
        self.pressed = target.cloned();
    }

    /// The pressed node left the tree (a virtual list scrolled it away): `heir`, an ancestor, holds the press now.
    pub fn hand_over(&mut self, heir: NodeKey) {
        if self.pressed.is_some() {
            self.pressed = Some(heir);
        }
    }

    /// The node that was pressed and released on the same node: a click. Releasing anywhere else cancels it.
    pub fn pointer_up(&mut self, target: Option<&NodeKey>) -> Option<NodeKey> {
        self.hover = target.cloned();
        let pressed = self.pressed.take()?;
        (target == Some(&pressed)).then_some(pressed)
    }

    pub fn pointer_leave(&mut self) {
        self.hover = None;
        self.pressed = None;
    }

    /// Space or Enter on the focused node activates it without a pointer.
    pub fn key_activate(focus: Option<&NodeKey>) -> Option<NodeKey> {
        focus.cloned()
    }

    pub fn interaction(&self, focus: Option<&NodeKey>) -> Interaction {
        Interaction {
            hover: self.hover.clone(),
            scroller: None,
            pressed: self.pressed.clone(),
            focus: focus.cloned(),
            focus_visible: focus.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(name: &str) -> NodeKey {
        NodeKey::new(name)
    }

    #[test]
    fn press_and_release_on_the_same_node_is_a_click() {
        let mut tracker = PressTracker::default();
        assert!(tracker.pointer_move(Some(&k("save"))));
        assert!(!tracker.pointer_move(Some(&k("save"))), "no change, no repaint");
        tracker.pointer_down(Some(&k("save")));
        assert_eq!(tracker.pressed(), Some(&k("save")));
        assert_eq!(tracker.pointer_up(Some(&k("save"))), Some(k("save")));
        assert_eq!((tracker.pressed(), tracker.hover()), (None, Some(&k("save"))));
    }

    #[test]
    fn a_handed_over_press_ends_on_the_heir() {
        let mut tracker = PressTracker::default();
        tracker.hand_over(k("list"));
        assert_eq!(tracker.pressed(), None, "nothing pressed, nothing to hand over");
        tracker.pointer_down(Some(&k("row-7")));
        tracker.hand_over(k("list"));
        assert_eq!(tracker.pressed(), Some(&k("list")));
        assert_eq!(tracker.pointer_up(Some(&k("list"))), Some(k("list")));
    }

    #[test]
    fn releasing_elsewhere_or_leaving_cancels_the_click() {
        let mut tracker = PressTracker::default();
        tracker.pointer_down(Some(&k("save")));
        assert_eq!(tracker.pointer_up(Some(&k("cancel"))), None);
        assert_eq!(tracker.pressed(), None);
        tracker.pointer_down(Some(&k("save")));
        tracker.pointer_leave();
        assert_eq!(
            tracker.pointer_up(Some(&k("save"))),
            None,
            "leaving the window cancelled it"
        );
        assert_eq!(
            tracker.pointer_up(None),
            None,
            "a release with nothing pressed does nothing"
        );
    }

    #[test]
    fn dragging_off_and_back_on_still_clicks() {
        let mut tracker = PressTracker::default();
        tracker.pointer_down(Some(&k("a")));
        tracker.pointer_move(Some(&k("b")));
        tracker.pointer_move(Some(&k("a")));
        assert_eq!(tracker.pointer_up(Some(&k("a"))), Some(k("a")));
    }

    #[test]
    fn the_interaction_combines_pointer_state_with_the_focus() {
        let mut tracker = PressTracker::default();
        tracker.pointer_down(Some(&k("a")));
        let interaction = tracker.interaction(Some(&k("b")));
        assert_eq!(
            (interaction.hover, interaction.pressed, interaction.focus),
            (Some(k("a")), Some(k("a")), Some(k("b")))
        );
        assert_eq!(PressTracker::key_activate(Some(&k("b"))), Some(k("b")));
        assert_eq!(PressTracker::key_activate(None), None);
    }
}
