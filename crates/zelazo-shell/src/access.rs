//! The tree an assistive technology sees: the same `tree.json` a test reads, as an AccessKit tree update.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use accesskit::{
    Action, ActionData, Invalid, Live, Node, NodeId, Rect as AccessRect, Role as AccessRole, Toggled, TreeId, TreeInfo,
    TreeUpdate,
};
use zelazo_app::{App, Key, Modifiers};
use zelazo_ir::{CheckState, EventKind, InputMode, NodeKey, Role, Value};
use zelazo_test::{Harness, HarnessError, TreeDump, TreeNode};

mod items;

/// The window itself: the root every node of the view hangs from.
const WINDOW: NodeId = NodeId(0);
/// What a reader is given for every character of a secret.
const SECRET_MARK: &str = "\u{2022}";

/// The same id for a node in every update, as long as its key stays: a reader keeps its place when the view changes.
pub fn node_id(key: &NodeKey) -> NodeId {
    let mut hasher = DefaultHasher::new();
    key.as_str().hash(&mut hasher);
    NodeId(hasher.finish().max(1))
}

fn role(role: Role) -> AccessRole {
    match role {
        Role::Label => AccessRole::Label,
        Role::Heading => AccessRole::Heading,
        Role::Button => AccessRole::Button,
        Role::Link => AccessRole::Link,
        Role::Checkbox => AccessRole::CheckBox,
        Role::RadioButton => AccessRole::RadioButton,
        Role::RadioGroup => AccessRole::RadioGroup,
        Role::Switch => AccessRole::Switch,
        Role::TextInput => AccessRole::TextInput,
        Role::TextArea => AccessRole::MultilineTextInput,
        Role::SelectableText => AccessRole::Paragraph,
        Role::Slider => AccessRole::Slider,
        Role::SpinButton => AccessRole::SpinButton,
        Role::ComboBox => AccessRole::ComboBox,
        Role::ProgressBar => AccessRole::ProgressIndicator,
        Role::List => AccessRole::List,
        Role::ListItem => AccessRole::ListItem,
        Role::Table => AccessRole::Table,
        Role::Row => AccessRole::Row,
        Role::Cell => AccessRole::Cell,
        Role::ColumnHeader => AccessRole::ColumnHeader,
        Role::Tree => AccessRole::Tree,
        Role::TreeItem => AccessRole::TreeItem,
        Role::TabList => AccessRole::TabList,
        Role::Tab => AccessRole::Tab,
        Role::TabPanel => AccessRole::TabPanel,
        Role::MenuBar => AccessRole::MenuBar,
        Role::Menu => AccessRole::Menu,
        Role::MenuItem => AccessRole::MenuItem,
        Role::Dialog => AccessRole::Dialog,
        Role::Tooltip => AccessRole::Tooltip,
        Role::Status => AccessRole::Status,
        Role::Image => AccessRole::Image,
        Role::Video => AccessRole::Video,
        Role::Canvas => AccessRole::Canvas,
        Role::ScrollView => AccessRole::ScrollView,
        Role::Separator => AccessRole::Splitter,
        Role::Caret => AccessRole::Caret,
        _ => AccessRole::GenericContainer,
    }
}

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

/// A text field that holds a number (of a `spin_box`, or an open `drag_value`): to a reader it is a spin button.
fn is_number_field(node: &TreeNode) -> bool {
    node.role == Role::TextInput && node.state.limits().is_some()
}

fn tell_number(node: &mut Node, source: &TreeNode) {
    let Some(limits) = source.state.limits() else {
        return;
    };
    if let Some(min) = limits.min {
        node.set_min_numeric_value(min);
    }
    if let Some(max) = limits.max {
        node.set_max_numeric_value(max);
    }
    if let Some(step) = limits.step {
        node.set_numeric_value_step(step);
    }
    if let Some(Value::Text(text)) = &source.state.value
        && let Some(number) = read_number(text)
    {
        node.set_numeric_value(number);
    }
}

fn read_number(text: &str) -> Option<f64> {
    let number: f64 = text.trim().replace(',', ".").parse().ok()?;
    number.is_finite().then_some(number)
}

fn takes_value(node: &TreeNode) -> bool {
    let field = matches!(node.role, Role::TextInput | Role::TextArea)
        && matches!(node.state.value, Some(Value::Text(_)))
        && !node.state.read_only;
    !node.state.disabled && (field || node.listens.contains(&EventKind::SetValue))
}

/// A field that opens a list of options (a `combo_box`): the reader says so, instead of a plain text field.
fn is_editable_combo(node: &TreeNode) -> bool {
    node.role == Role::TextInput && node.state.expanded.is_some()
}

/// A full tree for the adapter, and which key every id stands for, so an action can find its node.
pub fn tree_update(dump: &TreeDump, title: &str) -> (TreeUpdate, HashMap<NodeId, NodeKey>) {
    let scale = f64::from(dump.window.scale);
    let ids: Vec<NodeId> = dump.nodes.iter().map(|node| node_id(&node.key)).collect();
    let mut children: Vec<Vec<NodeId>> = vec![Vec::new(); dump.nodes.len()];
    let mut top = Vec::new();
    for (index, node) in dump.nodes.iter().enumerate() {
        if !node.visible {
            continue;
        }
        let id = ids.get(index).copied().unwrap_or(WINDOW);
        let above = |index: usize| dump.nodes.get(index).and_then(|node| node.parent);
        // A child named without its node, or a node that no other one names, is an error that ends the program.
        let told = std::iter::successors(node.parent, |&parent| above(parent))
            .find(|&parent| dump.nodes.get(parent).is_some_and(|node| node.visible));
        match told.and_then(|parent| children.get_mut(parent)) {
            Some(siblings) => siblings.push(id),
            None => top.push(id),
        }
    }
    let mut nodes = Vec::with_capacity(dump.nodes.len() + 1);
    let mut keys = HashMap::with_capacity(dump.nodes.len());
    let mut window = Node::new(AccessRole::Window);
    window.set_label(title);
    window.set_children(top);
    nodes.push((WINDOW, window));
    let mut focus = WINDOW;
    let places = items::places(dump);
    for (index, ((source, id), kids)) in dump.nodes.iter().zip(&ids).zip(children).enumerate() {
        if !source.visible {
            continue;
        }
        let mut node = Node::new(role(source.role));
        if is_editable_combo(source) {
            node.set_role(AccessRole::EditableComboBox);
        }
        if let Some(item) = items::current(dump, index) {
            node.set_active_descendant(node_id(item));
        }
        if let Some(place) = places.get(index) {
            place.tell(&mut node);
        }
        if is_number_field(source) {
            node.set_role(AccessRole::SpinButton);
        }
        tell_number(&mut node, source);
        if source.role == Role::Status {
            node.set_live(Live::Polite);
        }
        if let Some(label) = source.name.as_ref().or(source.text.as_ref()) {
            node.set_label(label.as_str());
        } else if let Some(label) = items::name_from_content(dump, index) {
            node.set_label(label);
        }
        if let Some(description) = &source.description {
            node.set_description(description.as_str());
        }
        if let Some(letter) = source.access_key {
            node.set_access_key(letter.to_string());
        }
        let state = &source.state;
        if source.role == Role::MenuItem && state.checked.is_some() {
            node.set_role(AccessRole::MenuItemCheckBox);
        }
        match state.checked {
            Some(CheckState::On) => node.set_toggled(Toggled::True),
            Some(CheckState::Off) => node.set_toggled(Toggled::False),
            Some(CheckState::Mixed) => node.set_toggled(Toggled::Mixed),
            _ => {}
        }
        match &state.value {
            Some(Value::Number(number)) => node.set_numeric_value(*number),
            // Any program of the user can read this tree: of a secret it learns the length, as from the dots on screen.
            Some(Value::Text(text)) if source.input_mode == InputMode::Password => {
                node.set_role(AccessRole::PasswordInput);
                node.set_value(SECRET_MARK.repeat(text.chars().count()));
            }
            Some(Value::Text(text)) => node.set_value(text.as_str()),
            _ => {}
        }
        if state.selected {
            node.set_selected(true);
        }
        if let Some(expanded) = state.expanded {
            node.set_expanded(expanded);
        }
        if state.disabled {
            node.set_disabled();
        }
        if state.invalid {
            node.set_invalid(Invalid::True);
        }
        if state.busy {
            node.set_busy();
        }
        if state.read_only {
            node.set_read_only();
        }
        if takes_value(source) {
            node.add_action(Action::SetValue);
        }
        if step_key(source, NumberStep::Increment).is_some() && source.focusable && !state.disabled {
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
        }
        if source.interactive && !state.disabled {
            node.add_action(Action::Click);
        }
        if source.focusable {
            node.add_action(Action::Focus);
        }
        if source.focused {
            focus = *id;
        }
        let rect = source.rect;
        node.set_bounds(AccessRect {
            x0: f64::from(rect.x) * scale,
            y0: f64::from(rect.y) * scale,
            x1: f64::from(rect.x + rect.width) * scale,
            y1: f64::from(rect.y + rect.height) * scale,
        });
        node.set_children(kids);
        keys.insert(*id, source.key.clone());
        nodes.push((*id, node));
    }
    let mut tree = TreeInfo::new(WINDOW);
    tree.toolkit_name = Some("zelazo".to_owned());
    tree.toolkit_version = Some(env!("CARGO_PKG_VERSION").to_owned());
    let update = TreeUpdate {
        nodes,
        tree: Some(tree),
        tree_id: TreeId::ROOT,
        focus,
    };
    (update, keys)
}

/// The adapter of one window and what its last tree meant: ids to keys, for the actions a reader asks for.
pub struct Accessibility {
    adapter: accesskit_winit::Adapter,
    keys: HashMap<NodeId, NodeKey>,
    title: String,
}

impl Accessibility {
    /// Must run before the window is shown, which is why the window is created hidden.
    pub fn new<T: From<accesskit_winit::Event> + Send + 'static>(
        event_loop: &winit::event_loop::ActiveEventLoop,
        window: &winit::window::Window,
        proxy: winit::event_loop::EventLoopProxy<T>,
        title: &str,
    ) -> Self {
        Self {
            adapter: accesskit_winit::Adapter::with_event_loop_proxy(event_loop, window, proxy),
            keys: HashMap::new(),
            title: title.to_owned(),
        }
    }

    pub fn process_event(&mut self, window: &winit::window::Window, event: &winit::event::WindowEvent) {
        self.adapter.process_event(window, event);
    }

    /// Sends the current tree, but only while an assistive technology listens: otherwise this costs nothing.
    pub fn update<A: zelazo_app::App>(&mut self, session: &mut crate::Session<A>) {
        let (title, keys) = (&self.title, &mut self.keys);
        self.adapter.update_if_active(|| {
            let dump = session.harness_mut().tree().ok();
            let (update, mapping) =
                dump.map_or_else(|| tree_update(&empty_dump(), title), |dump| tree_update(&dump, title));
            *keys = mapping;
            update
        });
    }

    /// What a reader asked for: the first tree, an action on a node, or that it went away.
    pub fn handle<A: zelazo_app::App>(&mut self, event: accesskit_winit::WindowEvent, session: &mut crate::Session<A>) {
        match event {
            accesskit_winit::WindowEvent::InitialTreeRequested => self.update(session),
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                let Some(key) = self.keys.get(&request.target_node).cloned() else {
                    return;
                };
                let done = match request.action {
                    Action::Click => session.harness_mut().click(key).map(drop),
                    Action::Focus => session.harness_mut().focus(key),
                    Action::Increment => step(session.harness_mut(), &key, NumberStep::Increment),
                    Action::Decrement => step(session.harness_mut(), &key, NumberStep::Decrement),
                    Action::SetValue => match request.data {
                        Some(data) => set_value(session.harness_mut(), &key, data),
                        None => Ok(()),
                    },
                    _ => Ok(()),
                };
                if let Err(error) = done {
                    session.refuse(&error);
                }
                session.deliver_tasks();
                self.update(session);
            }
            accesskit_winit::WindowEvent::AccessibilityDeactivated => self.keys.clear(),
        }
    }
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

fn empty_dump() -> TreeDump {
    TreeDump {
        format: zelazo_test::TREE_FORMAT,
        window: zelazo_test::WindowInfo {
            width: 0,
            height: 0,
            scale: 1.0,
        },
        theme: String::new(),
        interaction: zelazo_ir::Interaction::default(),
        nodes: Vec::new(),
        diagnostics: zelazo_ir::Diagnostics::default(),
    }
}
