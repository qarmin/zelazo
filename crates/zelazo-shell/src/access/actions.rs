//! What a reader may ask of a node, and how the harness does it.

use accesskit::{Action, ActionData, Node};
use zelazo_app::{App, Key, Modifiers};
use zelazo_ir::{EventKind, NodeKey, Role, Value};
use zelazo_test::{Harness, HarnessError, ScrollInfo, Side, TreeDump, TreeNode};

use super::is_number_field;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberStep {
    Increment,
    Decrement,
}

/// The key that steps the number of a widget. A slider takes the horizontal arrows: Down moves the divider of a dock
/// forward, while it lowers every other slider.
fn step_key(node: &TreeNode, step: NumberStep) -> Option<Key> {
    let role = if is_number_field(node) {
        Role::SpinButton
    } else {
        node.role
    };
    match (role, step) {
        (Role::Slider, NumberStep::Increment) => Some(Key::Right),
        (Role::Slider, NumberStep::Decrement) => Some(Key::Left),
        (Role::SpinButton, NumberStep::Increment) => Some(Key::Up),
        (Role::SpinButton, NumberStep::Decrement) => Some(Key::Down),
        _ => None,
    }
}

/// Where a scrolled node can still go, and the action that takes it there.
const SCROLLS: [(Action, Side); 4] = [
    (Action::ScrollUp, Side::Top),
    (Action::ScrollDown, Side::Bottom),
    (Action::ScrollLeft, Side::Left),
    (Action::ScrollRight, Side::Right),
];

fn can_scroll(scroll: &ScrollInfo, side: Side) -> bool {
    match side {
        Side::Top => scroll.offset_y > 0.0,
        Side::Bottom => scroll.offset_y < scroll.max_y,
        Side::Left => scroll.offset_x > 0.0,
        Side::Right => scroll.offset_x < scroll.max_x,
    }
}

/// Whether a box around the node at `index` scrolls, in the same layer: the page does not move for what is in a popup.
fn is_in_a_scrolled_box(dump: &TreeDump, index: usize) -> bool {
    let node = |index: usize| dump.nodes.get(index);
    let Some(layer) = node(index).map(|node| node.layer) else {
        return false;
    };
    let above = |index: usize| node(index).and_then(|node| node.parent);
    std::iter::successors(above(index), |&parent| above(parent))
        .filter_map(node)
        .take_while(|around| around.layer == layer)
        .any(|around| {
            around
                .scroll
                .as_ref()
                .is_some_and(|scroll| scroll.max_x > 0.0 || scroll.max_y > 0.0)
        })
}

/// Tells the reader what the node at `index` can be asked for.
pub(super) fn offer(node: &mut Node, dump: &TreeDump, index: usize) {
    let Some(source) = dump.nodes.get(index) else {
        return;
    };
    let enabled = !source.state.disabled;
    if takes_value(source) {
        node.add_action(Action::SetValue);
    }
    if step_key(source, NumberStep::Increment).is_some() && source.focusable && enabled {
        node.add_action(Action::Increment);
        node.add_action(Action::Decrement);
    }
    if source.interactive && enabled {
        node.add_action(Action::Click);
    }
    let opens = source.interactive || source.listens.contains(&EventKind::Expand);
    if let Some(expanded) = source.state.expanded.filter(|_| opens && enabled) {
        node.add_action(if expanded { Action::Collapse } else { Action::Expand });
    }
    if source.focusable {
        node.add_action(Action::Focus);
    }
    if is_in_a_scrolled_box(dump, index) {
        node.add_action(Action::ScrollIntoView);
    }
    if let Some(scroll) = &source.scroll {
        tell_scroll(node, scroll);
    }
}

fn tell_scroll(node: &mut Node, scroll: &ScrollInfo) {
    if scroll.max_x > 0.0 {
        node.set_scroll_x_min(0.0);
        node.set_scroll_x_max(scroll.max_x);
        node.set_scroll_x(scroll.offset_x);
    }
    if scroll.max_y > 0.0 {
        node.set_scroll_y_min(0.0);
        node.set_scroll_y_max(scroll.max_y);
        node.set_scroll_y(scroll.offset_y);
    }
    for (action, side) in SCROLLS {
        if can_scroll(scroll, side) {
            node.add_action(action);
        }
    }
}

/// Does what a reader asked of a node. What the node does not offer does nothing.
pub fn act<A: App>(
    harness: &mut Harness<A>,
    key: &NodeKey,
    action: Action,
    data: Option<ActionData>,
) -> Result<(), HarnessError> {
    match action {
        // The reader goes over what is scrolled out of sight too, and a press there would land on what lies over it.
        Action::Click => {
            harness.scroll_into_view(key.clone())?;
            harness.click(key.clone()).map(drop)
        }
        Action::Focus => harness.focus(key.clone()),
        Action::Increment => step(harness, key, NumberStep::Increment),
        Action::Decrement => step(harness, key, NumberStep::Decrement),
        Action::SetValue => data.map_or(Ok(()), |data| set_value(harness, key, data)),
        Action::Expand => harness.set_expanded(key.clone(), true),
        Action::Collapse => harness.set_expanded(key.clone(), false),
        Action::ScrollIntoView => harness.scroll_into_view(key.clone()),
        other => match SCROLLS.iter().find(|(action, _)| *action == other) {
            Some(&(_, side)) => harness.scroll_page(key.clone(), side).map(drop),
            None => Ok(()),
        },
    }
}

pub(super) fn read_number(text: &str) -> Option<f64> {
    let number: f64 = text.trim().replace(',', ".").parse().ok()?;
    number.is_finite().then_some(number)
}

fn takes_value(node: &TreeNode) -> bool {
    let field = matches!(node.role, Role::TextInput | Role::TextArea)
        && matches!(node.state.value, Some(Value::Text(_)))
        && !node.state.read_only;
    !node.state.disabled && (field || node.listens.contains(&EventKind::SetValue))
}

/// One step of a number, through the same key a user presses; nothing for a node without a number to step.
pub fn step<A: App>(harness: &mut Harness<A>, key: &NodeKey, step: NumberStep) -> Result<(), HarnessError> {
    let tree = harness.tree()?;
    let node = tree.nodes.iter().find(|node| node.key == *key);
    let Some(arrow) = node.and_then(|node| step_key(node, step)) else {
        return Ok(());
    };
    harness.focus(key.clone())?;
    harness.press_key(arrow, Modifiers::NONE).map(drop)
}

/// The value a reader gives a node: a number where the node takes one, also when it came as text, else the text of a
/// field. Nothing for a node that takes neither.
pub fn set_value<A: App>(harness: &mut Harness<A>, key: &NodeKey, data: ActionData) -> Result<(), HarnessError> {
    let tree = harness.tree()?;
    let Some(node) = tree
        .nodes
        .iter()
        .find(|node| node.key == *key)
        .filter(|node| takes_value(node))
    else {
        return Ok(());
    };
    let numeric = node.listens.contains(&EventKind::SetValue);
    let value = match data {
        ActionData::NumericValue(number) if number.is_finite() && numeric => Value::Number(number),
        ActionData::Value(text) if numeric => match read_number(&text) {
            Some(number) => Value::Number(number),
            None => return Ok(()),
        },
        ActionData::Value(text) => Value::Text(text.into()),
        _ => return Ok(()),
    };
    harness.set_value(key.clone(), value)
}
