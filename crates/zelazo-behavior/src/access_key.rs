use zelazo_ir::{Display, EventKind, Layer, Node, Role};

use crate::top_modal;

/// Whether two letters are one key, whatever their case.
pub fn same_letter(one: char, other: char) -> bool {
    one.to_lowercase().eq(other.to_lowercase())
}

/// The nodes with the access key `letter` (`Node::access_key`) that it reaches now, in document order: shown, enabled, in
/// the open modal when there is one, and in the last open popup that has such a node before the page under it.
pub fn access_targets(root: &Node, letter: char) -> Vec<&Node> {
    let mut found: Vec<(usize, &Node)> = Vec::new();
    let mut popups = 0;
    let mut stack = vec![(top_modal(root).unwrap_or(root), 0)];
    while let Some((node, around)) = stack.pop() {
        if node.layout.display == Display::Hidden {
            continue;
        }
        let popup = if node.layer == Layer::Popup {
            popups += 1;
            popups
        } else {
            around
        };
        if node.access_key.is_some_and(|access| same_letter(access, letter)) && !node.state.disabled {
            found.push((popup, node));
        }
        stack.extend(node.children.iter().rev().map(|child| (child, popup)));
    }
    let top = found.iter().map(|(popup, _)| *popup).max();
    found
        .into_iter()
        .filter(|(popup, _)| Some(*popup) == top)
        .map(|(_, node)| node)
        .collect()
}

/// Whether the access key of `node` presses it; any other node only gets the focus, so its letter never changes a value
/// or opens the row a list stands on.
pub fn is_pressed_by_access_key(node: &Node) -> bool {
    node.forward_focus().is_none()
        && match node.role {
            Role::Button
            | Role::Link
            | Role::Checkbox
            | Role::RadioButton
            | Role::Switch
            | Role::Tab
            | Role::MenuItem => true,
            Role::Group => node.listens.contains(EventKind::Press),
            _ => false,
        }
}

#[cfg(test)]
mod tests {
    use zelazo_ir::{LayoutStyle, State};

    use super::*;

    fn button(key: &str, letter: char) -> Node {
        let mut node = Node::new(key, Role::Button);
        node.access_key = Some(letter);
        node
    }

    fn keys(root: &Node, letter: char) -> Vec<&str> {
        access_targets(root, letter)
            .into_iter()
            .map(|node| node.key.as_str())
            .collect()
    }

    #[test]
    fn a_letter_reaches_what_is_shown_and_enabled_whatever_its_case() {
        let hidden = Node::container("hidden")
            .child(button("ghost", 's'))
            .layout(LayoutStyle {
                display: Display::Hidden,
                ..LayoutStyle::default()
            });
        let off = button("off", 's').state(State {
            disabled: true,
            ..State::default()
        });
        let root = Node::container("root").with_children([button("save", 'S'), hidden, off, button("send", 's')]);
        assert_eq!(keys(&root, 's'), ["save", "send"]);
        assert_eq!(keys(&root, 'x'), [""; 0]);
    }

    #[test]
    fn the_open_popup_goes_before_the_page_and_a_modal_hides_it() {
        let popup = |key: &str, letter| Node::container(key).layer(Layer::Popup).child(button("item", letter));
        let page = |popup: Node| Node::container("root").with_children([popup, button("save", 's')]);
        assert_eq!(keys(&page(popup("menu", 's')), 's'), ["item"]);
        assert_eq!(
            keys(&page(popup("menu", 'x')), 's'),
            ["save"],
            "the menu has no such letter"
        );
        let modal = Node::container("dialog").layer(Layer::Modal).child(button("ok", 'o'));
        let under = page(popup("menu", 's')).child(modal);
        assert_eq!(keys(&under, 's'), [""; 0]);
        assert_eq!(keys(&under, 'o'), ["ok"]);
    }
}
