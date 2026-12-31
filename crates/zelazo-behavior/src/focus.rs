use zelazo_ir::{Display, EventKind, FocusPlace, Focusing, Layer, Node, NodeKey, Role};

use crate::headers::title_stop;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

fn takes_focus_by_role(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::Link
            | Role::Checkbox
            | Role::RadioButton
            | Role::Switch
            | Role::TextInput
            | Role::TextArea
            | Role::SelectableText
            | Role::Slider
            | Role::SpinButton
            | Role::ComboBox
            | Role::Tab
            | Role::MenuItem
    )
    // A tree item is not here: the tree takes focus as a whole and moves its selection with the keys, as a list does.
}

/// A node can hold keyboard focus when it is enabled and either has an interactive role or listens for events of its
/// own (`EventKinds::takes_focus`), unless it leaves the focus where it is (`Focusing::Kept`).
pub fn is_focusable(node: &Node) -> bool {
    !node.state.disabled
        && node.focusing != Focusing::Kept
        && node.layout.display != Display::Hidden
        && (takes_focus_by_role(node.role) || node.listens.takes_focus())
}

/// The Tab stops in document order: of the titles of a table only one. A hidden subtree is skipped. While a modal is open, only its subtree counts:
/// focus cannot leave a dialog by tabbing, which is the usual accessibility rule for modals.
pub fn focus_order(root: &Node) -> Vec<NodeKey> {
    walk(top_modal(root).unwrap_or(root), None).0
}

/// The innermost popup around `place` that a press outside of it closes: a menu or a popover. One that no press closes
/// (a panel kept open over the page) holds nothing.
fn popup_around<'a>(root: &'a Node, place: &FocusPlace) -> Option<&'a Node> {
    let mut stack = vec![(root, None, false)];
    while let Some((node, outer, in_closable)) = stack.pop() {
        let closable = in_closable || node.listens.contains(EventKind::PressOutside);
        let holder = if closable && node.layer == Layer::Popup {
            Some(node)
        } else {
            outer
        };
        if node.key == *place.key() {
            return if matches!(place, FocusPlace::Behind(_)) {
                outer
            } else {
                holder
            };
        }
        stack.extend(node.children.iter().map(|child| (child, holder, closable)));
    }
    None
}

fn is_stop(node: &Node) -> bool {
    matches!(node.focusing, Focusing::Whole | Focusing::ByTyping | Focusing::ByEnter) && is_focusable(node)
}

/// A page with keys of its own, which it hears from what is focused in it: a stop at the page itself would be one more
/// press of Tab with nothing to do there. With nothing in it to focus it is the only place to hear them from.
fn hears_for_stops_inside(node: &Node) -> bool {
    if node.role != Role::Group || !node.listens.hears_only_keys() {
        return false;
    }
    let mut stack: Vec<&Node> = node.children.iter().collect();
    while let Some(inside) = stack.pop() {
        if inside.layout.display == Display::Hidden {
            continue;
        }
        if is_stop(inside) {
            return true;
        }
        stack.extend(inside.children.iter());
    }
    false
}

/// The focus order inside `root` and how many of it come before `place` and how many up to it, when it is where Tab can go.
fn walk(root: &Node, place: Option<&FocusPlace>) -> (Vec<NodeKey>, Option<(usize, usize)>) {
    let mut order = Vec::new();
    let mut around = None;
    // How much of the stack is left once the node to stand behind was walked with all that is in it.
    let mut left_at = None;
    let mut stack = vec![(root, false, None)];
    while let Some((node, in_hidden, title)) = stack.pop() {
        if left_at.is_some_and(|rest| stack.len() < rest) {
            left_at = None;
            around = Some((order.len(), order.len()));
        }
        let hidden = in_hidden || node.layout.display == Display::Hidden;
        let before = order.len();
        let title = if node.role == Role::Table {
            title_stop(node, place.map(FocusPlace::key))
        } else {
            title
        };
        let passed_by = node.role == Role::ColumnHeader && title.is_some_and(|stop| *stop != node.key);
        if !hidden && !passed_by && is_stop(node) && !hears_for_stops_inside(node) {
            order.push(node.key.clone());
        }
        match place {
            Some(FocusPlace::At(key)) if *key == node.key => around = Some((before, order.len())),
            Some(FocusPlace::Into(key)) if *key == node.key => around = Some((order.len(), order.len())),
            Some(FocusPlace::Behind(key)) if *key == node.key => left_at = Some(stack.len()),
            _ => {}
        }
        if !hidden || place.is_some() {
            stack.extend(node.children.iter().rev().map(|child| (child, hidden, title)));
        }
    }
    if left_at.is_some() {
        around = Some((order.len(), order.len()));
    }
    (order, around)
}

/// What takes the focus when the whole of `widget` is meant: itself, the first field to type in inside it (between the
/// buttons of a spin box), or the first node inside it that can.
pub fn entry_point(widget: &Node) -> Option<NodeKey> {
    if is_focusable(widget) {
        return Some(widget.key.clone());
    }
    let order = focus_order(widget);
    let typed_in = |key: &&NodeKey| {
        widget
            .find(key)
            .is_some_and(|node| matches!(node.role, Role::TextInput | Role::TextArea))
    };
    order.iter().find(typed_in).or(order.first()).cloned()
}

/// The open modal painted on top (the last in document order), whose subtree alone takes the keyboard focus.
pub fn top_modal(root: &Node) -> Option<&Node> {
    let mut found = None;
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.layout.display == Display::Hidden {
            continue;
        }
        if node.layer == Layer::Modal {
            found = Some(node);
        }
        stack.extend(node.children.iter().rev());
    }
    found
}

/// The node that gets the focus from `place` when Tab (or Shift+Tab) is pressed; wraps around at both ends, where it
/// also starts from without a place. From inside an open menu or popover it goes round in there, as what lies under it
/// may not be seen; Escape or a press outside closes it.
pub fn next_focus(root: &Node, place: Option<&FocusPlace>, direction: Direction) -> Option<NodeKey> {
    let open = top_modal(root).unwrap_or(root);
    let popup = place.and_then(|place| popup_around(open, place));
    let (order, around) = walk(popup.unwrap_or(open), place);
    let last = order.len().checked_sub(1)?;
    let (before, up_to) = around.unwrap_or((0, 0));
    let index = match direction {
        Direction::Forward => up_to % order.len(),
        Direction::Backward => before.checked_sub(1).unwrap_or(last),
    };
    order.get(index).cloned()
}

#[cfg(test)]
mod tests {
    use zelazo_ir::State;

    use super::*;

    fn button(key: &str) -> Node {
        Node::new(key, Role::Button)
    }

    fn form() -> Node {
        Node::container("root").with_children([
            button("a"),
            Node::new("off", Role::Button).state(State {
                disabled: true,
                ..State::default()
            }),
            Node::text("label", "not focusable"),
            Node::container("clickable").listening(EventKind::Press),
            Node::container("lit").listening(EventKind::Hover),
            Node::container("popup").listening(EventKind::PressOutside),
            Node::container("scrolled").listening(EventKind::Scroll),
            Node::container("group").with_children([Node::new("name", Role::TextInput), button("b")]),
            Node::container("hidden")
                .layout(zelazo_ir::LayoutStyle {
                    display: Display::Hidden,
                    ..zelazo_ir::LayoutStyle::default()
                })
                .child(button("ghost")),
        ])
    }

    fn keys(order: &[NodeKey]) -> Vec<&str> {
        order.iter().map(NodeKey::as_str).collect()
    }

    #[test]
    fn order_follows_the_document_and_skips_disabled_hidden_and_passive_nodes() {
        assert_eq!(keys(&focus_order(&form())), ["a", "clickable", "name", "b"]);
    }

    #[test]
    fn tab_moves_forward_and_wraps_and_shift_tab_goes_back() {
        let tree = form();
        let next = |current: &str, direction| {
            next_focus(&tree, Some(&FocusPlace::At(NodeKey::new(current))), direction).map(|k| k.to_string())
        };
        assert_eq!(next("a", Direction::Forward).as_deref(), Some("clickable"));
        assert_eq!(next("b", Direction::Forward).as_deref(), Some("a"));
        assert_eq!(next("a", Direction::Backward).as_deref(), Some("b"));
        assert_eq!(next("name", Direction::Backward).as_deref(), Some("clickable"));
    }

    #[test]
    fn without_a_current_focus_tab_starts_at_the_ends() {
        let tree = form();
        assert_eq!(
            next_focus(&tree, None, Direction::Forward)
                .map(|k| k.to_string())
                .as_deref(),
            Some("a")
        );
        assert_eq!(
            next_focus(&tree, None, Direction::Backward)
                .map(|k| k.to_string())
                .as_deref(),
            Some("b")
        );
        let unknown = FocusPlace::At(NodeKey::new("gone"));
        assert_eq!(
            next_focus(&tree, Some(&unknown), Direction::Forward)
                .map(|k| k.to_string())
                .as_deref(),
            Some("a")
        );
    }

    #[test]
    fn a_place_without_the_focus_is_between_those_around_it() {
        let tree = form();
        let around = |place: FocusPlace| {
            let next = |direction| next_focus(&tree, Some(&place), direction).map(|key| key.to_string());
            (
                next(Direction::Backward).unwrap_or_default(),
                next(Direction::Forward).unwrap_or_default(),
            )
        };
        let key = NodeKey::new;
        let pair = |back: &str, on: &str| (back.to_owned(), on.to_owned());
        assert_eq!(around(FocusPlace::At(key("off"))), pair("a", "clickable"), "disabled");
        assert_eq!(around(FocusPlace::At(key("ghost"))), pair("b", "a"), "hidden, the last");
        assert_eq!(around(FocusPlace::Into(key("group"))), pair("clickable", "name"));
        assert_eq!(around(FocusPlace::Behind(key("name"))), pair("name", "b"));
        assert_eq!(around(FocusPlace::Behind(key("group"))), pair("b", "a"));
        assert_eq!(around(FocusPlace::Behind(key("root"))), pair("b", "a"), "all of it");
    }

    #[test]
    fn a_page_that_hears_keys_is_a_stop_only_when_none_is_in_it() {
        let page = |inside: Node| Node::container("page").listening(EventKind::Key).child(inside);
        let around = |inside| keys(&focus_order(&Node::container("root").child(page(inside)))).join(" ");
        assert_eq!(around(button("a")), "a");
        assert_eq!(around(Node::text("label", "nothing to focus")), "page");
        let off = State {
            disabled: true,
            ..State::default()
        };
        assert_eq!(around(button("a").state(off)), "page");
        assert_eq!(
            around(Node::container("inner").listening(EventKind::Key).child(button("a"))),
            "a"
        );
        let title = page(button("close")).listening(EventKind::Drag);
        assert_eq!(keys(&focus_order(&title)), ["page", "close"], "it is moved by the keys");
    }

    #[test]
    fn nothing_to_focus_gives_none() {
        let empty = Node::container("root").child(Node::text("t", "x"));
        assert_eq!(next_focus(&empty, None, Direction::Forward), None);
        assert_eq!(next_focus(&empty, None, Direction::Backward), None);
    }

    #[test]
    fn a_widget_of_several_parts_is_entered_at_its_field_or_its_first_part() {
        let entry = |widget: &Node| entry_point(widget).map(|key| key.to_string());
        let spin =
            Node::container("spin").with_children([button("down"), Node::new("field", Role::TextInput), button("up")]);
        assert_eq!(entry(&spin).as_deref(), Some("field"));
        assert_eq!(entry(&button("alone").child(button("inner"))).as_deref(), Some("alone"));
        assert_eq!(
            entry(&Node::container("pair").with_children([button("a"), button("b")])).as_deref(),
            Some("a")
        );
        assert_eq!(entry(&Node::container("empty")), None);
    }

    #[test]
    fn an_open_modal_traps_focus_inside_itself() {
        let dialog = Node::container("dialog")
            .layer(Layer::Modal)
            .with_children([button("ok"), button("cancel")]);
        let tree = Node::container("root").with_children([button("behind"), dialog]);
        assert_eq!(keys(&focus_order(&tree)), ["ok", "cancel"]);
        let ok = FocusPlace::At(NodeKey::new("cancel"));
        assert_eq!(
            next_focus(&tree, Some(&ok), Direction::Forward)
                .map(|k| k.to_string())
                .as_deref(),
            Some("ok")
        );
    }

    #[test]
    fn tab_goes_round_inside_a_popup_that_a_press_outside_closes() {
        let popup = |key: &str, children: Vec<Node>| Node::container(key).layer(Layer::Popup).with_children(children);
        let submenu = popup("submenu", vec![button("mail"), button("link")]);
        let menu = popup("menu", vec![button("open"), submenu, button("share")]);
        let owner = Node::container("owner")
            .listening(EventKind::PressOutside)
            .with_children([button("trigger"), menu]);
        let kept = popup("kept", vec![button("pin")]);
        let tree = Node::container("root").with_children([owner, kept, button("last")]);
        let next = |place: FocusPlace, direction| next_focus(&tree, Some(&place), direction).map(|key| key.to_string());
        let at = |key: &str| FocusPlace::At(NodeKey::new(key));
        for (from, direction, to) in [
            (at("trigger"), Direction::Forward, "open"),
            (at("share"), Direction::Forward, "open"),
            (at("open"), Direction::Backward, "share"),
            (at("link"), Direction::Forward, "mail"),
            (at("pin"), Direction::Forward, "last"),
            (FocusPlace::Behind(NodeKey::new("submenu")), Direction::Forward, "share"),
            (FocusPlace::Behind(NodeKey::new("menu")), Direction::Forward, "pin"),
        ] {
            assert_eq!(next(from.clone(), direction).as_deref(), Some(to), "{from:?}");
        }
    }

    #[test]
    fn the_topmost_of_several_modals_wins_and_a_hidden_modal_is_ignored() {
        let first = Node::container("first").layer(Layer::Modal).child(button("one"));
        let second = Node::container("second").layer(Layer::Modal).child(button("two"));
        let hidden = Node::container("hidden")
            .layer(Layer::Modal)
            .layout(zelazo_ir::LayoutStyle {
                display: Display::Hidden,
                ..zelazo_ir::LayoutStyle::default()
            })
            .child(button("three"));
        let tree = Node::container("root").with_children([first, second, hidden]);
        assert_eq!(keys(&focus_order(&tree)), ["two"]);
    }
}
